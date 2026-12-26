/** Squads without the network and the page. Only types are imported, so `node --test` can load this file as it is. */
import type { Look } from "../../lib/looks";

export type Shared = { at: number; look: Look };
export type Member = { id: number; name: string; avatar: string | null; joined: number; shown: string | null; looks: Shared[] };
export type Squad = { id: string; name: string; rev: number; owner: number; me: number; max: number; invite: { code: string; expires: number }; site: string; members: Member[] };
/** Whose look a hero gets: `<squad>:<hero>` to the number of the player. */
export type Picks = Record<string, number>;
/** Looks already put on or declined: `<squad>:<player>:<hero>` to the time of that look. */
export type Settled = Record<string, number>;
export type Choice = { hero: string; member: Member; shared: Shared; /** Everybody who shares this hero. */ from: Member[] };

/** One name of a hero everywhere; heroes this version does not know are left out. */
export function known(squad: Squad, codeOf: (code: string) => string | null): Squad {
  return {
    ...squad,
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
