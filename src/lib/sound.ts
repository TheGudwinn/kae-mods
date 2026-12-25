import { useSyncExternalStore } from "react";

/** Recordings of sounds from GameBanana: one player for the whole app, so two never play at once. */
const KEY = "kae.soundVolume";
/** Some recordings are very loud, so the first one starts quiet. */
const QUIET = 30;
type State = { id: string | null; playing: boolean; loading: boolean; failed: boolean; time: number; length: number; volume: number };

const readVolume = () => {
  try {
    const raw = localStorage.getItem(KEY);
    const v = raw === null ? NaN : Number(raw);
    return Number.isFinite(v) ? Math.max(0, Math.min(100, v)) : QUIET;
  } catch {
    return QUIET;
  }
};
let state: State = { id: null, playing: false, loading: false, failed: false, time: 0, length: 0, volume: readVolume() };
let audio: HTMLAudioElement | null = null;
const listeners = new Set<() => void>();
const put = (part: Partial<State>) => {
  state = { ...state, ...part };
  listeners.forEach((f) => f());
};
// loudness is heard unevenly: the square keeps the low end of the slider quiet
const applyVolume = () => {
  if (audio) audio.volume = (state.volume / 100) ** 2;
};

function player() {
  if (audio) return audio;
  const a = new Audio();
  audio = a;
  a.preload = "none";
  a.addEventListener("playing", () => put({ playing: true, loading: false }));
  a.addEventListener("waiting", () => put({ loading: true }));
  a.addEventListener("pause", () => put({ playing: false, loading: false }));
  a.addEventListener("ended", () => put({ playing: false, time: 0 }));
  a.addEventListener("timeupdate", () => put({ time: a.currentTime }));
  a.addEventListener("durationchange", () => put({ length: Number.isFinite(a.duration) ? a.duration : 0 }));
  a.addEventListener("error", () => put({ playing: false, loading: false, failed: true }));
  return a;
}

export function toggleSound(id: string, url: string) {
  if (state.id === id && (state.playing || state.loading)) return audio?.pause();
  const a = player();
  if (state.id !== id || state.failed) {
    a.src = url;
    put({ id, time: 0, length: 0, failed: false });
  }
  applyVolume();
  put({ loading: true });
  a.play().catch((e: unknown) => {
    if ((e as Error)?.name !== "AbortError") put({ playing: false, loading: false, failed: true });
  });
}

export function setSoundVolume(volume: number) {
  put({ volume });
  applyVolume();
  try {
    localStorage.setItem(KEY, String(volume));
  } catch {
    /* lasts until restart */
  }
}

export const stopSound = () => audio?.pause();

const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => {
    listeners.delete(f);
    // nothing on the screen shows the player any more
    if (!listeners.size) audio?.pause();
  };
};
export const useSound = () => useSyncExternalStore(subscribe, () => state);
