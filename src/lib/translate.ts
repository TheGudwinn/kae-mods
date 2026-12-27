// Mod descriptions in the player's language. Only the public text of the catalog is sent out.
import { useEffect, useState, useSyncExternalStore } from "react";
import { call } from "./api";

const KEY = "kae.translate";
const heard = new Set<() => void>();
const done = new Map<string, string>();
const read = () => {
  try {
    return localStorage.getItem(KEY) !== "off";
  } catch {
    return true;
  }
};

export const autoTranslate = {
  use: () => useSyncExternalStore((f) => (heard.add(f), () => void heard.delete(f)), read),
  set: (on: boolean) => {
    try {
      localStorage.setItem(KEY, on ? "on" : "off");
    } catch {
      /* the choice lasts until restart */
    }
    heard.forEach((f) => f());
  },
};

/** Already in the language asked for: a text mostly in Cyrillic for Russian, without any for English. */
const speaks = (text: string, lang: "ru" | "en") => {
  const letters = text.match(/\p{L}/gu)?.length ?? 0;
  const cyrillic = text.match(/\p{Script=Cyrillic}/gu)?.length ?? 0;
  return lang === "ru" ? cyrillic > letters / 2 : cyrillic < letters / 10;
};

/** The text to show and whether there is a translation to switch to. */
export function useTranslated(text: string, lang: "ru" | "en") {
  const on = autoTranslate.use();
  const foreign = !!text && !speaks(text, lang);
  const key = `${lang} ${text}`;
  const [result, setResult] = useState<{ key: string; text: string | null } | null>(null);
  useEffect(() => {
    if (!on || !foreign) return;
    const kept = done.get(key);
    if (kept) return setResult({ key, text: kept });
    let stale = false;
    call<string>("translate", { text, lang }).then(
      (r) => {
        if (r) done.set(key, r);
        if (!stale) setResult({ key, text: r || null });
      },
      () => !stale && setResult({ key, text: null }),
    );
    return () => {
      stale = true;
    };
  }, [on, foreign, key, text, lang]);
  const now = result?.key === key ? result : null;
  return {
    text: on && foreign && now?.text ? now.text : text,
    foreign,
    on,
    state: !on || !foreign ? ("off" as const) : !now ? ("waiting" as const) : now.text ? ("done" as const) : ("failed" as const),
  };
}
