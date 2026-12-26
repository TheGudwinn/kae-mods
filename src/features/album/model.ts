// The universe album: which catalog skins belong to which world, and what follows from that.
// No imports at run time, so `node --test` can load this file as it is.

export type Skin = { mod: string; hero: string; as: string };
export type World = { id: string; name: { ru: string; en: string }; skins: Skin[] };
export type Albums = { version: number; worlds: World[] };

/** A skin of a chosen hero that is in the game folder now, ours or another manager's. */
export type Present = { key: string; rid: string; enabled: boolean };
/** The player's own choices of one world: hero -> catalog number, or "" for "leave this hero as is". */
export type Picks = Record<string, string>;

const str = (v: unknown, max: number) => (typeof v === "string" ? v.trim().slice(0, max) : "");
const obj = (v: unknown) => (v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : {});
const arr = (v: unknown, max: number) => (Array.isArray(v) ? v.slice(0, max) : []);

function skin(raw: unknown): Skin | null {
  const o = obj(raw);
  const mod = typeof o.mod === "number" || typeof o.mod === "string" ? String(o.mod) : "";
  const hero = str(o.hero, 40);
  return /^[1-9]\d{0,11}$/.test(mod) && hero ? { mod, hero, as: str(o.as, 60) || hero } : null;
}

/**
 * The data file may come from the internet or from a damaged cache: every field is checked, broken entries are
 * dropped, and `null` means there is nothing usable in it.
 */
export function parseAlbums(raw: unknown): Albums | null {
  let data = raw;
  if (typeof raw === "string") {
    try {
      data = JSON.parse(raw);
    } catch {
      return null;
    }
  }
  const o = obj(data);
  if (o.format !== 1 || !Number.isInteger(o.version) || (o.version as number) < 1) return null;
  const ids = new Set<string>();
  const worlds = arr(o.worlds, 40).flatMap((rawWorld): World[] => {
    const w = obj(rawWorld);
    const id = str(w.id, 32);
    const name = obj(w.name);
    const ru = str(name.ru, 60);
    const en = str(name.en, 60);
    if (!/^[a-z0-9-]+$/.test(id) || ids.has(id) || !(ru || en)) return [];
    // one mod plays one part in a world
    const seen = new Set<string>();
    const skins = arr(w.skins, 400).flatMap((x) => {
      const s = skin(x);
      if (!s || seen.has(s.mod)) return [];
      seen.add(s.mod);
      return [s];
    });
    if (!skins.length) return [];
    ids.add(id);
    return [{ id, name: { ru: ru || en, en: en || ru }, skins }];
  });
  return worlds.length ? { version: o.version as number, worlds } : null;
}

/** The copy shipped with the app, unless the downloaded one is readable and newer. */
export function newest(shipped: Albums, downloaded: unknown): Albums {
  const other = parseAlbums(downloaded);
  return other && other.version > shipped.version ? other : shipped;
}

export function byHero(world: World): Map<string, Skin[]> {
  const out = new Map<string, Skin[]>();
  for (const s of world.skins) out.set(s.hero, [...(out.get(s.hero) ?? []), s]);
  return out;
}

/** "Collected 7 of 21": heroes of this world that have at least one of its skins installed. */
export function progress(world: World, installed: ReadonlySet<string>): { have: number; total: number } {
  const heroes = byHero(world);
  const have = [...heroes.values()].filter((list) => list.some((s) => installed.has(s.mod))).length;
  return { have, total: heroes.size };
}

/**
 * Who plays whom: one skin a hero at most. The player's choice wins, then a skin that is already installed,
 * then the first one of the list. A hero left out on purpose is not in the result.
 */
export function lineup(world: World, installed: ReadonlySet<string>, picks: Picks = {}): Map<string, Skin> {
  const out = new Map<string, Skin>();
  for (const [hero, list] of byHero(world)) {
    if (picks[hero] === "") continue;
    out.set(hero, list.find((s) => s.mod === picks[hero]) ?? list.find((s) => installed.has(s.mod)) ?? list[0]);
  }
  return out;
}

/**
 * What putting the lineup on takes. `present` holds the installed skins of each hero.
 * `off` are other skins of these heroes that are on now, `on` chosen ones that are installed but off.
 */
export function switchPlan<P extends Present>(
  chosen: ReadonlyMap<string, Skin>,
  present: ReadonlyMap<string, readonly P[]>,
  installed: ReadonlySet<string>,
  queued: ReadonlySet<string>,
): { off: { hero: string; skin: P }[]; on: P[]; download: Skin[]; waiting: Skin[] } {
  const wanted = new Set([...chosen.values()].map((s) => s.mod));
  const off = new Map<string, { hero: string; skin: P }>();
  const on = new Map<string, P>();
  const download: Skin[] = [];
  const waiting: Skin[] = [];
  for (const [hero, s] of chosen) {
    const here = present.get(hero) ?? [];
    // a mod that is also somebody's chosen skin stays
    for (const p of here) if (p.enabled && !wanted.has(p.rid)) off.set(p.key, { hero, skin: p });
    if (installed.has(s.mod)) {
      const mine = here.filter((p) => p.rid === s.mod);
      if (mine.length && !mine.some((p) => p.enabled)) on.set(mine[0].key, mine[0]);
    } else if (queued.has(s.mod)) waiting.push(s);
    else download.push(s);
  }
  return { off: [...off.values()], on: [...on.values()], download, waiting };
}

/**
 * Whether the set kept before an earlier lineup is still the one to come back to. A lineup does not change
 * which build is in use, so another build in use means the player has moved on since, and the set of today is kept instead.
 */
export const keepsReturn = (before: { build: number; active: number | null } | null, builds: readonly { id: number; active: boolean }[]) =>
  !!before && builds.some((b) => b.id === before.build) && (builds.find((b) => b.active)?.id ?? null) === before.active;

/** The game reads 99 numbered files, twice as many with the second folder. */
export const slotLimit = (secondFolder: boolean) => (secondFolder ? 198 : 99);
