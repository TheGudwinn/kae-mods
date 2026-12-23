import type { Skin } from "./heroSkins";
import { stored } from "./stored";

type Store = { on: boolean; pool: string[] };
/** Skins that take turns: one of them is put on every time the game is started from here. */
export const randomSkins = stored<Store>("kae.randomSkins", { on: false, pool: [] }, (v): v is Store => !!v && typeof v === "object" && typeof (v as Store).on === "boolean" && Array.isArray((v as Store).pool));

/** The game's own look of a hero can take part as well. */
export const defaultKey = (hero: string) => `default:${hero}`;

export const togglePool = (id: string) => randomSkins.set((s) => ({ ...s, pool: s.pool.includes(id) ? s.pool.filter((x) => x !== id) : [...s.pool, id] }));

/**
 * One look per hero that has at least two in the pool. A mod may dress several heroes: once it is picked or
 * turned down for one of them, the others go by that. Only skins from the pool are ever switched.
 */
export function drawSkins(byHero: Map<string, Skin[]>, pool: string[], random: () => number = Math.random): { on: Skin[]; off: Skin[] } {
  const inPool = new Set(pool);
  const heroes = [...byHero].map(([hero, skins]) => ({ hero, skins: skins.filter((s) => inPool.has(s.rid)) })).filter((h) => h.skins.length + Number(inPool.has(defaultKey(h.hero))) > 1);
  for (let i = heroes.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [heroes[i], heroes[j]] = [heroes[j], heroes[i]];
  }
  const verdict = new Map<string, { skin: Skin; on: boolean }>();
  for (const { hero, skins } of heroes) {
    let picked: string | null = skins.find((s) => verdict.get(s.key)?.on)?.key ?? null;
    if (!picked) {
      const open: (string | null)[] = skins.filter((s) => !verdict.has(s.key)).map((s) => s.key);
      if (inPool.has(defaultKey(hero))) open.push(null);
      picked = open.length ? open[Math.floor(random() * open.length)] : null;
    }
    for (const s of skins) if (!verdict.has(s.key)) verdict.set(s.key, { skin: s, on: s.key === picked });
  }
  const all = [...verdict.values()];
  return { on: all.filter((v) => v.on && !v.skin.enabled).map((v) => v.skin), off: all.filter((v) => !v.on && v.skin.enabled).map((v) => v.skin) };
}
