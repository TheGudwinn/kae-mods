//! Records the window of the game with its sound, without touching the game: Windows hands over the picture,
//! the graphics card compresses it. Only the last minutes are kept, in memory, until a clip is cut out of them.
#![allow(clippy::too_many_arguments)]
use std::collections::VecDeque;
use std::sync::{atomic::{AtomicBool, AtomicI64, Ordering::Relaxed}, Arc, Mutex};
use std::time::Duration;
use windows::core::{implement, Interface, Ref, Result, BOOL, GUID, HSTRING, IUnknown, PWSTR};
use windows::Foundation::TimeSpan;
use windows::Graphics::{Capture::*, DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat}};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::{Common::*, IDXGIDevice}};
use windows::Win32::Media::{Audio::*, MediaFoundation::*};
use windows::Win32::System::{Com::*, Com::StructuredStorage::PROPVARIANT, Performance::*, Threading::*};
use windows::Win32::System::WinRT::{Direct3D11::*, Graphics::Capture::IGraphicsCaptureItemInterop};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How much work the recording may be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Quality { fps: u32, bitrate: u32 }
impl Default for Quality { fn default() -> Self { Self { fps: 60, bitrate: 20_000_000 } } }
impl Quality {
    /// Half the pictures and half the memory.
    pub const LIGHT: Quality = Quality { fps: 30, bitrate: 10_000_000 };
}
/// While the game is minimized its last picture is written this much more rarely: enough for a clip that reaches
/// into that time to have no hole, and next to no work.
const IDLE: i64 = 10;
const RATE: u32 = 48_000;
/// Seconds always kept: two minutes of a clip and a little more.
const KEEP: i64 = 140;
/// Seconds kept now: more while a series of kills goes on. There is one recorder at a time.
static KEPT: AtomicI64 = AtomicI64::new(KEEP);

#[derive(Clone)]
struct Packet { t: i64, dur: i64, key: bool, data: Arc<[u8]> }
type Ring = Arc<Mutex<VecDeque<Packet>>>;

fn now() -> i64 {
    let (mut c, mut f) = (0, 0);
    unsafe { let _ = QueryPerformanceCounter(&mut c); let _ = QueryPerformanceFrequency(&mut f); }
    (c as i128 * 10_000_000 / f as i128) as i64
}
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn pair(a: u32, b: u32) -> u64 { ((a as u64) << 32) | b as u64 }

/// Start codes of H.264: positions of every unit's first byte.
fn units(d: &[u8]) -> Vec<(usize, usize)> {
    let mut at = vec![];
    let mut i = 0;
    while i + 3 < d.len() { if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 { at.push(i + 3); i += 3 } else { i += 1 } }
    (0..at.len()).map(|n| (at[n], at.get(n + 1).map_or(d.len(), |e| { let mut e = e - 3; while e > at[n] && d[e - 1] == 0 { e -= 1 } e }))).collect()
}

#[implement(IMFSampleGrabberSinkCallback)]
struct Grab { ring: Ring, video: bool }
impl IMFClockStateSink_Impl for Grab_Impl {
    fn OnClockStart(&self, _: i64, _: i64) -> Result<()> { Ok(()) }
    fn OnClockStop(&self, _: i64) -> Result<()> { Ok(()) }
    fn OnClockPause(&self, _: i64) -> Result<()> { Ok(()) }
    fn OnClockRestart(&self, _: i64) -> Result<()> { Ok(()) }
    fn OnClockSetRate(&self, _: i64, _: f32) -> Result<()> { Ok(()) }
}
impl IMFSampleGrabberSinkCallback_Impl for Grab_Impl {
    fn OnSetPresentationClock(&self, _: Ref<IMFPresentationClock>) -> Result<()> { Ok(()) }
    fn OnShutdown(&self) -> Result<()> { Ok(()) }
    fn OnProcessSample(&self, _: *const GUID, _: u32, t: i64, dur: i64, p: *const u8, n: u32) -> Result<()> {
        let data = unsafe { std::slice::from_raw_parts(p, n as usize) };
        let key = !self.video || units(&data[..data.len().min(4096)]).iter().any(|u| data[u.0] & 31 == 5);
        let keep = KEPT.load(Relaxed) * 10_000_000;
        let mut ring = lock(&self.ring);
        ring.push_back(Packet { t, dur, key, data: data.into() });
        while ring.front().is_some_and(|p| p.t < t - keep) {
            ring.pop_front();
        }
        Ok(())
    }
}

fn video_type(sub: &GUID, w: u32, h: u32, q: Quality) -> Result<IMFMediaType> { unsafe {
    let m = MFCreateMediaType()?;
    m.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    m.SetGUID(&MF_MT_SUBTYPE, sub)?;
    m.SetUINT64(&MF_MT_FRAME_SIZE, pair(w, h))?;
    m.SetUINT64(&MF_MT_FRAME_RATE, pair(q.fps, 1))?;
    m.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
    m.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    m.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    m.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    if *sub == MFVideoFormat_H264 { m.SetUINT32(&MF_MT_AVG_BITRATE, q.bitrate)?; m.SetUINT32(&MF_MT_MPEG2_PROFILE, 100)?; }
    Ok(m)
} }
fn audio_type(sub: &GUID) -> Result<IMFMediaType> { unsafe {
    let m = MFCreateMediaType()?;
    m.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    m.SetGUID(&MF_MT_SUBTYPE, sub)?;
    m.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
    m.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
    m.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    if *sub == MFAudioFormat_AAC {
        m.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
        m.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
        m.SetBlob(&MF_MT_USER_DATA, &[0, 0, 0x29, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x11, 0x90])?;
    } else {
        m.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        m.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, RATE * 4)?;
    }
    Ok(m)
} }

/// A writer whose compressed output lands in the ring.
fn encoder(out: &IMFMediaType, input: &IMFMediaType, ring: Ring, video: Option<Quality>, dm: Option<&IMFDXGIDeviceManager>) -> Result<(IMFSinkWriter, bool)> { unsafe {
    let cb: IMFSampleGrabberSinkCallback = Grab { ring, video: video.is_some() }.into();
    let act = MFCreateSampleGrabberSinkActivate(out, &cb)?;
    act.SetUINT32(&MF_SAMPLEGRABBERSINK_IGNORE_CLOCK, 1)?;
    let sink: IMFMediaSink = act.ActivateObject()?;
    let mut a = None; MFCreateAttributes(&mut a, 4)?; let a = a.ok_or(E_POINTER)?;
    a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
    a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
    a.SetUINT32(&MF_LOW_LATENCY, 1)?;
    if let Some(d) = dm { a.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, d)?; }
    let w = MFCreateSinkWriterFromMediaSink(&sink, &a)?;
    let mut p = None; MFCreateAttributes(&mut p, 4)?; let p = p.ok_or(E_POINTER)?;
    if let Some(q) = video {
        p.SetUINT32(&CODECAPI_AVEncMPVGOPSize, q.fps)?;
        p.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
    }
    w.SetInputMediaType(0, input, &p)?;
    w.BeginWriting()?;
    // a graphics card without an encoder leaves the work to the processor, which the player should know
    let mut hardware = false;
    if let (true, Ok(ex)) = (video.is_some(), w.cast::<IMFSinkWriterEx>()) {
        for i in 0..4 {
            let (mut cat, mut t) = (GUID::zeroed(), None);
            if ex.GetTransformForStream(0, i, Some(&mut cat), &mut t).is_err() { break }
            if let Some(a) = t.filter(|_| cat == MFT_CATEGORY_VIDEO_ENCODER).and_then(|t| t.GetAttributes().ok()) {
                hardware = a.GetStringLength(&MFT_ENUM_HARDWARE_URL_Attribute).is_ok();
            }
        }
    }
    Ok((w, hardware))
} }

const GAME: [&str; 2] = ["deadlock.exe", "project8.exe"];
struct Found { hwnd: HWND, pid: u32 }
unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL { unsafe {
    let f = &mut *(l.0 as *mut Found);
    let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
    let mut r = RECT::default(); let _ = GetClientRect(h, &mut r);
    if !IsWindowVisible(h).as_bool() || r.right < 300 { return true.into() }
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true.into() };
    let mut b = [0u16; 600]; let mut n = 600;
    let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok(); let _ = CloseHandle(p);
    if ok && String::from_utf16_lossy(&b[..n as usize]).to_lowercase().rsplit('\\').next().is_some_and(|n| GAME.contains(&n)) { f.hwnd = h; f.pid = pid; return false.into() }
    true.into()
} }

fn video(hwnd: HWND, ring: Ring, stop: &AtomicBool, info: &Mutex<Info>, q: Quality) -> Result<()> { unsafe {
    let (mut dev, mut ctx) = (None, None);
    D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
    let (dev, ctx) = (dev.ok_or(E_POINTER)?, ctx.ok_or(E_POINTER)?);
    let _ = ctx.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
    let mut token = 0; let mut dm = None; MFCreateDXGIDeviceManager(&mut token, &mut dm)?; let dm = dm.ok_or(E_POINTER)?;
    dm.ResetDevice(&dev, token)?;
    let rt: IDirect3DDevice = CreateDirect3D11DeviceFromDXGIDevice(&dev.cast::<IDXGIDevice>()?)?.cast()?;
    let item: GraphicsCaptureItem = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?.CreateForWindow(hwnd)?;
    let size = item.Size()?;
    let (sw, sh) = (size.Width as u32, size.Height as u32);
    let h = sh.min(1080) & !1; let w = ((sw as u64 * h as u64 / sh as u64) as u32) & !1;
    if w < 64 || h < 64 { return Err(E_INVALIDARG.into()) }
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&rt, DirectXPixelFormat::B8G8R8A8UIntNormalized, 3, size)?;
    let session = pool.CreateCaptureSession(&item)?;
    // both are missing on older Windows: a frame is drawn around the window there and more pictures arrive than needed
    let _ = session.SetIsBorderRequired(false);
    let _ = session.SetMinUpdateInterval(TimeSpan { Duration: 10_000_000 / q.fps as i64 - 20_000 });
    let nv12 = video_type(&MFVideoFormat_NV12, w, h, q)?;
    let (writer, hardware) = encoder(&video_type(&MFVideoFormat_H264, w, h, q)?, &nv12, ring, Some(q), Some(&dm))?;
    { let mut i = lock(info); i.size = (w, h); i.hardware = hardware; }
    let mut raw = std::ptr::null_mut(); MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut raw)?;
    let alloc = IMFVideoSampleAllocatorEx::from_raw(raw);
    alloc.SetDirectXManager(&dm)?;
    let mut a = None; MFCreateAttributes(&mut a, 2)?; let a = a.ok_or(E_POINTER)?;
    a.SetUINT32(&MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET.0 as u32)?;
    alloc.InitializeSampleAllocatorEx(4, 16, &a, &nv12)?;
    let vdev: ID3D11VideoDevice = dev.cast()?; let vctx: ID3D11VideoContext = ctx.cast()?;
    let desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: DXGI_RATIONAL { Numerator: q.fps, Denominator: 1 }, InputWidth: sw, InputHeight: sh, OutputFrameRate: DXGI_RATIONAL { Numerator: q.fps, Denominator: 1 }, OutputWidth: w, OutputHeight: h, Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED };
    let en = vdev.CreateVideoProcessorEnumerator(&desc)?; let vp = vdev.CreateVideoProcessor(&en, 0)?;
    // RGB full range in, BT.709 studio range out
    let cs_out = D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: (1 << 2) | (1 << 4) };
    vctx.VideoProcessorSetOutputColorSpace(&vp, &cs_out);
    let mut td = D3D11_TEXTURE2D_DESC { Width: sw, Height: sh, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() };
    td.MiscFlags = 0;
    let mut held = None; dev.CreateTexture2D(&td, None, Some(&mut held))?; let held = held.ok_or(E_POINTER)?;
    let mut iv = None;
    vdev.CreateVideoProcessorInputView(&held, &en, &D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, Anonymous: Default::default() }, Some(&mut iv))?;
    session.StartCapture()?;
    let usual = 10_000_000 / q.fps as i64;
    let mut next = now(); let mut have = false;
    while !stop.load(Relaxed) {
        let step = if IsIconic(hwnd).as_bool() { usual * IDLE } else { usual };
        let left = next - now();
        if left > 0 { std::thread::sleep(Duration::from_nanos(left as u64 * 100)); }
        if now() - next > step * 3 { next = now(); }
        let mut frame = None; while let Ok(f) = pool.TryGetNextFrame() { frame = Some(f); }
        if let Some(f) = frame {
            let tex: ID3D11Texture2D = f.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
            let c = f.ContentSize()?;
            // the size of the window changed: the caller starts anew. A minimized window reports a tiny one.
            if c.Width > 300 && (c.Width != size.Width || c.Height != size.Height) { break }
            let b = D3D11_BOX { left: 0, top: 0, front: 0, right: sw.min(c.Width as u32), bottom: sh.min(c.Height as u32), back: 1 };
            ctx.CopySubresourceRegion(&held, 0, 0, 0, 0, &tex, 0, Some(&b)); have = true;
        }
        if have { if let Ok(s) = alloc.AllocateSample() {
            let g: IMFDXGIBuffer = s.GetBufferByIndex(0)?.cast()?;
            let mut p = std::ptr::null_mut(); g.GetResource(&ID3D11Texture2D::IID, &mut p)?; let out = ID3D11Texture2D::from_raw(p);
            let ov_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY, Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2DArray: D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: g.GetSubresourceIndex()?, ArraySize: 1 } } };
            let mut ov = None; vdev.CreateVideoProcessorOutputView(&out, &en, &ov_desc, Some(&mut ov))?;
            let mut stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: std::mem::ManuallyDrop::new(iv.clone()), ..Default::default() };
            let r = vctx.VideoProcessorBlt(&vp, ov.as_ref().ok_or(E_POINTER)?, 0, std::slice::from_ref(&stream));
            std::mem::ManuallyDrop::drop(&mut stream.pInputSurface); r?;
            let buf = s.GetBufferByIndex(0)?; buf.SetCurrentLength(w * h * 3 / 2)?;
            s.SetSampleTime(next)?; s.SetSampleDuration(step)?;
            writer.WriteSample(0, &s)?;
        } }
        next += step;
    }
    let _ = session.Close(); let _ = pool.Close();
    let _ = writer.Finalize();
    Ok(())
} }

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(std::sync::mpsc::Sender<()>);
impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> { let _ = self.0.send(()); Ok(()) }
}
#[repr(C)] struct Blob { vt: u16, r: [u16; 3], len: u32, p: *const u8, x: u64 }

fn audio(pid: u32, ring: Ring, stop: &AtomicBool) -> Result<()> { unsafe {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS { ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 { ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS { TargetProcessId: pid, ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } } };
    let blob = Blob { vt: 65, r: [0; 3], len: std::mem::size_of_val(&params) as u32, p: &params as *const _ as *const u8, x: 0 };
    let (tx, rx) = std::sync::mpsc::channel();
    let cb: IActivateAudioInterfaceCompletionHandler = Ready(tx).into();
    let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&blob as *const _ as *const PROPVARIANT), &cb)?;
    let _ = rx.recv_timeout(Duration::from_secs(5));
    let (mut hr, mut unk) = (windows::core::HRESULT(0), None::<IUnknown>);
    op.GetActivateResult(&mut hr, &mut unk)?; hr.ok()?;
    let client: IAudioClient = unk.ok_or(E_POINTER)?.cast()?;
    let fmt = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, 2_000_000, 0, &fmt, None)?;
    let cap: IAudioCaptureClient = client.GetService()?;
    let (writer, _) = encoder(&audio_type(&MFAudioFormat_AAC)?, &audio_type(&MFAudioFormat_PCM)?, ring, None, None)?;
    let write = |t: i64, d: &[u8]| -> Result<()> {
        let b = MFCreateMemoryBuffer(d.len() as u32)?; let mut p = std::ptr::null_mut(); b.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len()); b.Unlock()?; b.SetCurrentLength(d.len() as u32)?;
        let s = MFCreateSample()?; s.AddBuffer(&b)?; s.SetSampleTime(t)?; s.SetSampleDuration(d.len() as i64 / 4 * 10_000_000 / RATE as i64)?; writer.WriteSample(0, &s)
    };
    client.Start()?;
    let t0 = now(); let mut frames = 0i64;
    let at = |n: i64| t0 + n * 10_000_000 / RATE as i64;
    while !stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(10));
        while cap.GetNextPacketSize()? > 0 {
            let (mut p, mut n, mut fl, mut qpc) = (std::ptr::null_mut(), 0, 0, 0u64);
            cap.GetBuffer(&mut p, &mut n, &mut fl, None, Some(&mut qpc))?;
            let mut d = std::slice::from_raw_parts(p, n as usize * 4).to_vec();
            if fl & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 { d.fill(0) }
            cap.ReleaseBuffer(n)?;
            // a gap in the sound is filled, or everything after it would run ahead of the picture
            let gap = (qpc as i64 - at(frames)) * RATE as i64 / 10_000_000;
            if gap > RATE as i64 / 50 { write(at(frames), &vec![0; gap as usize * 4])?; frames += gap; }
            write(at(frames), &d)?; frames += n as i64;
        }
    }
    client.Stop()?; let _ = writer.Finalize(); Ok(())
} }

fn cut(path: &str, (w, h): (u32, u32), q: Quality, v: &[Packet], a: &[Packet], from: i64, to: i64) -> Result<()> { unsafe {
    let start = v.iter().rposition(|p| p.key && p.t <= from).or_else(|| v.iter().position(|p| p.key)).ok_or(E_FAIL)?;
    let t0 = v[start].t;
    let head = &v[start].data; let mut seq = vec![];
    for u in units(&head[..head.len().min(4096)]) { if matches!(head[u.0] & 31, 7 | 8) { seq.extend([0, 0, 0, 1]); seq.extend(&head[u.0..u.1]); } }
    let vt = video_type(&MFVideoFormat_H264, w, h, q)?; vt.SetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &seq)?;
    let at = audio_type(&MFAudioFormat_AAC)?;
    let mut o = None; MFCreateAttributes(&mut o, 1)?; let o = o.ok_or(E_POINTER)?; o.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
    let wr = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &o)?;
    let vs = wr.AddStream(&vt)?; wr.SetInputMediaType(vs, &vt, None)?;
    let with_audio = !a.is_empty();
    let as_ = if with_audio { let i = wr.AddStream(&at)?; wr.SetInputMediaType(i, &at, None)?; i } else { 0 };
    wr.BeginWriting()?;
    let put = |s: u32, p: &Packet| -> Result<()> {
        let b = MFCreateMemoryBuffer(p.data.len() as u32)?; let mut q = std::ptr::null_mut(); b.Lock(&mut q, None, None)?;
        std::ptr::copy_nonoverlapping(p.data.as_ptr(), q, p.data.len()); b.Unlock()?; b.SetCurrentLength(p.data.len() as u32)?;
        let m = MFCreateSample()?; m.AddBuffer(&b)?; m.SetSampleTime(p.t - t0)?; m.SetSampleDuration(p.dur)?;
        if p.key { m.SetUINT32(&MFSampleExtension_CleanPoint, 1)?; }
        wr.WriteSample(s, &m)
    };
    let mut ai = a.iter().filter(|p| p.t >= t0 && p.t < to).peekable();
    for p in v.iter().skip(start).take_while(|p| p.t < to) {
        while let Some(x) = ai.next_if(|x| x.t <= p.t) { put(as_, x)?; }
        put(vs, p)?;
    }
    wr.Finalize()
} }

#[derive(Debug, Clone, Default)]
pub struct Info {
    /// Size of the clip.
    pub size: (u32, u32),
    /// The graphics card compresses the picture, not the processor.
    pub hardware: bool,
    pub sound: bool,
    pub error: Option<String>,
}

/// The window of the game, if it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window { hwnd: isize, pid: u32 }

pub fn find_game() -> Option<Window> {
    let mut f = Found { hwnd: HWND::default(), pid: 0 };
    // an "error" here only means that the search stopped at the window it found
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut f as *mut _ as isize)) };
    (f.pid != 0).then_some(Window { hwnd: f.hwnd.0 as isize, pid: f.pid })
}

pub struct Recorder {
    video: Ring,
    audio: Ring,
    stop: Arc<AtomicBool>,
    info: Arc<Mutex<Info>>,
    threads: Vec<std::thread::JoinHandle<()>>,
    quality: Quality,
    /// Unix time minus the clock of the recording, in 100 ns.
    shift: i64,
}

impl Recorder {
    pub fn start(w: Window, quality: Quality) -> Self {
        let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| (d.as_nanos() / 100) as i64);
        let shift = unix - now();
        let (v, a, stop, info) = (Ring::default(), Ring::default(), Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Info { sound: true, ..Info::default() })));
        let picture = { let (r, s, i) = (v.clone(), stop.clone(), info.clone()); std::thread::spawn(move || {
            if let Err(e) = system().and_then(|_| video(HWND(w.hwnd as *mut _), r, &s, &i, quality)) { lock(&i).error = Some(e.to_string()); }
            s.store(true, Relaxed);
        }) };
        // no sound is not a reason to lose the picture
        let sound = { let (r, s, i) = (a.clone(), stop.clone(), info.clone()); std::thread::spawn(move || {
            if system().and_then(|_| audio(w.pid, r, &s)).is_err() { lock(&i).sound = false; }
        }) };
        Self { video: v, audio: a, stop, info, threads: vec![picture, sound], quality, shift }
    }

    /// False after an error or when the size of the window changed: what is recorded can still be cut.
    /// Do not forget the last `seconds`: a clip still needs them.
    pub fn keep(&self, seconds: u64) {
        KEPT.store(KEEP.max(i64::try_from(seconds).unwrap_or(KEEP).min(300)), Relaxed);
    }
    pub fn running(&self) -> bool { !self.stop.load(Relaxed) }
    pub fn info(&self) -> Info { lock(&self.info).clone() }

    /// Everything recorded up to now, to cut a clip from while the recording goes on. Copies of pointers only.
    pub fn taken(&self) -> Taken {
        let copy = |r: &Ring| lock(r).iter().cloned().collect();
        Taken { video: copy(&self.video), audio: copy(&self.audio), size: lock(&self.info).size, quality: self.quality, shift: self.shift }
    }
}

pub struct Taken { video: Vec<Packet>, audio: Vec<Packet>, size: (u32, u32), quality: Quality, shift: i64 }

impl Taken {
    /// Writes the part between two moments (Unix time in milliseconds) to an mp4. What is not recorded is left out.
    pub fn cut(&self, path: &std::path::Path, from: u64, to: u64) -> std::result::Result<(), String> {
        let at = |ms: u64| ms as i64 * 10_000 - self.shift;
        system().and_then(|_| cut(&path.to_string_lossy(), self.size, self.quality, &self.video, &self.audio, at(from), at(to))).map_err(|e| e.to_string())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        for t in self.threads.drain(..) { let _ = t.join(); }
    }
}

/// Every thread that uses the media functions of Windows calls this first.
fn system() -> Result<()> {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); MFStartup(MF_VERSION, MFSTARTUP_FULL) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_of_a_frame_are_found_with_both_start_codes() {
        let d = [0, 0, 0, 1, 0x67, 9, 0, 0, 0, 1, 0x68, 8, 0, 0, 1, 0x65, 7, 7];
        let got: Vec<&[u8]> = units(&d).into_iter().map(|(a, b)| &d[a..b]).collect();
        assert_eq!(got, vec![&[0x67, 9][..], &[0x68, 8], &[0x65, 7, 7]]);
        assert!(units(&[0, 0, 1]).is_empty());
    }

    #[test]
    fn nothing_recorded_gives_an_error_and_no_clip() {
        let dir = tempfile::tempdir().unwrap();
        let r = Recorder { video: Ring::default(), audio: Ring::default(), stop: Arc::default(), info: Arc::default(), threads: vec![], quality: Quality::default(), shift: 0 };
        let p = dir.path().join("x.mp4");
        assert!(r.taken().cut(&p, 0, 1).is_err());
        assert!(!p.exists());
    }

    /// Records the open game for ten seconds: `--ignored live_record`, the clip stays in KAE_CLIP_DIR.
    #[test]
    #[ignore]
    fn live_record() {
        let r = Recorder::start(find_game().expect("the game is not open"), Quality::default());
        let ms = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        let t = ms();
        std::thread::sleep(Duration::from_secs(10));
        println!("{:?} running={}", r.info(), r.running());
        let p = std::path::PathBuf::from(std::env::var("KAE_CLIP_DIR").unwrap()).join("live.mp4");
        r.taken().cut(&p, t + 3000, t + 8000).unwrap();
        println!("{} KB", p.metadata().unwrap().len() / 1024);
    }
}
