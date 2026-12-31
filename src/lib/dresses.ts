import { isKindCategory } from "./format";

const SKIN_KINDS = ["skins", "model-replacement"];

/** Whether a catalog mod of this category puts something on a hero, so it can be tried on. */
export const dressesHero = (category: string | null | undefined) => !!category && (!isKindCategory(category) || SKIN_KINDS.includes(category.toLowerCase().replace(/\s+/g, "-")));
