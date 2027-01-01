// The squad's chat: messages, «starting the game» and the mods a member shares so the others can put on the same.
import { call } from "../../lib/api";
import { stored } from "../../lib/stored";

export type SharedMod = { id: string; fileId: string | null; name: string; version: string | null };
export type Message = { n: number; member: number; at: number; kind: "text" | "play" | "mods" | "kit" | "gift"; text: string; mods?: SharedMod[]; /** A kit. */ crosshair?: string; cfg?: string; /** A gift: for whom, 0 is everybody. */ to?: number };

const ask = (method: string, path: string, body?: unknown) => call<{ messages: Message[] }>("squad_api", { method, path: `/api/squads/${path}`, body: body ?? null }).then((r) => r.messages);
export const chatSince = (id: string, after: number) => ask("GET", `${id}/chat/?after=${after}`);
export const say = (id: string, message: { kind: Message["kind"]; text?: string; mods?: SharedMod[]; crosshair?: string; cfg?: string; to?: number }, after: number) => ask("POST", `${id}/chat/?after=${after}`, message);

/** Tell the squad when the game is started from here. Off until the player asks for it. */
export const tellOnPlay = stored<boolean>("kae.squadPlay", false, (v): v is boolean => typeof v === "boolean");
/** The last message already noticed, for every squad. */
export const noticed = stored<Record<string, number>>("kae.squadNoticed", {}, (v): v is Record<string, number> => !!v && typeof v === "object" && !Array.isArray(v));
