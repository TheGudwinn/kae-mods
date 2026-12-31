import { stored } from "../../lib/stored";

/** The player's own groups of mods in the library: a name and the rows it holds. Kept on this computer. */
export type Group = { name: string; keys: string[] };

export const groupList = stored<Group[]>("kae.libGroups", [], (v): v is Group[] => Array.isArray(v) && v.every((g) => !!g && typeof g.name === "string" && Array.isArray(g.keys)));

/** Puts rows into the group of this name, making it if there is none. */
export function addToGroup(name: string, keys: string[]) {
  const title = name.trim().slice(0, 32);
  if (!title || keys.length === 0) return;
  groupList.set((list) => {
    const same = list.find((g) => g.name === title);
    if (!same) return [...list, { name: title, keys }];
    return list.map((g) => (g === same ? { ...g, keys: [...new Set([...g.keys, ...keys])] } : g));
  });
}

export const takeFromGroup = (name: string, keys: string[]) => groupList.set((list) => list.map((g) => (g.name === name ? { ...g, keys: g.keys.filter((k) => !keys.includes(k)) } : g)));
export const dropGroup = (name: string) => groupList.set((list) => list.filter((g) => g.name !== name));
