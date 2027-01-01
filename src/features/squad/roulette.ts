// The roulette: a surprise parcel is put on without being shown, and comes off when the match is over.
import type { TFunction } from "i18next";
import { useEffect } from "react";
import type { Look } from "../../lib/looks";
import { stored } from "../../lib/stored";
import { returnParcel, squads, wornParcel } from "./squad";

export type Surprise = { squad: string; parcel: string; from: string; look: Look; /** The game has run with it on. */ ran: boolean } | null;
export const surprise = stored<Surprise>("kae.roulette", null, (v): v is Surprise => v === null || (typeof v === "object" && !!v && "parcel" in v && "look" in v));

/** Takes the surprise off and opens its parcel, so the player learns what it was. */
export async function endSurprise(t: TFunction): Promise<string | null> {
  const s = surprise.get();
  if (!s) return null;
  if (wornParcel.get()[s.look.hero] === s.parcel) await returnParcel(s.look);
  surprise.set(null);
  // the squad may be gone by now; the hero is already as before
  await squads.answer(s.squad, s.parcel, "opened").catch((e) => console.error("roulette", e));
  return t("squad.roulette.was", { name: s.from, look: s.look.name });
}

export function useRoulette(running: boolean, t: TFunction, onOver: (text: string) => void) {
  const now = surprise.use();
  useEffect(() => {
    if (!now) return;
    if (running && !now.ran) surprise.set({ ...now, ran: true });
    else if (!running && now.ran) void endSurprise(t).then((text) => text && onOver(text), (e) => console.error("roulette", e));
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the words do not decide when it ends
  }, [running, now]);
}
