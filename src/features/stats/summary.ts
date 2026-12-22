// Player statistics from the match history of deadlock-api.com. The rules match the ones on kaemods.cc.
import { HEROES } from "../../lib/heroData";
import { RANKS } from "./ranks";

export type Match = {
  match_id: number;
  hero_id: number;
  start_time: number;
  game_mode: number;
  match_mode: number;
  player_team: number;
  player_kills: number;
  player_deaths: number;
  player_assists: number;
  net_worth: number;
  abandoned_time_s: number | null;
  match_duration_s: number;
  match_result: number;
  player_match_outcome: number | null;
  ranked_display_badge: number | null;
  ranked_delta: number | null;
};

export type Mode = "all" | "ranked" | "unranked" | "street_brawl";

export const isWin = (m: Match) => m.match_result === m.player_team;
export const isAbandon = (m: Match) => m.player_match_outcome === 3 || (m.abandoned_time_s ?? 0) > 0;

export function modeOf(m: Match): Exclude<Mode, "all"> | "other" {
  if (m.match_mode === 3 || m.match_mode === 7) return "other"; // demo and the like
  if (m.game_mode === 4) return "street_brawl";
  return m.match_mode === 4 ? "ranked" : "unranked";
}

/** badge = tier * 10 + subtier (1..6); 0 is calibration */
export function parseBadge(badge: number | null | undefined): { tier: number; sub: number } | null {
  if (!badge || badge <= 0) return null;
  return { tier: Math.floor(badge / 10), sub: badge % 10 };
}
export const ROMAN = ["", "I", "II", "III", "IV", "V", "VI"];
export const rankName = (tier: number, ru: boolean) => {
  const x = RANKS.find((k) => k.tier === tier);
  return x ? (ru ? x.ru : x.en) : "";
};

export const heroName = (id: number, ru: boolean) => {
  const h = HEROES[id];
  return h ? (ru ? h.ru : h.en) : `#${id}`;
};

export type HeroRow = { id: number; games: number; wins: number; k: number; d: number; a: number };
export type Summary = {
  /** Finished matches. The ones the player left are counted apart and do not change the averages. */
  games: number;
  wins: number;
  abandons: number;
  kda: number;
  perMin: number; // souls per minute
  avgMinutes: number;
  form: { key: "last20" | "last100" | "last30"; games: number; wins: number }[];
  heroes: HeroRow[];
  /** Matches by the hour they started, on this computer's clock. */
  hours: number[];
  /** Newest first, the left ones included. */
  recent: Match[];
  badge: { tier: number; sub: number } | null;
  peak: number;
};

export const kda = (m: Match) => (m.player_kills + m.player_assists) / (m.player_deaths || 1);
const avg = (xs: number[]) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : 0);

/** The same numbers as on the player's page of the site. */
export function summarize(all: Match[], mode: Mode): Summary {
  const recent = all.filter((m) => modeOf(m) !== "other" && (mode === "all" || modeOf(m) === mode)).sort((a, b) => b.start_time - a.start_time);
  const ms = recent.filter((m) => !isAbandon(m));
  const hero = new Map<number, HeroRow>();
  const hours = new Array<number>(24).fill(0);
  for (const m of recent) hours[new Date(m.start_time * 1000).getHours()]++;
  for (const m of ms) {
    const h = hero.get(m.hero_id) ?? { id: m.hero_id, games: 0, wins: 0, k: 0, d: 0, a: 0 };
    h.games++;
    if (isWin(m)) h.wins++;
    h.k += m.player_kills;
    h.d += m.player_deaths;
    h.a += m.player_assists;
    hero.set(m.hero_id, h);
  }
  const part = (key: "last20" | "last100" | "last30", list: Match[]) => ({ key, games: list.length, wins: list.filter(isWin).length });
  const latest = recent[0]?.start_time ?? 0;
  const ranked = all.filter((m) => !isAbandon(m) && parseBadge(m.ranked_display_badge)).sort((x, y) => y.start_time - x.start_time);
  return {
    games: ms.length,
    wins: ms.filter(isWin).length,
    abandons: recent.length - ms.length,
    kda: avg(ms.map(kda)),
    perMin: avg(ms.map((m) => m.net_worth / (m.match_duration_s / 60 || 1))),
    avgMinutes: avg(ms.map((m) => m.match_duration_s)) / 60,
    form: [part("last20", ms.slice(0, 20)), part("last100", ms.slice(0, 100)), part("last30", ms.filter((m) => m.start_time >= latest - 30 * 86400))],
    heroes: [...hero.values()].map((h) => ({ ...h, k: h.k / h.games, d: h.d / h.games, a: h.a / h.games })).sort((x, y) => y.games - x.games),
    hours,
    recent,
    badge: parseBadge(ranked[0]?.ranked_display_badge),
    peak: Math.max(0, ...ranked.slice(0, 50).map((m) => parseBadge(m.ranked_display_badge)!.tier)),
  };
}

/** Accepts an account id, a SteamID64 or a steamcommunity.com/profiles link. */
export function parsePlayerInput(raw: string): number | null {
  const s = raw.trim();
  const m = s.match(/profiles\/(\d{15,20})/) || s.match(/^(\d{1,20})$/);
  if (!m) return null;
  const n = BigInt(m[1]);
  const base = 76561197960265728n;
  const id = n > base ? n - base : n;
  return id > 0n && id < 4294967296n ? Number(id) : null;
}
