import { useCallback, useEffect, useState } from "react";
import type { GamePrefs, Profile } from "./api";

/** Launch settings saved before they became a part of a build, that fit no build of their own. */
export type LooseLaunch = { id: string; name: string; build: number | null; prefs: GamePrefs };
type Store = { builds: Record<string, GamePrefs>; loose: LooseLaunch[] };

const KEY = "kae.launch";
/** The former "profiles" (a build plus launch settings). Only read, never removed: it stays as a backup. */
const OLD_KEY = "kae.loadouts";

function read<T>(key: string): T | null {
  try {
    return JSON.parse(localStorage.getItem(key) ?? "null") as T | null;
  } catch {
    return null;
  }
}

/** Old profiles: the only one of an existing build becomes the launch settings of that build, all others are kept as they were. */
export function migrate(old: LooseLaunch[], builds: Pick<Profile, "id">[]): Store {
  const out: Store = { builds: {}, loose: [] };
  for (const l of old) {
    const single = l.build != null && builds.some((b) => b.id === l.build) && old.filter((x) => x.build === l.build).length === 1;
    if (single) out.builds[String(l.build)] = l.prefs;
    else out.loose.push(l);
  }
  return out;
}

export type Launch = {
  of: (build: number) => GamePrefs | null;
  set: (build: number, prefs: GamePrefs | null) => void;
  loose: LooseLaunch[];
  removeLoose: (id: string) => void;
};

/** The launch settings that belong to builds. Kept on this computer. */
export function useLaunch(builds: Profile[] | null): Launch {
  const [store, setStore] = useState<Store | null>(() => read<Store>(KEY));

  // the old profiles can only be sorted out once the list of builds is known
  useEffect(() => {
    if (!store && builds) setStore(migrate(read<LooseLaunch[]>(OLD_KEY) ?? [], builds));
  }, [store, builds]);
  useEffect(() => {
    if (!store) return;
    try {
      localStorage.setItem(KEY, JSON.stringify(store));
    } catch {
      /* lasts until restart */
    }
  }, [store]);

  const set = useCallback((build: number, prefs: GamePrefs | null) => {
    setStore((s) => {
      const next = { ...(s?.builds ?? {}) };
      if (prefs) next[String(build)] = prefs;
      else delete next[String(build)];
      return { builds: next, loose: s?.loose ?? [] };
    });
  }, []);
  const removeLoose = useCallback((id: string) => setStore((s) => (s ? { ...s, loose: s.loose.filter((x) => x.id !== id) } : s)), []);

  return { of: (build) => store?.builds[String(build)] ?? null, set, loose: store?.loose ?? [], removeLoose };
}

/** Short names of what the launch settings change. */
export function launchLabels(p: GamePrefs, t: (k: string) => string): string[] {
  const out: string[] = [];
  if (p.novid) out.push("-novid");
  if (p.console) out.push("-console");
  if (p.api !== "default") out.push(p.api === "dx11" ? "DX11" : "Vulkan");
  if (p.window !== "default") out.push(p.window === "windowed" ? t("launch.windowed") : t("launch.fullscreen"));
  if (p.fps_max > 0) out.push(`FPS ≤ ${p.fps_max}`);
  if (p.vsync !== "default") out.push(`VSync ${p.vsync === "on" ? t("launch.on") : t("launch.off")}`);
  if (p.show_fps) out.push(t("launch.showFps"));
  if (p.high_priority) out.push(t("launch.priority"));
  if (p.no_focus_sleep) out.push(t("launch.noSleep"));
  if (p.exec_autoexec) out.push("+exec autoexec");
  if (p.extra.trim()) out.push(p.extra.trim());
  return out.length > 0 ? out : [t("launch.standard")];
}
