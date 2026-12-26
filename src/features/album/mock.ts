// Stand-in catalog data of the album for the browser preview (see src/lib/mock.ts). `?album` also installs one
// whole world, to look at a finished album.
import worlds from "../../../content/worlds.json";
import type { AddonContent, InstalledMod, Mod } from "../../lib/api";
import { HEROES } from "../../lib/heroes";

const all = worlds.worlds.flatMap((w) => w.skins);

export function albumMod(id: unknown, like: Mod[]): Mod | undefined {
  const s = all.find((x) => String(x.mod) === id);
  return s && { ...like[s.mod % like.length], id: String(s.mod), name: `${s.as} as ${s.hero}`, category: "Skins", thumbnail: like[s.mod % 3].thumbnail };
}

export const albumInstalled = (): InstalledMod[] =>
  !new URLSearchParams(location.search).has("album")
    ? []
    : (worlds.worlds.find((w) => w.id === "minecraft")?.skins ?? []).map((s, i) => ({
        id: 900 + i,
        source: "gamebanana",
        name: `${s.as} as ${s.hero}`,
        version: "1.0",
        remote_id: String(s.mod),
        slot: 20 + i,
        enabled: true,
        game_build: null,
        files: [{ name: `pak${20 + i}_dir.vpk`, size: 1_000_000, present: true, enabled: true }],
      }));

/** What is inside those files: the model of the hero they dress. */
export const albumContents = (): AddonContent[] =>
  albumInstalled().map((m) => {
    const code = HEROES.find((h) => m.name.endsWith(` as ${h.name}`))?.codes[0] ?? "";
    return { name: m.files[0].name, content: { sounds: 0, folders: [], heroes: [], model_heroes: [{ code, files: 9 }] } as unknown as AddonContent["content"] };
  });
