import { call, type Mod, type ModDetails } from "./api";
import { stored } from "./stored";

/** Mods marked with a star, newest first. The whole card is kept, so the list opens without the network. */
export const favMods = stored<Mod[]>("kae.favMods", [], (v): v is Mod[] => Array.isArray(v) && v.every((m) => typeof m?.id === "string" && typeof m?.name === "string"));

export const toggleFavMod = (m: Mod) => favMods.set((list) => (list.some((x) => x.id === m.id) ? list.filter((x) => x.id !== m.id) : [m, ...list]));

/** Adds mods by catalog number; returns how many the catalog knew. */
export async function addFavIds(ids: string[]): Promise<number> {
  const todo = ids.filter((id) => /^s?\d+$/.test(id) && !favMods.get().some((m) => m.id === id));
  let added = 0;
  for (let i = 0; i < todo.length; i += 3) {
    const got = await Promise.all(todo.slice(i, i + 3).map((id) => call<ModDetails>("mod_details", { id }).then((d) => d.summary, () => null)));
    const found = got.filter((m): m is Mod => !!m);
    added += found.length;
    favMods.set((list) => [...list, ...found.filter((m) => !list.some((x) => x.id === m.id))]);
  }
  return added;
}
