import type { TFunction } from "i18next";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "./api";
import { humanizeError } from "./format";

export type CompatFinding = { kind: string; severity: string; model: string; mods: string[] };
export type FixedMod = { file: string; models: string[] };
export type CompatReport = {
  findings: CompatFinding[];
  /** Mods whose hero models were repaired and are covered by the compatibility package. */
  fixed: FixedMod[];
  /** Mods whose models the player keeps as they are, though the repair could change them. */
  kept: FixedMod[];
  /** Switched-off mods the repair can change; it happens once they are on. */
  off: FixedMod[];
  /** Mods only their author can bring up to date. */
  stuck: FixedMod[];
  /** The fixes each mod's models need, one by one, and whether each is switched on. */
  parts: { file: string; part: FixPart; on: boolean }[];
  /** Texts, sound lists and layouts of the enabled mods that are older than the game's. */
  data: DataFix[];
  details: { mods_scanned: number; mods_unreadable: string[]; hero_models: number; models_looked_into: number; skipped: [string, string, string][] };
};
export type FixPart = "camera" | "sound" | "limbs";
export type DataFix = { file: string; path: string; kind: "text_old" | "events_old" | "hud_old"; missing: number; state: "needs" | "fixed" | "offered" };
export type RepairResult = { fixed: string[]; skipped: [string, string][]; /** Nothing was repaired, the package was only switched back on. */ reconnected?: boolean };

/** Findings about a model itself: its camera or its movement sounds. */
export const isModelFault = (kind: string) => kind.startsWith("camera_") || kind === "sound_tags_old" || kind === "sound_tags_missing";

export type ModRepair = { name: string; state: "needs" | "off" | "stuck" | "fixed" | "kept"; files: string[]; kinds: string[]; models: string[] };

/** The report turned around: one row for every mod, those that need the repair first. */
export function modRepairs(report: CompatReport, nameOf: (file: string) => string): ModRepair[] {
  const rows = new Map<string, ModRepair>();
  const add = (state: ModRepair["state"], file: string, models: string[], kind?: string) => {
    const name = nameOf(file);
    const row = rows.get(`${state} ${name}`) ?? { name, state, files: [], kinds: [], models: [] };
    rows.set(`${state} ${name}`, row);
    const put = (list: string[], v: string) => void (list.includes(v) || list.push(v));
    put(row.files, file);
    if (kind) put(row.kinds, kind);
    models.forEach((m) => put(row.models, m));
  };
  for (const f of report.findings) if (isModelFault(f.kind)) f.mods.forEach((m) => add("needs", m, [f.model], f.kind));
  for (const x of report.off) add("off", x.file, x.models);
  for (const x of report.stuck) add("stuck", x.file, x.models);
  for (const x of report.fixed) add("fixed", x.file, x.models);
  for (const x of report.kept) add("kept", x.file, x.models);
  const order = { needs: 0, stuck: 1, off: 2, fixed: 3, kept: 4 };
  return [...rows.values()].sort((a, b) => order[a.state] - order[b.state] || a.name.localeCompare(b.name));
}

/** What the check says about one mod: it still needs the repair, or it has been repaired. */
export type CamState = { state: "needs" | "stuck" | "fixed" | "kept"; models: string[] };

/** What a repair before the launch or after a game update did: addon files repaired, and those left to their authors. */
export type AutoFix = { fixed: string[]; stuck: string[] };

const AUTO_KEY = "kae.autoFix";
/** Repair without a click before the game starts and after it was updated. On unless the player switched it off. */
export const autoFix = {
  on: () => {
    try {
      return localStorage.getItem(AUTO_KEY) !== "off";
    } catch {
      return true;
    }
  },
  set: (v: boolean) => {
    try {
      localStorage.setItem(AUTO_KEY, v ? "on" : "off");
    } catch {
      /* lasts until restart */
    }
  },
};

export type Compat = {
  report: CompatReport | null;
  scanning: boolean;
  repairing: boolean;
  error: string | null;
  done: RepairResult | null;
  scan: () => Promise<void>;
  repair: () => Promise<void>;
  fix: () => Promise<AutoFix>;
  /** Keeps the models of these files as the author made them, or allows the repair again; `part`: one fix only. */
  keep: (files: string[], on: boolean, part?: FixPart) => Promise<void>;
  /** Uses the game's sound list instead of the mod's older copy, or the mod's again. */
  gameSounds: (file: string, path: string, on: boolean) => Promise<void>;
  /** Takes the newest repair back and stops repairing without a click, so it does not come back. */
  undoRepair: () => Promise<void>;
  canUndo: boolean;
};

export const shortName = (n: string) => n.replace(/\.disabled$/i, "");

/** Findings the repair can act on. */
export const isFixable = (f: CompatFinding) => isModelFault(f.kind) || f.kind === "text_old" || f.kind === "events_old" || f.kind === "package_inactive" || f.kind === "compat_stale";

/** Whether the mod made of these files (names as in the addons folder) needs the repair or has had it; null when it is fine. */
export function camStateOf(report: CompatReport | null, files: string[]): CamState | null {
  if (!report) return null;
  const names = new Set(files.map(shortName));
  const models = new Set<string>();
  for (const f of report.findings) if (isModelFault(f.kind) && f.mods.some((m) => names.has(shortName(m)))) models.add(f.model);
  for (const x of report.off) if (names.has(shortName(x.file))) x.models.forEach((m) => models.add(m));
  if (models.size > 0) return { state: "needs", models: [...models] };
  for (const x of report.stuck) if (names.has(shortName(x.file))) x.models.forEach((m) => models.add(m));
  if (models.size > 0) return { state: "stuck", models: [...models] };
  for (const x of report.fixed) if (names.has(shortName(x.file))) x.models.forEach((m) => models.add(m));
  if (models.size > 0) return { state: "fixed", models: [...models] };
  for (const x of report.kept) if (names.has(shortName(x.file))) x.models.forEach((m) => models.add(m));
  return models.size > 0 ? { state: "kept", models: [...models] } : null;
}

/** What to tell after a repair: the count when models were repaired, that the package is back on, or nothing at all. */
export function repairTitle(t: TFunction, done: RepairResult): string | null {
  if (done.fixed.length > 0) return t("fixes.compat.repaired", { count: done.fixed.length });
  return done.reconnected ? t("fixes.compat.reconnected") : null;
}

/** Scan and repair of hero models, shared by the library and the fixes page. */
export function useCompat(): Compat {
  const { t } = useTranslation();
  const [report, setReport] = useState<CompatReport | null>(null);
  const [scanning, setScanning] = useState(false);
  const [repairing, setRepairing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<RepairResult | null>(null);
  const [canUndo, setCanUndo] = useState(false);
  const running = useRef(false);
  const again = useRef(false);
  const cleaned = useRef(false); // an out-of-date package was already cleaned automatically for this state

  const scan = useCallback(async () => {
    if (running.current) {
      again.current = true; // the files changed while scanning: scan once more afterwards
      return;
    }
    running.current = true;
    setScanning(true);
    setError(null);
    try {
      do {
        again.current = false;
        // recoloured textures follow their mods; while the game is running this waits for the next scan
        await call("sync_recolors").catch((e) => {
          if (!String(e).includes("game_running")) console.error("recolors", e);
        });
        const r = await call<CompatReport>("scan_compat");
        setReport(r);
        setCanUndo(await call<boolean>("can_undo_repair").catch(() => false));
        // a package made from mods that have changed since overrides the real models and shows up as red shapes
        // in the game: rebuild it at once, without waiting for a click
        // the same when the game was updated or another manager's search path put the package out of play
        if (r.findings.some((f) => f.kind === "compat_stale" || f.kind === "package_inactive")) {
          if (!cleaned.current) {
            cleaned.current = true;
            try {
              await call("repair_models", { auto: true });
              again.current = true;
            } catch (e) {
              if (!String(e).includes("game_running")) throw e;
              cleaned.current = false; // the game has the file open: the next scan tries again
            }
          }
        } else cleaned.current = false;
      } while (again.current);
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      running.current = false;
      setScanning(false);
    }
  }, [t]);

  const repair = useCallback(async () => {
    setRepairing(true);
    setError(null);
    try {
      const wasInactive = report?.findings.some((f) => f.kind === "package_inactive") ?? false;
      const r = await call<RepairResult>("repair_models", { auto: false });
      setDone({ ...r, reconnected: wasInactive && r.fixed.length === 0 });
      await scan();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setRepairing(false);
    }
  }, [scan, report, t]);

  /** Looks now and repairs what can be repaired. */
  const fix = useCallback(async (): Promise<AutoFix> => {
    const faulty = (r: CompatReport) => r.findings.filter((f) => isModelFault(f.kind) || f.kind === "text_old" || f.kind === "events_old").flatMap((f) => f.mods);
    let r = await call<CompatReport>("scan_compat");
    let fixed: string[] = [];
    if (r.findings.some(isFixable)) {
      const needed = faulty(r);
      await call("repair_models", { auto: false });
      r = await call<CompatReport>("scan_compat");
      const still = new Set(faulty(r));
      fixed = [...new Set(needed.filter((f) => !still.has(f)))];
    }
    setReport(r);
    // switched-off mods are not the player's concern right now
    return { fixed, stuck: r.stuck.map((x) => x.file).filter((f) => !/\.disabled$/i.test(f)) };
  }, []);

  const keep = useCallback(async (files: string[], on: boolean, part?: FixPart) => {
    setRepairing(true);
    setError(null);
    setDone(null);
    try {
      await call("keep_original", { files, on, part });
      // the repaired copy has to leave the package for the original to show, or be made again with one fix less
      await call("repair_models", { auto: !(part && !on) });
      await scan();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setRepairing(false);
    }
  }, [scan, t]);

  const change = useCallback(
    async (run: () => Promise<unknown>) => {
      setRepairing(true);
      setError(null);
      setDone(null);
      try {
        await run();
        await scan();
      } catch (e) {
        setError(humanizeError(t, e));
      } finally {
        setRepairing(false);
      }
    },
    [scan, t],
  );
  const gameSounds = useCallback(
    (file: string, path: string, on: boolean) =>
      change(async () => {
        await call("use_game_sounds", { file, path, on });
        await call("repair_models", { auto: false });
      }),
    [change],
  );
  const undoRepair = useCallback(
    () =>
      change(async () => {
        autoFix.set(false);
        await call("undo_repair");
      }),
    [change],
  );

  // The game updates while the launcher is open or closed: scan at start and when the window is used again
  // (at most every ten minutes), so a package an update put out of play is rebuilt without a click.
  useEffect(() => {
    let last = Date.now();
    void scan();
    const onFocus = () => {
      if (Date.now() - last < 10 * 60 * 1000) return;
      last = Date.now();
      void scan();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [scan]);

  return { report, scanning, repairing, error, done, scan, repair, fix, keep, gameSounds, undoRepair, canUndo };
}
