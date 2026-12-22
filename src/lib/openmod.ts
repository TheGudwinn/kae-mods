import type { Mod } from "./api";
import type { CachedMod } from "./modcache";

/** Enough of a catalog entry to open the mod's window: the window asks the catalog for the rest itself. */
export const modOf = (id: string, name: string, version: string | null, c?: CachedMod | null): Mod => ({
  source: "gamebanana",
  id,
  name: c?.name ?? name,
  author: c?.author ?? null,
  category: c?.category ?? null,
  thumbnail: c?.thumbnail ?? null,
  version,
  likes: 0,
  views: 0,
  updated_at: c?.updated_at ?? 0,
  page_url: c?.page_url ?? `https://gamebanana.com/mods/${id}`,
});
