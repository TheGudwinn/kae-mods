import { useEffect, useState } from "react";
import { call } from "./api";
import { HEROES } from "./heroData";

/** Lookup key of a hero name: lower case, no "the", no spaces or punctuation. */
export const heroKey = (name: string) => name.toLowerCase().replace(/^the /, "").replace(/[^\p{L}\p{N}]/gu, "");

const files = import.meta.glob<string>("../assets/heroes/*.webp", { eager: true, query: "?url", import: "default" });
/** Pictures shipped with the app: they show at once and without a network. */
const shipped: Record<string, string> = {};
const colors: Record<string, string> = {};
for (const h of Object.values(HEROES)) {
  const url = files[`../assets/heroes/${h.slug}.webp`];
  for (const k of [h.en, h.ru, h.slug]) {
    if (url) shipped[heroKey(k)] = url;
    colors[heroKey(k)] = h.color;
  }
}

/** The hero's own colour, a background for the cut-out portrait. */
export const heroColor = (name: string | null | undefined) => (name ? colors[heroKey(name)] : undefined);
export const heroPicture = (id: number) => (HEROES[id] ? files[`../assets/heroes/${HEROES[id].slug}.webp`] : undefined);

let cache: Record<string, string> | null = null;
let pending: Promise<Record<string, string>> | null = null;

function load(): Promise<Record<string, string>> {
  if (cache) return Promise.resolve(cache);
  pending ??= call<Record<string, string>>("hero_portraits").then(
    (r) => (cache = r ?? {}),
    () => {
      pending = null; // the next page tries again
      return {};
    },
  );
  return pending;
}

/** Hero portraits shared by the whole app. Returns a function: hero name -> picture url, or undefined.
 *  The network only adds heroes that came out after this version. */
export function useHeroPortraits(): (name: string | null | undefined) => string | undefined {
  const [map, setMap] = useState<Record<string, string>>(cache ?? {});
  useEffect(() => {
    let stale = false;
    void load().then((r) => !stale && setMap(r));
    return () => {
      stale = true;
    };
  }, []);
  return (name) => (name ? (shipped[heroKey(name)] ?? map[heroKey(name)]) : undefined);
}
