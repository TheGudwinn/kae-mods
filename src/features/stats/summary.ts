// Player statistics from the match history of deadlock-api.com. The rules match the ones on keamods.ru.
import { HEROES } from "./heroes";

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

export const TIERS = ["Initiate", "Seeker", "Alchemist", "Arcanist", "Ritualist", "Emissary", "Archon", "Oracle", "Phantom", "Ascendant", "Eternus"];
const TIERS_RU = ["Посвящённый", "Искатель", "Алхимик", "Арканист", "Ритуалист", "Эмиссар", "Архонт", "Оракул", "Фантом", "Восходящий", "Этернус"];

/** badge = tier * 10 + subtier (1..6) */
export function rankName(badge: number | null | undefined, ru: boolean): string | null {
  if (!badge || badge <= 0) return null;
  const tier = Math.floor(badge / 10);
  const sub = badge % 10;
  const name = (ru ? TIERS_RU : TIERS)[tier - 1];
  return name ? `${name} ${sub}` : null;
}

export const heroName = (id: number, ru: boolean) => {
  const h = HEROES[id];
  return h ? (ru ? h.ru : h.en) : `#${id}`;
};

export type HeroRow = { id: number; games: number; wins: number; kills: number; deaths: number; assists: number };
export type Summary = {
  games: number;
  wins: number;
  abandons: number;
  kda: number;
  perMin: number; // souls per minute
  avgMinutes: number;
  form: boolean[]; // newest first
  streak: { win: boolean; n: number } | null;
  heroes: HeroRow[];
  badge: number | null;
  delta: number; // rank points over the ranked games in the set
};

const safe = (a: number, b: number) => (b ? a / b : 0);

export function summarize(all: Match[], mode: Mode): Summary {
  const ms = all
    .filter((m) => modeOf(m) !== "other" && (mode === "all" || modeOf(m) === mode))
    .sort((a, b) => b.start_time - a.start_time);
  const wins = ms.filter(isWin).length;
  let k = 0, d = 0, a = 0, souls = 0, secs = 0, delta = 0;
  const hero = new Map<number, HeroRow>();
  for (const m of ms) {
    k += m.player_kills; d += m.player_deaths; a += m.player_assists;
    souls += m.net_worth; secs += m.match_duration_s;
    delta += m.ranked_delta ?? 0;
    const h = hero.get(m.hero_id) ?? { id: m.hero_id, games: 0, wins: 0, kills: 0, deaths: 0, assists: 0 };
    h.games++; if (isWin(m)) h.wins++;
    h.kills += m.player_kills; h.deaths += m.player_deaths; h.assists += m.player_assists;
    hero.set(m.hero_id, h);
  }
  const form = ms.slice(0, 20).map(isWin);
  let streak: Summary["streak"] = null;
  if (form.length) {
    let n = 0;
    while (n < form.length && form[n] === form[0]) n++;
    streak = { win: form[0], n };
  }
  const ranked = all.filter((m) => modeOf(m) === "ranked" && m.ranked_display_badge).sort((x, y) => y.start_time - x.start_time);
  return {
    games: ms.length,
    wins,
    abandons: ms.filter(isAbandon).length,
    kda: safe(k + a, d || 1),
    perMin: safe(souls, secs / 60),
    avgMinutes: safe(secs, ms.length) / 60,
    form,
    streak,
    heroes: [...hero.values()].sort((x, y) => y.games - x.games),
    badge: ranked[0]?.ranked_display_badge ?? null,
    delta,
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
