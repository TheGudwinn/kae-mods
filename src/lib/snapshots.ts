import type { InstalledMod } from "./api.ts";
import type { ForeignGroup } from "./foreign.ts";
import { stored } from "./stored.ts";

/** Which mods were on at a moment, so it can be brought back: after a patch, a search or a clean-up. */
export type Snapshot = { at: number; build: string | null; auto: boolean; mods: Record<string, boolean> };

export const SNAPSHOTS = 5;
export const snapshots = stored<Snapshot[]>("kae.snapshots", [], (v): v is Snapshot[] => Array.isArray(v) && v.every((s) => !!s && typeof s.at === "number" && !!s.mods && typeof s.mods === "object"));

const own = (id: number) => `m${id}`;
const other = (key: string) => `f${key}`;

export function stateNow(mods: InstalledMod[], groups: ForeignGroup[]): Record<string, boolean> {
  const out: Record<string, boolean> = {};
  for (const m of mods) out[own(m.id)] = m.enabled;
  for (const g of groups) out[other(g.key)] = g.files.some((f) => !/\.disabled$/i.test(f.name));
  return out;
}

export function takeSnapshot(mods: InstalledMod[], groups: ForeignGroup[], build: string | null, auto: boolean) {
  snapshots.set((list) => [{ at: Date.now(), build, auto, mods: stateNow(mods, groups) }, ...list].slice(0, SNAPSHOTS));
}

/** What has to be switched to get back. Mods installed since are left as they are. */
export function changesTo(snap: Snapshot, mods: InstalledMod[], groups: ForeignGroup[]) {
  const now = stateNow(mods, groups);
  const differs = (key: string, to: boolean) => key in snap.mods && snap.mods[key] === to && now[key] !== to;
  return {
    on: { ids: mods.filter((m) => differs(own(m.id), true)).map((m) => m.id), groups: groups.filter((g) => differs(other(g.key), true)) },
    off: { ids: mods.filter((m) => differs(own(m.id), false)).map((m) => m.id), groups: groups.filter((g) => differs(other(g.key), false)) },
  };
}
