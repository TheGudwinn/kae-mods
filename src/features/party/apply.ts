/** Putting several looks on at once and taking them off again, for the team page and for squads. */
import type { TFunction } from "i18next";
import { call, type InstalledMod, type QueueRow } from "../../lib/api";
import { HEROES, type Hero } from "../../lib/heroes";
import { lookError, looksApi, type Look, type ModState } from "../../lib/looks";
import { stored } from "../../lib/stored";

const words = (v: unknown): v is string[] => Array.isArray(v) && v.every((x) => typeof x === "string");
/** Heroes others' looks were put on, to take them off again. */
export const wornBy = stored<string[]>("kae.partyWorn", [], words);
/** Mods downloaded only for others' looks: they arrive switched on, which must not count as the player's own choice. */
const fetched = stored<string[]>("kae.partyGot", [], words);

/** A code made elsewhere may name the hero by another of its names. */
export const heroByCode = (code: string): Hero | undefined => HEROES.find((h) => h.codes.includes(code));

/** What has to be downloaded for these looks, each mod once. */
export const toDownload = (states: ModState[]) => [...new Map(states.filter((m) => m.status === "missing" && m.id).map((m) => [`${m.id}|${m.file_id}`, m])).values()];

/** Sends the mods to the download queue; returns what did not work. */
export async function queueMods(mods: ModState[], t: TFunction): Promise<string[]> {
  const failed: string[] = [];
  for (const m of mods) {
    // such a file is installed only after the player's own yes, on the page of the mod
    if (m.flagged) {
      failed.push(t("party.flagged", { name: m.name }));
      continue;
    }
    const get = (fileId: string | null) => call("enqueue_install", { modId: m.id, fileId });
    try {
      await get(m.file_id).catch((e) => (String(e).includes("no_files") ? get(null) : Promise.reject(e)));
      fetched.set((l) => [...new Set([...l, m.id!])]);
    } catch (e) {
      if (!/already_(installed|queued)/.test(String(e))) failed.push(`${m.name}: ${lookError(t, e)}`);
    }
  }
  return failed;
}

/** Waits until none of the mods is on its way; returns the names of those that did not arrive. */
export async function arrived(ids: string[], onLeft: (count: number) => void): Promise<string[]> {
  for (;;) {
    const rows = (await call<QueueRow[]>("list_queue")).filter((r) => ids.includes(r.remote_id));
    const left = rows.filter((r) => ["queued", "downloading", "installing"].includes(r.state)).length;
    if (!left) return [...new Set(rows.filter((r) => r.state !== "done" && !rows.some((x) => x.remote_id === r.remote_id && x.state === "done")).map((r) => r.name))];
    onLeft(left);
    await new Promise((done) => setTimeout(done, 1000));
  }
}

export type Dress = {
  look: Look;
  /** To be tried when the author of the mod allows no changes: the look without what we added to it. */
  plain?: Look;
};

/** Puts the looks on one after another. `done`: heroes that wear theirs now; `forbidden`: heroes whose mod may not be changed. */
export async function wearLooks(list: Dress[], t: TFunction, onStep: (hero: string) => void) {
  const [done, forbidden, plain, failed]: string[][] = [[], [], [], []];
  let repair = false;
  const got = fetched.get();
  if (got.length && list.length) {
    const mods = await call<InstalledMod[]>("list_installed");
    for (const m of mods) if (m.enabled && m.remote_id && got.includes(m.remote_id)) await call("set_mod_enabled", { id: m.id, enabled: false });
    // the ones still on their way keep their mark
    fetched.set((l) => l.filter((id) => !mods.some((m) => m.remote_id === id)));
  }
  for (const { look, plain: bare } of list) {
    const hero = heroByCode(look.hero)!;
    onStep(hero.name);
    try {
      const r = await looksApi.wear(look, hero.codes, false).catch((e) => {
        if (!bare || !String(e).includes("author_forbids")) throw e;
        plain.push(hero.name);
        return looksApi.wear(bare, hero.codes, false);
      });
      repair ||= r.repair;
      done.push(look.hero);
      wornBy.set((w) => [...new Set([...w, look.hero])]);
    } catch (e) {
      failed.push(`${hero.name}: ${lookError(t, e)}`);
      if (String(e).includes("author_forbids")) forbidden.push(look.hero);
      // these stop all the others as well
      if (/game_running|look_vanilla/.test(String(e))) break;
    }
  }
  if (repair) await call("repair_models", { auto: true }).catch((e) => failed.push(lookError(t, e)));
  return { done, forbidden, plain, failed };
}

/** Everything is as it was before `wearLooks`; returns what did not work. */
export async function takeOffLooks(t: TFunction): Promise<string[]> {
  const failed: string[] = [];
  let repair = false;
  for (const hero of [...wornBy.get()].reverse()) {
    try {
      repair = (await looksApi.back(hero)).repair || repair;
    } catch (e) {
      // already taken off or kept on the page of the hero
      if (!String(e).includes("look_gone")) {
        failed.push(`${heroByCode(hero)?.name ?? hero}: ${lookError(t, e)}`);
        continue;
      }
    }
    wornBy.set((w) => w.filter((x) => x !== hero));
  }
  if (repair) await call("repair_models", { auto: true }).catch((e) => failed.push(lookError(t, e)));
  return failed;
}
