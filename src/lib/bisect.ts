import { useCallback, useEffect, useState } from "react";

/**
 * The search for the mod that breaks the game. A unit is one mod, whoever installed it: `mod:<id>` or `group:<key>`.
 * It is kept on disk: half of the mods are off while it runs, so closing the app must not lose the way back.
 */
export type Search = {
  /** Units that were on at the start; put back at the end. */
  origin: string[];
  /** Units that may still be the cause. */
  suspects: string[];
  /** Units that are off for the current test. */
  off: string[];
  /**
   * none: everything is off, is it the mods at all?  half: the halving.  verify: only the last suspect is off.
   * found: switching off the one suspect cures the game.  clean: the game breaks without mods too.
   * mixed: no single mod is the cause.
   */
  phase: "none" | "half" | "verify" | "found" | "clean" | "mixed";
  step: number;
  names: Record<string, string>;
  /** Mods that could not take part (only some of their files are on, or the files cannot be renamed). */
  skipped: string[];
  /** The files of these did not change the last time; the test is not ready until they do. */
  failed: string[];
  /** The search is being ended with these mods off, but some files did not change yet. */
  ending?: string[];
};

export const over = (s: Search) => s.phase === "found" || s.phase === "clean" || s.phase === "mixed";

export function begin(units: { key: string; name: string }[], skipped: string[]): Search {
  const all = units.map((u) => u.key);
  return { origin: all, suspects: all, off: all, phase: "none", step: 1, names: Object.fromEntries(units.map((u) => [u.key, u.name])), skipped, failed: [] };
}

/** `suspects` hold the cause; `proven`: the game was fine with exactly these off. */
function narrow(s: Search, suspects: string[], proven: boolean): Search {
  const step = s.step + 1;
  if (suspects.length === 1) return { ...s, suspects, off: suspects, phase: proven ? "found" : "verify", step };
  return { ...s, suspects, off: suspects.slice(Math.ceil(suspects.length / 2)), phase: "half", step };
}

/** The player's answer to the current test: is the problem still there? */
export function answer(s: Search, still: boolean): Search {
  if (s.phase === "none") return still ? { ...s, off: [], phase: "clean" } : narrow(s, s.origin, true);
  if (s.phase === "half") return still ? narrow(s, s.suspects.filter((k) => !s.off.includes(k)), false) : narrow(s, s.off, true);
  if (s.phase === "verify") return still ? { ...s, off: [], phase: "mixed" } : { ...s, phase: "found" };
  return s;
}

/** About how many more tests are needed. */
export const testsLeft = (s: Search) => (s.phase === "verify" ? 1 : Math.max(1, Math.ceil(Math.log2(s.suspects.length)) + (s.phase === "none" ? 1 : 0)));

const KEY = "kae.bisect";
const read = (): Search | null => {
  try {
    const s = JSON.parse(localStorage.getItem(KEY) ?? "null") as Search | null;
    return s && Array.isArray(s.origin) && Array.isArray(s.off) ? s : null;
  } catch {
    return null;
  }
};

/** `put` brings the units to the wanted state and names those it could not change. */
export type Put = (on: string[], off: string[]) => Promise<string[]>;

export function useBisect(put: Put) {
  const [search, setSearch] = useState<Search | null>(read);
  const [working, setWorking] = useState(false);
  const save = useCallback((s: Search | null) => {
    try {
      if (s) localStorage.setItem(KEY, JSON.stringify(s));
      else localStorage.removeItem(KEY);
    } catch {
      /* lasts until restart */
    }
    setSearch(s);
  }, []);
  useEffect(() => {
    const again = (e: StorageEvent) => e.key === KEY && setSearch(read());
    window.addEventListener("storage", again);
    return () => window.removeEventListener("storage", again);
  }, []);

  /** Saved before the files change: if the app dies half way, the same step can be repeated. */
  const go = async (s: Search) => {
    save(s);
    setWorking(true);
    try {
      const failed = await put(s.origin.filter((k) => !s.off.includes(k)), s.off);
      if (s.phase === "none" && failed.length > 0) {
        // these stay on, so they cannot be tested: the search goes on without them
        const rest = s.origin.filter((k) => !failed.includes(k));
        await put(failed, []); // some of their files may have changed before the failure
        save(rest.length > 0 ? { ...s, origin: rest, suspects: rest, off: rest, skipped: [...s.skipped, ...failed.map((k) => s.names[k] ?? k)] } : null);
      } else save({ ...s, failed });
    } finally {
      setWorking(false);
    }
  };
  /** Ends the search. The mods in `off` stay off, all the others are switched back on. */
  const finish = async (off: string[] = []) => {
    if (!search) return;
    setWorking(true);
    try {
      const failed = await put(search.origin.filter((k) => !off.includes(k)), off);
      // the way back is kept until every file is back
      save(failed.length > 0 ? { ...search, ending: off, failed } : null);
    } finally {
      setWorking(false);
    }
  };
  return { search, working, start: (units: { key: string; name: string }[], skipped: string[]) => go(begin(units, skipped)), answer: (still: boolean) => (search ? go(answer(search, still)) : Promise.resolve()), retry: () => (!search ? Promise.resolve() : search.ending ? finish(search.ending) : go(search)), finish };
}
export type BisectApi = ReturnType<typeof useBisect>;
