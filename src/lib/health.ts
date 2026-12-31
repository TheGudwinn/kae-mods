import { call, type InstalledMod } from "./api";
import type { CompatReport } from "./compat";
import { isModelFault } from "./compat";
import { stored } from "./stored";

/** Tell the site which installed catalog mods this game build breaks. Off until the player asks for it. */
export const shareHealth = stored<boolean>("kae.shareHealth", false, (v): v is boolean => typeof v === "boolean");
/** Catalog mods players found broken on the current build. */
export const brokenMods = stored<string[]>("kae.brokenMods", [], (v): v is string[] => Array.isArray(v) && v.every((x) => typeof x === "string"));

const ask = <T>(method: string, path: string, body?: unknown) => call<T>("squad_api", { method, path, body: body ?? null });

export async function fetchBroken(build: string) {
  const r = await ask<{ broken?: string[] }>("GET", `/api/health/?build=${build}`);
  brokenMods.set(Array.isArray(r.broken) ? r.broken : []);
}

/** A mod is broken when the check finds a fault in one of its files that is not repaired yet. Only mods that are on are judged. */
export function verdicts(mods: InstalledMod[], report: CompatReport) {
  const bad = new Set([...report.findings.filter((f) => isModelFault(f.kind)).flatMap((f) => f.mods), ...report.stuck.map((s) => s.file)]);
  const broken: number[] = [];
  const fine: number[] = [];
  for (const m of mods) {
    const id = Number(m.remote_id);
    if (!m.enabled || m.source !== "gamebanana" || !Number.isInteger(id) || id <= 0) continue;
    (m.files.some((f) => bad.has(f.name)) ? broken : fine).push(id);
  }
  return { broken: broken.slice(0, 300), fine: fine.slice(0, 300) };
}

export const tellBroken = (build: string, mods: InstalledMod[], report: CompatReport) => ask("POST", "/api/health/", { build, ...verdicts(mods, report) });
