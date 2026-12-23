import { useEffect } from "react";
import { stored } from "./stored";

export type NsfwMode = "blur" | "hide" | "show";
/** What to do with the pictures of mods the catalog marks as 18+. */
export const nsfwMode = stored<NsfwMode>("kae.nsfw", "blur", (v): v is NsfwMode => v === "blur" || v === "hide" || v === "show");

/** Puts the choice on the page; the style sheet covers pictures with the class `nsfw`. */
export function useNsfwAttribute() {
  const mode = nsfwMode.use();
  useEffect(() => {
    document.documentElement.dataset.nsfw = mode;
  }, [mode]);
}

export const cover = (m: { nsfw?: boolean }, base = "") => (m.nsfw ? `${base} nsfw` : base);
