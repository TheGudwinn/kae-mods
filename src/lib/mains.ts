import { stored } from "./stored";

/** The heroes a player calls their own, in the order they were marked. They go first in the wardrobe and, later, onto the site. */
export const MAINS = 4;
export const mainHeroes = stored<string[]>("kae.mainHeroes", [], (v): v is string[] => Array.isArray(v) && v.length <= MAINS && v.every((x) => typeof x === "string"));
export const toggleMain = (name: string) => mainHeroes.set((list) => (list.includes(name) ? list.filter((x) => x !== name) : list.length < MAINS ? [...list, name] : list));
