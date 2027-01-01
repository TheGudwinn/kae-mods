/** The squads of the player: asking the site, keeping the shared looks fresh and putting friends' looks on. */
import type { TFunction } from "i18next";
import { useEffect, useState, useSyncExternalStore } from "react";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import { looksApi, type Inspect, type Look } from "../../lib/looks";
import { stored } from "../../lib/stored";
import { arrived, heroByCode, queueMods, takeOffLooks, toDownload, wearLooks, wornBy } from "../party/apply";
import { known, mark, sealedFor, type Choice, type ParcelState, type Picks, type Settled, type Squad } from "./model";

export const LOOKS = 6;
const numbers = (v: unknown): v is Record<string, number> => !!v && typeof v === "object" && !Array.isArray(v) && Object.values(v).every((x) => typeof x === "number");
/** The squad the player is with now; null: none. */
export const current = stored<string | null>("kae.squad", null, (v): v is string | null => v === null || (typeof v === "string" && /^[\w-]{1,20}$/.test(v)));
/** What the team page shows: the lasting squad, or a team put together once from codes. */
export const teamMode = stored<"squad" | "codes" | "friends">("kae.teamMode", "squad", (v): v is "squad" | "codes" | "friends" => v === "squad" || v === "codes" || v === "friends");
/** A link of the site leads here. */
export function openSquad(id: string) {
  teamMode.set("squad");
  current.set(id);
}
export const picks = stored<Picks>("kae.squadPicks", {}, numbers);
export const settled = stored<Settled>("kae.squadSettled", {}, numbers);

type Brief = { id: string; name: string; count: number; rev: number };
export type Invited = { name: string; owner: { name: string; avatar: string | null }; count: number; full: boolean; member: boolean; id: string | null };
const ask = <T>(method: string, path: string, body?: unknown) => call<T>("squad_api", { method, path: `/api/squads/${path}`, body: body ?? null });
const whole = async (answer: Promise<Squad>) => known(await answer, (c) => heroByCode(c)?.codes[0] ?? null);

export const squads = {
  list: () => ask<{ squads: Brief[] }>("GET", "").then((r) => r.squads),
  create: (name: string) => whole(ask("POST", "", { name })),
  get: (id: string) => whole(ask("GET", `${id}/`)),
  /** Null: nothing changed since `rev`. */
  since: async (id: string, rev: number) => {
    const r = await ask<Squad & { same?: true }>("GET", `${id}/?rev=${rev}`);
    return r.same ? null : whole(Promise.resolve(r));
  },
  rename: (id: string, name: string) => whole(ask("PUT", `${id}/`, { name })),
  remove: (id: string) => ask<void>("DELETE", `${id}/`),
  looks: (id: string, looks: Look[], shown: string | null) => whole(ask("PUT", `${id}/looks/`, { looks, shown })),
  leave: (id: string) => ask<void>("POST", `${id}/leave/`, {}),
  kick: (id: string, member: number) => whole(ask("POST", `${id}/kick/`, { member })),
  invite: (id: string) => whole(ask("POST", `${id}/invite/`, {})),
  send: (id: string, to: number, look: Look, text: string, secret = false) => whole(ask("POST", `${id}/parcels/`, { to, look, text, secret })),
  answer: (id: string, parcel: string, state: ParcelState) => whole(ask("PUT", `${id}/parcels/${parcel}/`, { state })),
  week: (id: string, look: Look | null) => whole(ask("PUT", `${id}/week/`, { look })),
  vote: (id: string, entry: string) => whole(ask("PUT", `${id}/vote/`, { entry })),
  world: (id: string, world: string | null) => whole(ask("PUT", `${id}/album/`, { world })),
  take: (id: string, hero: string, mod: string | null) => whole(ask("PUT", `${id}/album/${hero}/`, { mod })),
  invited: (code: string) => ask<Invited>("GET", `invite/${code}/`),
  join: (code: string) => whole(ask("POST", `invite/${code}/`, {})),
};

/** Unopened parcels, for the badge at "Heroes". */
export const mail = stored<number>("kae.squadMail", 0, (v): v is number => typeof v === "number");
/** Asks the squad for new parcels now and then, whatever page is open. */
export function useMail() {
  const id = current.use();
  useEffect(() => {
    if (!id) return mail.set(0);
    const look = async () => {
      if (document.hidden) return;
      if (!(await signedIn())) return mail.set(0);
      mail.set(sealedFor(await squads.get(id)));
    };
    const quietly = () => void look().catch(() => {});
    quietly();
    const timer = setInterval(quietly, 300_000);
    return () => clearInterval(timer);
  }, [id]);
  return mail.use();
}

export const signedIn = () => call<{ id: number } | null>("account_status").then((a) => !!a);

export function squadError(t: TFunction, e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  const code = raw.startsWith("site:") ? raw.slice(5).split(":")[0] : null;
  return code ? t([`squad.err.${code}`, `community.errors.${code}`, "community.errors.server"]) : t(`squad.err.${raw.split(":")[0]}`, { defaultValue: humanizeError(t, e) });
}

/** The squad, asked again every half a minute while the page is seen. */
export function useSquad(id: string | null, onError: (e: unknown) => void) {
  const [squad, setSquad] = useState<Squad | null>(null);
  const shown = squad?.id === id ? squad : null;
  const rev = shown?.rev;
  useEffect(() => {
    if (!id) return;
    let stale = false;
    const look = (first: boolean) => {
      if (document.hidden && !first) return;
      (rev === undefined ? squads.get(id) : squads.since(id, rev)).then(
        (s) => !stale && s && setSquad(s),
        // offline for a moment: the next look will do
        (e) => !stale && (first || /auth|not_found/.test(String(e))) && onError(e),
      );
    };
    if (rev === undefined) look(true);
    const timer = setInterval(() => look(false), 30_000);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  }, [id, rev, onError]);
  useEffect(() => {
    if (shown) mail.set(sealedFor(shown));
  }, [shown]);
  return [shown, setSquad] as const;
}

/** The look the player's hero has now, ready to be shared. */
export async function mine(hero: string, name: string): Promise<Look> {
  // what a friend gave the hero is not the player's own look
  if (wornBy.get().includes(hero)) throw new Error("worn_other");
  const { author: _, based_on: __, ...look } = await looksApi.now(hero, heroByCode(hero)!.codes);
  return { ...look, name };
}

let refreshing: Promise<Squad | null> | null = null;
/** Sends the player's shared looks again when the heroes are dressed differently now. Null: nothing had to be sent. */
export function refreshMine(squad: Squad): Promise<Squad | null> {
  refreshing ??= (async () => {
    const me = squad.members.find((m) => m.id === squad.me);
    let changed = false;
    const looks: Look[] = [];
    for (const { look } of me?.looks ?? []) {
      // a hero that cannot be read now keeps what was shared
      const now = await mine(look.hero, look.name).catch(() => null);
      const other = !!now && now.mods.every((m) => m.id) && !(await looksApi.same(now, look));
      looks.push(other ? now : look);
      changed ||= other;
    }
    return changed ? squads.looks(squad.id, looks, me!.shown) : null;
  })().finally(() => (refreshing = null));
  return refreshing;
}

// ---- putting friends' looks on ---------------------------------------------------------------------
// It goes on while the player looks at another page, so its state is kept here.

type Job = { step: string; note: string; errors: string[] };
let job: Job = { step: "", note: "", errors: [] };
const watchers = new Set<() => void>();
const tell = (next: Partial<Job>) => {
  job = { ...job, ...next };
  watchers.forEach((f) => f());
};
export const useJob = () => useSyncExternalStore((f) => (watchers.add(f), () => void watchers.delete(f)), () => job);
export const clearJob = () => {
  if (!job.step) tell({ note: "", errors: [] });
};

export const settle = (squad: Squad, list: Choice[]) => settled.set((s) => ({ ...s, ...Object.fromEntries(list.map((c) => [mark(squad, c), c.shared.at])) }));

export const inspect = (look: Look): Promise<Inspect> => looksApi.inspect(look, heroByCode(look.hero)!.codes);
/** The skin of the look is here, or it needs none. */
export const wearable = (look: Look, state: Inspect | null) => {
  const skin = state?.mods.find((m) => m.role === "skin");
  return !!state && (look.skin === undefined || skin?.status === "here" || skin?.status === "other");
};

type Item = { look: Look; /** The player it comes from. */ who: string; parcel?: string };
/** Which parcel a hero wears now. */
export const wornParcel = stored<Record<string, string>>("kae.parcelWorn", {}, (v): v is Record<string, string> => !!v && typeof v === "object" && !Array.isArray(v) && Object.values(v).every((x) => typeof x === "string"));

/** Downloads what is missing, waits for it and puts the looks on. Null: something else is being put on. */
export async function putOn(list: Item[], t: TFunction, onChanged: () => void): Promise<{ good: boolean; answered: string[] } | null> {
  if (job.step) return null;
  tell({ step: t("squad.checking"), note: "", errors: [] });
  const errors: string[] = [];
  let answered: string[] = [];
  try {
    const states = [];
    for (const c of list) states.push(...(await inspect(c.look)).mods);
    const missing = toDownload(states);
    if (missing.length) {
      errors.push(...(await queueMods(missing, t)));
      const late = await arrived(missing.map((m) => m.id!), (count) => tell({ step: t("squad.downloading", { count }) }));
      errors.push(...late.map((name) => t("squad.notArrived", { name })));
      onChanged();
    }
    const [ready, bare]: Item[][] = [[], []];
    for (const c of list) (wearable(c.look, await inspect(c.look)) ? ready : bare).push(c);
    errors.push(...bare.map((c) => t("squad.noSkin", { player: c.who, hero: heroByCode(c.look.hero)!.name })));
    const r = await wearLooks(ready.map((c) => ({ look: c.look })), t, (hero) => tell({ step: `${t("party.wearing")} ${hero}` }));
    errors.push(...r.failed);
    wornParcel.set((w) => {
      const next = { ...w };
      for (const c of ready.filter((x) => r.done.includes(x.look.hero)))
        if (c.parcel) next[c.look.hero] = c.parcel;
        else delete next[c.look.hero];
      return next;
    });
    // what its author forbids will not work next time either
    answered = [...r.done, ...r.forbidden];
    tell({ note: r.done.length ? t("squad.worn", { done: r.done.length, total: list.length }) : "" });
  } catch (e) {
    errors.push(squadError(t, e));
  } finally {
    tell({ step: "", errors });
    onChanged();
  }
  return { good: !errors.length, answered };
}

/** Puts the chosen looks of friends on. True when everything went well. */
export async function dress(squad: Squad, list: Choice[], t: TFunction, onChanged: () => void): Promise<boolean> {
  const r = await putOn(list.map((c) => ({ look: c.shared.look, who: c.member.name })), t, onChanged);
  if (r) settle(squad, list.filter((c) => r.answered.includes(c.hero)));
  return !!r?.good;
}

/** The parcel stays on the hero and is the player's own look from now on. */
export async function keepParcel(look: Look, from: string) {
  await looksApi.keep(look.hero).catch((e) => {
    if (!String(e).includes("look_gone")) throw e;
  });
  wornBy.set((w) => w.filter((h) => h !== look.hero));
  wornParcel.set(({ [look.hero]: _, ...rest }) => rest);
  await looksApi.put({ ...look, author: from.slice(0, 40) }, null);
}
export async function returnParcel(look: Look) {
  await looksApi.back(look.hero).catch((e) => {
    if (!String(e).includes("look_gone")) throw e;
  });
  wornBy.set((w) => w.filter((h) => h !== look.hero));
  wornParcel.set(({ [look.hero]: _, ...rest }) => rest);
}

export async function undress(t: TFunction, onChanged: () => void) {
  if (job.step) return;
  tell({ step: t("party.returning"), note: "", errors: [] });
  let errors: string[] = [];
  try {
    errors = await takeOffLooks(t);
  } catch (e) {
    errors = [squadError(t, e)];
  }
  tell({ step: "", errors, note: errors.length ? "" : t("party.returned") });
  onChanged();
}
