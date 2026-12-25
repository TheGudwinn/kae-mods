import type { TFunction } from "i18next";
import type { AddonContent, InstalledMod } from "./api";
import { groupTitle, type ForeignGroup } from "./foreign";
import { heroOfCode } from "./heroes";
import type { CachedMod } from "./modcache";

export type Skin = {
  key: string;
  /** Stays the same between runs and managers: the catalog number when there is one. */
  rid: string;
  title: string;
  thumb: string | null;
  /** File in the addons folder (without `.disabled`) that carries this hero's model. */
  file: string;
  slot: number;
  enabled: boolean;
  own: number | null;
  foreign: ForeignGroup | null;
  /** The folder name this mod uses for the hero (`archer`), needed to find its model. */
  code: string;
};

const slotOf = (name: string) => {
  const m = /pak(\d+)_dir/i.exec(name);
  if (!m) return 99;
  // the second folder comes after the first
  return Number(m[1]) + (name.startsWith("../") ? 99 : 0);
};
const plain = (n: string) => n.replace(/\.disabled$/i, "");

/** Hero name -> one skin per mod (a mod that ships several VPKs still counts once). */
export function skinsByHero(mods: InstalledMod[], groups: ForeignGroup[], known: Record<string, CachedMod | null>, contents: AddonContent[], t: TFunction): Map<string, Skin[]> {
  const heroOf = new Map(contents.map((c) => [c.name, c.content.model_heroes ?? []] as const));
  const out = new Map<string, Map<string, Skin & { weight: number }>>();
  const add = (code: string, weight: number, s: Omit<Skin, "code">) => {
    const hero = heroOfCode(code);
    if (!hero) return;
    const per = out.get(hero.name) ?? new Map();
    const cur = per.get(s.key);
    if (!cur || weight > cur.weight) per.set(s.key, { ...s, code, weight });
    out.set(hero.name, per);
  };
  for (const m of mods) {
    const cat = m.remote_id ? known[m.remote_id] : null;
    for (const f of m.files) {
      for (const h of heroOf.get(plain(f.name)) ?? []) {
        add(h.code, h.files, { key: `m${m.id}`, rid: m.remote_id ?? `m${m.id}`, title: m.name, thumb: cat?.thumbnail ?? null, file: plain(f.name), slot: slotOf(f.name), enabled: m.enabled, own: m.id, foreign: null });
      }
    }
  }
  for (const g of groups) {
    for (const f of g.files) {
      const cat = g.id ? known[g.id] : null;
      for (const h of f.content?.model_heroes ?? []) {
        add(h.code, h.files, { key: `f${g.key}`, rid: g.id ?? g.key, title: groupTitle(g, known, t), thumb: cat?.thumbnail ?? null, file: plain(f.name), slot: slotOf(f.name), enabled: g.enabled > 0, own: null, foreign: g });
      }
    }
  }
  return new Map([...out].map(([name, per]) => [name, [...per.values()]] as const));
}
