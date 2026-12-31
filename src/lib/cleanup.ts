import type { ConflictPair, InstalledMod } from "./api.ts";

const bare = (name: string) => name.replace(/\.disabled$/i, "");

/** Mods that can go without the game looking any different. */
export function leftovers(mods: InstalledMod[], files: Map<string, number>, pairs: ConflictPair[]) {
  // the same catalog mod installed more than once: all but the one that is on (or the newest) are extra
  const byPage = new Map<string, InstalledMod[]>();
  for (const m of mods) if (m.remote_id) byPage.set(`${m.source} ${m.remote_id}`, [...(byPage.get(`${m.source} ${m.remote_id}`) ?? []), m]);
  const copies = [...byPage.values()].flatMap((list) => [...list].sort((a, b) => Number(b.enabled) - Number(a.enabled) || b.id - a.id).slice(1));
  // every file of the mod is taken over by mods above it
  const taken = new Map<string, number>();
  for (const p of pairs) taken.set(bare(p.loser), (taken.get(bare(p.loser)) ?? 0) + p.count);
  const hidden = mods.filter((m) => m.enabled && m.files.length > 0 && m.files.every((f) => (files.get(bare(f.name)) ?? 0) > 0 && (taken.get(bare(f.name)) ?? 0) >= files.get(bare(f.name))!));
  const off = mods.filter((m) => !m.enabled && !copies.includes(m));
  return { copies, hidden, off };
}

export const sizeOf = (list: InstalledMod[]) => list.reduce((n, m) => n + m.files.reduce((s, f) => s + f.size, 0), 0);
