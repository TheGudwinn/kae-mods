import type { InstalledMod, Profile } from "./api";

/**
 * The mods are not as the build in use holds them: one was switched, or another one is on that the build does not know.
 * Mods of the build that are not installed do not count, the card says that separately.
 */
export function drifted(build: Profile | undefined, installed: InstalledMod[] | null): boolean {
  if (!build || !installed) return false;
  const same = (e: Profile["mods"][number], m: InstalledMod) => m.source === e.source && m.remote_id === e.remote_id;
  return installed.some((m) => {
    if (!m.remote_id) return false; // a build cannot hold it
    const e = build.mods.find((x) => same(x, m));
    return e ? e.enabled !== m.enabled : m.enabled;
  });
}

/** How many mods were switched on and off since the build was saved. */
export function buildDiff(build: Profile, installed: InstalledMod[] | null): { added: number; removed: number } {
  const held = (m: InstalledMod) => build.mods.find((x) => x.source === m.source && x.remote_id === m.remote_id);
  const ours = (installed ?? []).filter((m) => m.remote_id);
  return { added: ours.filter((m) => m.enabled && !held(m)?.enabled).length, removed: ours.filter((m) => !m.enabled && held(m)?.enabled).length };
}
