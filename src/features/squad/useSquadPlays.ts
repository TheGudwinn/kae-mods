import { useEffect, useRef } from "react";
import { call } from "../../lib/api";
import { chatSince, noticed, say, tellOnPlay, type SharedMod } from "./chat";
import { current, signedIn } from "./squad";

/** Notices squad mates starting the game, whatever page is open; and tells them when the player does. */
export function useSquadPlays(on: boolean, onPlay: (name: string) => void, onGift: (name: string, mod: SharedMod) => void) {
  const id = current.use();
  const heard = useRef(onPlay);
  heard.current = onPlay;
  const given = useRef(onGift);
  given.current = onGift;
  useEffect(() => {
    if (!on || !id) return;
    let stale = false;
    const look = async () => {
      if (!(await signedIn())) return;
      const seen = noticed.get()[id] ?? 0;
      const messages = await chatSince(id, seen);
      if (stale || messages.length === 0) return;
      noticed.set((v) => ({ ...v, [id]: messages[messages.length - 1]!.n }));
      const fresh = messages.filter((m) => m.kind === "play" && Date.now() / 1000 - m.at < 600);
      const gifts = messages.filter((m) => m.kind === "gift" && Date.now() / 1000 - m.at < 86400);
      if (fresh.length === 0 && gifts.length === 0) return;
      const squad = await call<{ me: number; members: { id: number; name: string }[] }>("squad_api", { method: "GET", path: `/api/squads/${id}/`, body: null });
      const other = fresh.reverse().find((m) => m.member !== squad.me);
      const name = squad.members.find((m) => m.id === other?.member)?.name;
      if (!stale && name) heard.current(name);
      const gift = gifts.reverse().find((m) => m.member !== squad.me && (!m.to || m.to === squad.me));
      const from = squad.members.find((m) => m.id === gift?.member)?.name;
      if (!stale && from && gift?.mods?.[0]) given.current(from, gift.mods[0]);
    };
    const quiet = () => void look().catch((e) => console.error("squad plays", e));
    quiet();
    const timer = setInterval(quiet, 30_000);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  }, [on, id]);
}

/** Called after the game was started from the launcher. Nothing is sent unless the player asked for it. */
export function tellSquad() {
  const id = current.get();
  if (id && tellOnPlay.get()) void say(id, { kind: "play" }, noticed.get()[id] ?? 0).catch((e) => console.error("squad play", e));
}
