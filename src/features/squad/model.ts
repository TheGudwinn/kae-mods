/** Squads without the network and the page. Only types are imported, so `node --test` can load this file as it is. */
import type { Look } from "../../lib/looks";

export type Shared = { at: number; look: Look };
export type Member = { id: number; name: string; avatar: string | null; joined: number; shown: string | null; looks: Shared[] };
export type Squad = { id: string; name: string; rev: number; owner: number; me: number; max: number; invite: { code: string; expires: number }; site: string; members: Member[]; /** Absent while the site does not know them yet. */ parcels?: Parcel[]; week?: Week; album?: TeamAlbum };
export type ParcelState = "sealed" | "opened" | "kept" | "returned";
export type Parcel = { id: string; from: number; to: number; at: number; state: ParcelState; text: string; look: Look; /** Put on unseen, for one match. */ secret?: boolean };
/** A look handed in for the theme; whose it is stays unknown until the week ends. */
export type Entry = { id: string; mine: boolean; look: Look };
export type Past = { ends: number; theme: string; winners: { name: string; look: Look }[] };
export type Week = { theme: string; opens: number; ends: number; open: boolean; sent: number[]; mine: Look | null; entries: Entry[]; vote: string | null; past: Past[] };
export type TeamAlbum = { world: string | null; taken: { hero: string; member: number; mod: string }[] };
/** Whose look a hero gets: `<squad>:<hero>` to the number of the player. */
export type Picks = Record<string, number>;
/** Looks already put on or declined: `<squad>:<player>:<hero>` to the time of that look. */
export type Settled = Record<string, number>;
export type Choice = { hero: string; member: Member; shared: Shared; /** Everybody who shares this hero. */ from: Member[] };

/** One name of a hero everywhere; heroes this version does not know are left out. */
export function known(squad: Squad, codeOf: (code: string) => string | null): Squad {
  const one = (look: Look) => {
    const hero = codeOf(look.hero);
    return hero ? { ...look, hero } : null;
  };
  const all = <T extends { look: Look }>(list: T[]) =>
    list.flatMap((x) => {
      const look = one(x.look);
      return look ? [{ ...x, look }] : [];
    });
  const { parcels, week } = squad;
  return {
    ...squad,
    ...(parcels && { parcels: all(parcels) }),
    ...(week && { week: { ...week, mine: week.mine && one(week.mine), entries: all(week.entries), past: week.past.map((p) => ({ ...p, winners: all(p.winners) })) } }),
    members: squad.members.map((m) => {
      const looks = m.looks.flatMap((s) => {
        const hero = codeOf(s.look.hero);
        return hero ? [{ ...s, look: { ...s.look, hero } }] : [];
      });
      const shown = m.shown && codeOf(m.shown);
      return { ...m, looks, shown: looks.some((s) => s.look.hero === shown) ? shown : (looks[0]?.look.hero ?? null) };
    }),
  };
}

/** One look for every hero of the squad. The player's own comes first, then the one of who joined earlier. */
export function choices(squad: Squad, picks: Picks): Choice[] {
  const heroes = [...new Set(squad.members.flatMap((m) => m.looks.map((s) => s.look.hero)))];
  return heroes.map((hero) => {
    const from = squad.members.filter((m) => m.looks.some((s) => s.look.hero === hero));
    const member = from.find((m) => m.id === picks[`${squad.id}:${hero}`]) ?? from.find((m) => m.id === squad.me) ?? from[0];
    return { hero, member, shared: member.looks.find((s) => s.look.hero === hero)!, from };
  });
}

export const mark = (squad: Squad, c: Choice) => `${squad.id}:${c.member.id}:${c.hero}`;

/** The chosen looks of friends, and among them the ones the player has not answered yet. */
export const theirs = (squad: Squad, picks: Picks) => choices(squad, picks).filter((c) => c.member.id !== squad.me);
export const fresh = (squad: Squad, picks: Picks, settled: Settled) => theirs(squad, picks).filter((c) => settled[mark(squad, c)] !== c.shared.at);

/** The code out of an invitation, given as the whole link or as the code alone. */
export function inviteCode(text: string): string | null {
  const s = text.trim();
  if (/^[\w-]{8,20}$/.test(s)) return s;
  try {
    const url = new URL(s);
    const code = /^\/(ru|en)\/squad\/?$/.test(url.pathname) ? url.searchParams.get("code") : null;
    return code && /^[\w-]{8,20}$/.test(code) ? code : null;
  } catch {
    return null;
  }
}

/** A look with the skin and the sounds alone: no repainting, and no mods that were needed only for it. */
export function plainLook(look: Look): Look {
  const abilities = look.abilities.flatMap(({ class: name, sound }) => (sound === undefined ? [] : [{ class: name, sound }]));
  const used = [...new Set([look.skin, ...abilities.map((a) => (typeof a.sound === "object" ? a.sound.mod : undefined))])].filter((i): i is number => i !== undefined);
  return {
    ...look,
    mods: used.map((i) => look.mods[i]),
    skin: look.skin === undefined ? undefined : used.indexOf(look.skin),
    colors: [],
    abilities: abilities.map((a) => (typeof a.sound === "object" ? { ...a, sound: { mod: used.indexOf(a.sound.mod) } } : a)),
  };
}

const cut = (s: string, max: number) => [...s.trim()].slice(0, max).join("");
/** A skin of the catalog by itself, as a look. */
export const skinLook = (hero: string, id: string, title: string): Look => ({ format: "kae-look", version: 1, name: cut(title, 60) || id, hero, mods: [{ id, name: cut(title, 160) || id }], skin: 0, colors: [], abilities: [] });
export const skinId = (look: Look): string | null => (look.skin === undefined ? null : (look.mods[look.skin]?.id ?? null));

/** Parcels nobody has opened yet, for the badge. */
export const sealedFor = (squad: Squad) => (squad.parcels ?? []).filter((p) => p.to === squad.me && p.state === "sealed").length;

/** Who has taken which hero of the world. Places of players who left and skins this world does not have are free. */
export function takenIn<S extends { mod: string }>(squad: Squad, album: TeamAlbum, heroes: ReadonlyMap<string, readonly S[]>, nameOf: (code: string) => string | null): Map<string, { member: Member; skin: S }> {
  const out = new Map<string, { member: Member; skin: S }>();
  for (const c of album.taken) {
    const name = nameOf(c.hero);
    const skin = name ? heroes.get(name)?.find((s) => s.mod === c.mod) : undefined;
    const member = squad.members.find((m) => m.id === c.member);
    if (name && skin && member && !out.has(name)) out.set(name, { member, skin });
  }
  return out;
}
