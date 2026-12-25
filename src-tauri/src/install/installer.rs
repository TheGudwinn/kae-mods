use super::error::InstallError;
use super::extract::{detect_kind, extract_vpks, ArchiveKind, Limits};
use super::gameinfo::{copy_atomic, ensure_addons_path, write_atomic, PatchResult};
use super::journal::{content_hash, ensure_within, Journal, Op};
use super::pak_order::{addon_name, disabled_name, flat, home_slot, is_legacy, is_parked, max_slots, MAX_SLOTS, names_in, parked_name, recorded_name, slot_of};
use super::vpk::{read_vpk_index, VpkFile};
use crate::library::scan::{find_duplicate, overlaps, scan_addons, Overlap};
use crate::steam::locate::GameInstall;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub struct Ctx<'a> {
    pub game: &'a GameInstall,
    /// Scratch space for extraction (deleted after install).
    pub staging: &'a Path,
    /// Where originals of modified game files are kept.
    pub backups: &'a Path,
    pub journal: &'a Journal,
    pub limits: Limits,
}

#[derive(Debug)]
pub struct InstalledFile {
    pub addon_name: String,
    pub path: PathBuf,
    pub sha256: String,
    pub size: u64,
    pub entries: Vec<VpkFile>,
}

#[derive(Debug)]
pub struct InstallOutcome {
    /// Pass to `Journal::rollback_batch` to undo this whole installation.
    pub batch: String,
    pub files: Vec<InstalledFile>,
    pub gameinfo_patched: bool,
    /// Files that also exist in addons installed earlier (by us or other managers).
    pub overlaps: Vec<Overlap>,
}

fn now() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

/// Install a mod from a `.zip`, `.7z`, `.rar` or bare `.vpk` into the game's addons directory.
/// The format is detected from the file contents, not the extension.
/// VPKs get slots `first_slot`, `first_slot + 1`, ...
pub fn install_mod(ctx: &Ctx, archive: &Path, mod_id: i64, first_slot: u8) -> Result<InstallOutcome, InstallError> {
    let batch = format!("install-{mod_id}-{}", now());
    install_in_batch(ctx, &[archive], mod_id, first_slot, &batch)
}

/// Same as `install_mod` but records into a caller-chosen journal batch. On failure the WHOLE batch
/// is rolled back, including anything the caller recorded earlier under the same id.
fn install_in_batch(ctx: &Ctx, sources: &[&Path], mod_id: i64, first_slot: u8, batch: &str) -> Result<InstallOutcome, InstallError> {
    let batch = batch.to_string();
    let stage = ctx.staging.join(format!("{mod_id}-{}", now()));

    let result = (|| {
        // 1. Get VPKs into staging (archives are extracted safely; a bare .vpk is just copied).
        let mut vpks: Vec<PathBuf> = Vec::new();
        for source in sources {
            if detect_kind(source)? == ArchiveKind::Vpk {
                std::fs::create_dir_all(&stage)?;
                let dest = stage.join(source.file_name().unwrap());
                std::fs::copy(source, &dest)?;
                vpks.push(dest);
            } else {
                vpks.extend(extract_vpks(source, &stage, &ctx.limits)?);
            }
        }

        // 2. Validate every VPK before touching the game folder.
        let mut parsed = Vec::new();
        for v in &vpks {
            let name = v.file_name().unwrap().to_string_lossy().into_owned();
            let info = read_vpk_index(v).map_err(|e| InstallError::BadVpk(name.clone(), e))?;
            if info.external_archives {
                return Err(InstallError::ExternalChunks(name));
            }
            parsed.push((v.clone(), info));
        }
        let max = max_slots(&ctx.game.addons_dir);
        if (first_slot as usize) + parsed.len() - 1 > max {
            return Err(InstallError::TooManySlots(max));
        }

        // 2b. Check what is already installed: refuse exact duplicates, report overlaps.
        let existing = scan_addons(&ctx.game.addons_dir)?;
        let mut all_overlaps = Vec::new();
        for (_, info) in &parsed {
            if let Some(dup) = find_duplicate(&info.files, &existing) {
                return Err(InstallError::AlreadyInstalled(dup.file_name.clone()));
            }
            all_overlaps.extend(overlaps(&info.files, &existing));
        }

        // 2c. Two of our files must never share a slot (names differ by mod id, so the name check
        // below would not notice): a multi-VPK mod could otherwise land on a slot another mod uses.
        for i in 0..parsed.len() {
            let slot = first_slot + i as u8;
            if let Some(other) = existing.iter().find(|a| slot_of(&a.file_name) == Some(slot)) {
                return Err(InstallError::AlreadyExists(ctx.game.addons_dir.join(&other.file_name)));
            }
        }

        // 3. Make sure the game reads addons/ (backup + journal before editing gameinfo.gi).
        let gi_bytes = std::fs::read(&ctx.game.gameinfo)?;
        // A file that is not valid UTF-8 is not something we can edit safely.
        let gi_text = String::from_utf8(gi_bytes.clone()).map_err(|_| InstallError::GameinfoUnrecognized)?;
        let patched = match ensure_addons_path(&gi_text) {
            PatchResult::AlreadyPresent => false,
            PatchResult::Unrecognized => return Err(InstallError::GameinfoUnrecognized),
            PatchResult::Patched(new_text) => {
                // The patched text must itself be recognized as complete before it touches the disk.
                if ensure_addons_path(&new_text) != PatchResult::AlreadyPresent {
                    return Err(InstallError::GameinfoUnrecognized);
                }
                std::fs::create_dir_all(ctx.backups)?;
                let backup = ctx.backups.join(format!("{batch}_gameinfo.gi"));
                // Backup first, flushed to disk and verified byte for byte, then journaled.
                write_atomic(&backup, &gi_bytes)?;
                if std::fs::read(&backup)? != gi_bytes {
                    return Err(InstallError::Journal("gameinfo.gi backup does not match the original".into()));
                }
                ctx.journal.record(&batch, Op::ReplaceFile { path: ctx.game.gameinfo.clone(), backup, written: Some(content_hash(new_text.as_bytes())) })?;
                write_atomic(&ctx.game.gameinfo, new_text.as_bytes())?;
                true
            }
        };

        // 4. Copy VPKs into addons/ under our naming scheme.
        if !ctx.game.addons_dir.exists() {
            ctx.journal.record(&batch, Op::CreateDir { path: ctx.game.addons_dir.clone() })?;
            std::fs::create_dir_all(&ctx.game.addons_dir)?;
        }
        let mut files = Vec::new();
        for (i, (src, info)) in parsed.into_iter().enumerate() {
            let name = addon_name(mod_id, first_slot + i as u8);
            let dest = ctx.game.addons_dir.join(&name);
            ensure_within(&ctx.game.addons_dir, &dest)?;
            if dest.exists() || ctx.game.addons_dir.join(disabled_name(&name)).exists() {
                return Err(InstallError::AlreadyExists(dest));
            }
            ctx.journal.record(&batch, Op::CreateFile { path: dest.clone() })?;
            copy_atomic(&src, &dest)?;
            files.push(InstalledFile {
                addon_name: name,
                sha256: sha256_of(&dest)?,
                size: std::fs::metadata(&dest)?.len(),
                path: dest,
                entries: info.files,
            });
        }
        Ok(InstallOutcome { batch: batch.clone(), files, gameinfo_patched: patched, overlaps: all_overlaps })
    })();

    let _ = std::fs::remove_dir_all(&stage);
    if result.is_err() {
        // Leave the game folder exactly as it was before this attempt.
        let _ = ctx.journal.rollback_batch(&batch);
    }
    result
}

/// Delete a mod's addon files, keeping a backup of each so the action can be rolled back.
/// Returns the journal batch id (`uninstall-<mod_id>-<ts>`).
pub fn uninstall_files(ctx: &Ctx, mod_id: i64, addon_names: &[String]) -> Result<String, InstallError> {
    let batch = format!("uninstall-{mod_id}-{}", now());
    uninstall_in_batch(ctx, &batch, addon_names)?;
    Ok(batch)
}

fn uninstall_in_batch(ctx: &Ctx, batch: &str, addon_names: &[String]) -> Result<(), InstallError> {
    std::fs::create_dir_all(ctx.backups)?;
    for name in addon_names {
        for candidate in [name.clone(), disabled_name(name)] {
            let path = ctx.game.addons_dir.join(&candidate);
            ensure_within(&ctx.game.addons_dir, &path)?;
            if !path.is_file() {
                continue;
            }
            let backup = ctx.backups.join(format!("{batch}_{}", flat(&candidate)));
            std::fs::copy(&path, &backup)?;
            ctx.journal.record(batch, Op::DeleteFile { path: path.clone(), backup })?;
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Enable or disable all files of one mod under a single journal batch (`toggle-<mod_id>-<ts>`).
pub fn toggle_mod(ctx: &Ctx, mod_id: i64, addons: &[String], enabled: bool) -> Result<String, InstallError> {
    let batch = format!("toggle-{mod_id}-{}", now());
    let result = (|| {
        for addon in addons {
            let on = ctx.game.addons_dir.join(addon);
            let off = ctx.game.addons_dir.join(disabled_name(addon));
            ensure_within(&ctx.game.addons_dir, &on)?;
            let (from, to) = if enabled { (off, on) } else { (on, off) };
            if !from.exists() {
                continue;
            }
            if to.exists() {
                return Err(InstallError::AlreadyExists(to));
            }
            ctx.journal.record(&batch, Op::Rename { from: from.clone(), to: to.clone() })?;
            std::fs::rename(&from, &to)?;
        }
        Ok(())
    })();
    if result.is_err() {
        // a mod must not stay half switched
        let _ = ctx.journal.rollback_batch(&batch);
    }
    result.map(|_| batch)
}

/// Apply several enable/disable changes under ONE journal batch (`profile-<label>-<ts>`) so a
/// profile switch can be undone with a single action. On failure everything done so far is undone.
pub fn toggle_many(ctx: &Ctx, label: &str, items: &[(Vec<String>, bool)]) -> Result<String, InstallError> {
    let batch = format!("profile-{label}-{}", now());
    let result = toggle_items(ctx, &batch, items);
    if result.is_err() {
        let _ = ctx.journal.rollback_batch(&batch);
    }
    result.map(|_| batch)
}

fn toggle_items(ctx: &Ctx, batch: &str, items: &[(Vec<String>, bool)]) -> Result<(), InstallError> {
    for (addons, enabled) in items {
        for addon in addons {
            let on = ctx.game.addons_dir.join(addon);
            let off = ctx.game.addons_dir.join(disabled_name(addon));
            ensure_within(&ctx.game.addons_dir, &on)?;
            let (from, to) = if *enabled { (off, on) } else { (on, off) };
            if !from.exists() {
                continue;
            }
            if to.exists() {
                return Err(InstallError::AlreadyExists(to));
            }
            ctx.journal.record(batch, Op::Rename { from: from.clone(), to: to.clone() })?;
            std::fs::rename(&from, &to)?;
        }
    }
    Ok(())
}

/// A mod of this app: its database id and its addon names (without `.disabled`).
pub type OwnMod = (i64, Vec<String>);
/// Stored names that changed: (old, new), without `.disabled`.
pub type Moves = Vec<(String, String)>;

/// Id of a batch that only gives slots away or hands them out. It is never offered as an action to undo;
/// undoing anything older takes it back first.
pub fn room_batch() -> String {
    format!("room-0-{}", now())
}

/// Switched-off mods give their slots away: the game does not read them, so they need none. Files of `except`
/// stay. The caller rolls the batch back on failure and stores the new names.
pub fn park_idle(ctx: &Ctx, batch: &str, own: &[OwnMod], except: &[i64]) -> Result<Moves, InstallError> {
    let dir = &ctx.game.addons_dir;
    let mut moves = Vec::new();
    for (id, files) in own.iter().filter(|(id, _)| !except.contains(id)) {
        for name in files.iter().filter(|n| slot_of(n).is_some()) {
            let new = parked_name(*id, name);
            let (from, to) = (dir.join(disabled_name(name)), dir.join(disabled_name(&new)));
            if !from.is_file() || to.exists() {
                continue;
            }
            ensure_within(dir, &to)?;
            ctx.journal.record(batch, Op::Rename { from: from.clone(), to: to.clone() })?;
            std::fs::rename(&from, &to)?;
            moves.push((name.clone(), new));
        }
    }
    Ok(moves)
}

/// Gives a slot to every switched-off file of `ids` that has none, or whose slot another file is loaded from: its
/// old one when free, else the lowest free ones. Other switched-off mods make room when needed. The files stay off.
pub fn seat(ctx: &Ctx, batch: &str, own: &[OwnMod], ids: &[i64]) -> Result<Moves, InstallError> {
    let dir = &ctx.game.addons_dir;
    let mut waiting: Vec<&String> = own
        .iter()
        .filter(|(id, _)| ids.contains(id))
        .flat_map(|(_, files)| files)
        .filter(|n| dir.join(disabled_name(n)).is_file() && (is_parked(n) || dir.join(n).exists()))
        .collect();
    if waiting.is_empty() {
        return Ok(vec![]);
    }
    waiting.sort_by_key(|n| home_slot(n));
    let used = || -> Result<Vec<u8>, InstallError> {
        Ok(names_in(dir)?.iter().filter_map(|n| slot_of(n)).collect())
    };
    let max = max_slots(dir);
    let free = |used: &[u8]| (1..=max as u8).filter(|s| !used.contains(s)).collect::<Vec<u8>>();
    let mut moves = Vec::new();
    let mut open = free(&used()?);
    if open.len() < waiting.len() {
        moves = park_idle(ctx, batch, own, ids)?;
        open = free(&used()?);
    }
    if open.len() < waiting.len() {
        return Err(InstallError::TooManySlots(max));
    }
    for old in waiting {
        let slot = home_slot(old).filter(|s| open.contains(s)).unwrap_or(open[0]);
        open.retain(|s| *s != slot);
        let new = addon_name(0, slot);
        let (from, to) = (dir.join(disabled_name(old)), dir.join(disabled_name(&new)));
        ensure_within(dir, &to)?;
        ctx.journal.record(batch, Op::Rename { from: from.clone(), to: to.clone() })?;
        std::fs::rename(&from, &to)?;
        moves.push((old.clone(), new));
    }
    Ok(moves)
}

/// Empties the second mods folder: switched-off files give their slots away, the others move to the last free
/// slots of the first folder, in their order. The caller rolls the batch back on failure and stores the new names.
pub fn leave_second_folder(ctx: &Ctx, batch: &str, own: &[OwnMod]) -> Result<Moves, InstallError> {
    let dir = &ctx.game.addons_dir;
    let mut moves = park_idle(ctx, batch, own, &[])?;
    let used: Vec<u8> = names_in(dir)?.iter().filter_map(|n| slot_of(n)).collect();
    let mut staying: Vec<&String> = own.iter().flat_map(|(_, f)| f).filter(|n| slot_of(n).is_some_and(|s| s as usize > MAX_SLOTS) && dir.join(n).is_file()).collect();
    staying.sort_by_key(|n| slot_of(n));
    let free: Vec<u8> = (1..=MAX_SLOTS as u8).filter(|s| !used.contains(s)).collect();
    if free.len() < staying.len() {
        return Err(InstallError::TooManySlots(MAX_SLOTS));
    }
    for (old, slot) in staying.iter().zip(&free[free.len() - staying.len()..]) {
        let new = addon_name(0, *slot);
        let (from, to) = (dir.join(old), dir.join(&new));
        ctx.journal.record(batch, Op::Rename { from: from.clone(), to: to.clone() })?;
        std::fs::rename(&from, &to)?;
        moves.push(((*old).clone(), new));
    }
    Ok(moves)
}

/// Switches to a build as one action: `off` first, so the mods leaving can give their slots to the ones coming.
pub fn switch_build(ctx: &Ctx, label: &str, own: &[OwnMod], off: &[i64], on: &[i64]) -> Result<Moves, InstallError> {
    let batch = format!("profile-{label}-{}", now());
    let files = |ids: &[i64]| -> Vec<String> { own.iter().filter(|(id, _)| ids.contains(id)).flat_map(|(_, f)| f.clone()).collect() };
    let result = (|| {
        toggle_items(ctx, &batch, &[(files(off), false)])?;
        let moves = seat(ctx, &batch, own, on)?;
        let names = files(on).into_iter().map(|n| moves.iter().find(|(o, _)| *o == n).map_or(n, |(_, new)| new.clone())).collect();
        toggle_items(ctx, &batch, &[(names, true)])?;
        Ok(moves)
    })();
    if result.is_err() {
        let _ = ctx.journal.rollback_batch(&batch);
    }
    result
}

/// (old, new) stored names a batch of `park_idle`, `seat` or `switch_build` changed, read from the journal.
pub fn place_moves(entries: &[super::journal::Entry], batch: &str) -> Moves {
    let name = |p: &Path| {
        let n = recorded_name(p);
        n.strip_suffix(super::pak_order::DISABLED_SUFFIX).map(str::to_string).unwrap_or(n)
    };
    let renames = entries.iter().filter(|e| e.batch == batch).filter_map(|e| if let Op::Rename { from, to } = &e.op { Some((name(from), name(to))) } else { None });
    renames.filter(|(a, b)| a != b).collect()
}

/// Enable or disable one addon file by renaming it (the game only loads `*_dir.vpk`).
/// Returns the journal batch id for undo.
pub fn set_enabled(ctx: &Ctx, addon: &str, enabled: bool) -> Result<String, InstallError> {
    let on = ctx.game.addons_dir.join(addon);
    let off = ctx.game.addons_dir.join(disabled_name(addon));
    ensure_within(&ctx.game.addons_dir, &on)?;
    let (from, to) = if enabled { (off, on) } else { (on, off) };
    if !from.exists() {
        return Ok(String::new()); // already in the requested state
    }
    if to.exists() {
        return Err(InstallError::AlreadyExists(to));
    }
    let batch = format!("toggle-{addon}-{}", now());
    ctx.journal.record(&batch, Op::Rename { from: from.clone(), to: to.clone() })?;
    std::fs::rename(&from, &to)?;
    Ok(batch)
}

/// One mod in the requested priority order: its db id and its addon file names (enabled form,
/// without the `.disabled` suffix), in the mod's own file order.
pub struct ReorderItem {
    pub mod_id: i64,
    pub files: Vec<String>,
}

/// New file name for every file that has to move, given mods in the new priority order.
///
/// The set of slots our files occupy stays exactly the same (so foreign addons and free slots are
/// never touched); only which mod sits in which slot changes. A mod's files keep their relative order.
pub fn plan_reorder(items: &[ReorderItem]) -> Result<Vec<(String, String)>, InstallError> {
    let mut flat: Vec<(i64, &String)> = Vec::new();
    for it in items {
        let mut fs: Vec<&String> = it.files.iter().collect();
        fs.sort_by_key(|f| slot_of(f).unwrap_or(u8::MAX));
        flat.extend(fs.into_iter().map(|f| (it.mod_id, f)));
    }
    let mut slots: Vec<u8> = Vec::with_capacity(flat.len());
    for (_, f) in &flat {
        // ours are plain `pakNN_dir.vpk` names (or the first versions' ones); any other prefix is another manager's file
        let slot = slot_of(f)
            .filter(|slot| is_legacy(f) || **f == addon_name(0, *slot))
            .ok_or_else(|| InstallError::Journal(format!("not one of our addon files: {f}")))?;
        slots.push(slot);
    }
    slots.sort_unstable();
    slots.dedup();
    if slots.len() != flat.len() {
        return Err(InstallError::Journal("two files share one slot".into()));
    }
    Ok(flat
        .into_iter()
        .zip(slots)
        .filter_map(|((mod_id, old), slot)| {
            let new = addon_name(mod_id, slot);
            (&new != old).then(|| (old.clone(), new))
        })
        .collect())
}

/// Ending of the temporary names a reorder goes through.
const REORDER_TMP: &str = ".ddmm-reorder";

/// (old, new) names (without `.disabled`) of the files a reorder batch moved, read from the journal, so every
/// reorder can be told apart however many followed it.
pub fn reorder_moves(entries: &[super::journal::Entry], batch: &str) -> Vec<(String, String)> {
    let name = recorded_name;
    let plain = |n: String| n.strip_suffix(super::pak_order::DISABLED_SUFFIX).map(str::to_string).unwrap_or(n);
    let renames: Vec<(&PathBuf, &PathBuf)> = entries.iter().filter(|e| e.batch == batch).filter_map(|e| if let Op::Rename { from, to } = &e.op { Some((from, to)) } else { None }).collect();
    // every file moves twice: to a temporary name, then to its place
    renames
        .iter()
        .filter(|(_, tmp)| tmp.to_string_lossy().ends_with(REORDER_TMP))
        .filter_map(|(from, tmp)| renames.iter().find(|(f, _)| f == tmp).map(|(_, to)| (plain(name(from)), plain(name(to)))))
        .collect()
}

/// Renames addon files so the slots follow `items` (index 0 = highest priority = lowest slot).
/// Two phases through temporary names so swaps cannot collide; every rename is journaled in one
/// batch (`reorder-0-<ts>`) and everything is undone if any step fails. `None` = already in order.
pub fn reorder_files(ctx: &Ctx, items: &[ReorderItem]) -> Result<Option<String>, InstallError> {
    let moves = plan_reorder(items)?;
    if moves.is_empty() {
        return Ok(None);
    }
    let batch = format!("reorder-0-{}", now());
    let dir = &ctx.game.addons_dir;
    let result = (|| {
        // Each moving file keeps its enabled/disabled state.
        let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new(); // (temp, final)
        for (old, new) in &moves {
            let (from, suffix) = if dir.join(old).is_file() {
                (dir.join(old), "")
            } else if dir.join(disabled_name(old)).is_file() {
                (dir.join(disabled_name(old)), super::pak_order::DISABLED_SUFFIX)
            } else {
                return Err(InstallError::Io(std::io::Error::new(std::io::ErrorKind::NotFound, format!("{old} is missing"))));
            };
            let target = dir.join(format!("{new}{suffix}"));
            ensure_within(dir, &from)?;
            ensure_within(dir, &target)?;
            let mut tmp = from.clone().into_os_string();
            tmp.push(REORDER_TMP);
            let tmp = PathBuf::from(tmp);
            if tmp.exists() {
                return Err(InstallError::AlreadyExists(tmp));
            }
            ctx.journal.record(&batch, Op::Rename { from: from.clone(), to: tmp.clone() })?;
            std::fs::rename(&from, &tmp)?;
            staged.push((tmp, target));
        }
        for (tmp, target) in staged {
            if target.exists() {
                return Err(InstallError::AlreadyExists(target));
            }
            ctx.journal.record(&batch, Op::Rename { from: tmp.clone(), to: target.clone() })?;
            std::fs::rename(&tmp, &target)?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = ctx.journal.rollback_batch(&batch);
    }
    result.map(|_| Some(batch))
}

/// Replace a mod's files with a newer archive as ONE journal batch (`update-<mod_id>-<ts>`).
/// Old files are backed up and removed, the new VPKs take slots `first_slot..`, and the enabled/disabled
/// state of the mod is kept. Any failure (bad archive, a slot already taken, ...) restores the old files.
pub fn update_files(ctx: &Ctx, archive: &Path, mod_id: i64, old_addons: &[String], first_slot: u8) -> Result<InstallOutcome, InstallError> {
    replace_files(ctx, &[archive], mod_id, old_addons, first_slot)
}

/// Same as `update_files` with several sources, which take slots in the order given: the packages of an earlier
/// version are kept one by one.
pub fn replace_files(ctx: &Ctx, sources: &[&Path], mod_id: i64, old_addons: &[String], first_slot: u8) -> Result<InstallOutcome, InstallError> {
    let batch = format!("update-{mod_id}-{}", now());
    let was_enabled = old_addons.iter().any(|a| ctx.game.addons_dir.join(a).is_file());

    // Delete first: the new files reuse the same names/slots. A failure anywhere rolls the batch back.
    if let Err(e) = uninstall_in_batch(ctx, &batch, old_addons) {
        let _ = ctx.journal.rollback_batch(&batch);
        return Err(e);
    }
    let mut outcome = install_in_batch(ctx, sources, mod_id, first_slot, &batch)?;

    if !was_enabled {
        let result = (|| {
            for f in &mut outcome.files {
                let off = ctx.game.addons_dir.join(disabled_name(&f.addon_name));
                ctx.journal.record(&batch, Op::Rename { from: f.path.clone(), to: off.clone() })?;
                std::fs::rename(&f.path, &off)?;
                f.path = off;
            }
            Ok::<(), InstallError>(())
        })();
        if let Err(e) = result {
            let _ = ctx.journal.rollback_batch(&batch);
            return Err(e);
        }
    }
    outcome.batch = batch;
    Ok(outcome)
}
