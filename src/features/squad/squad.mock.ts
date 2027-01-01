/** A made-up squad for the page in a browser. */
import type { Look } from "../../lib/looks";
import type { Parcel, ParcelState, TeamAlbum, Week } from "./model";

const look = (hero: string, name: string): Look => ({ format: "kae-look", version: 1, name, hero, mods: [{ id: "600001", file: "1400001", name: "Demon Coat" }, { id: "s81950", file: "1400002", name: "Deep Voice" }], skin: 0, colors: [], abilities: [{ class: "ability_a", sound: { mod: 1 } }] });
const t0 = Math.floor(Date.now() / 1000);
const skin = (hero: string, id: string, name: string): Look => ({ format: "kae-look", version: 1, name, hero, mods: [{ id, name }], skin: 0, colors: [], abilities: [] });
const day = 86400;
// `?vote`: the day when the week's looks are open
const voting = typeof location !== "undefined" && new URLSearchParams(location.search).has("vote");
const extras = () => ({
  parcels: [
    { id: "p1", from: 502, to: 1, at: t0 - 60, state: "sealed", text: "Угадай, кто это", look: skin("haze", "698883", "Heavy") },
    { id: "p2", from: 1, to: 503, at: t0 - 3600, state: "kept", text: "", look: skin("ghost", "652007", "Medic") },
    { id: "p3", from: 503, to: 1, at: t0 - 30, state: "sealed", secret: true, text: "", look: skin("haze", "698883", "Heavy") },
  ] as Parcel[],
  week: {
    theme: "winter", opens: voting ? t0 - 3600 : t0 + 2 * day, ends: voting ? t0 + day : t0 + 3 * day, open: voting, sent: [502, 503], mine: null, vote: null,
    entries: voting ? [{ id: "e1", mine: false, look: skin("haze", "698883", "Heavy") }, { id: "e2", mine: false, look: skin("ghost", "652007", "Medic") }] : [],
    past: [{ ends: t0 - 5 * day, theme: "villains", winners: [{ name: "Мира", look: skin("ghost", "652007", "Medic") }] }],
  } as Week,
  album: { world: null, taken: [] } as TeamAlbum,
});
const make = (name: string, owner: number) => ({
  ...extras(),
  id: "WWWDtMjy", name, rev: 3, owner, me: 1, max: 6, site: "https://kaemods.cc", invite: { code: "mHoDaz35PUjm", expires: t0 + 600_000 },
  members: [
    { id: 1, name: "Player", avatar: null, joined: t0, shown: "haze" as string | null, looks: [{ at: t0, look: look("haze", "Туман") }] },
    { id: 502, name: "Мира", avatar: null, joined: t0, shown: "ghost" as string | null, looks: [{ at: t0, look: look("ghost", "Полночь") }, { at: t0, look: look("haze", "Дым") }] },
    { id: 503, name: "Tom", avatar: null, joined: t0, shown: null, looks: [] },
  ],
});
let squad: ReturnType<typeof make> | null = null;

const sounds: { member: number; slot: string; at: number }[] = [{ member: 502, slot: "death", at: 0 }];
const chat: { n: number; member: number; at: number; kind: string; text: string; mods?: unknown; crosshair?: string; cfg?: string; to?: number }[] = [
  { n: 1, member: 502, at: Math.floor(Date.now() / 1000) - 400, kind: "text", text: "вечером играем?" },
  { n: 2, member: 502, at: Math.floor(Date.now() / 1000) - 300, kind: "mods", text: "", mods: [{ id: "600001", fileId: null, name: "Demon Coat", version: "1.2" }, { id: "600002", fileId: null, name: "Deep Voice", version: null }] },
  { n: 3, member: 502, at: Math.floor(Date.now() / 1000) - 200, kind: "kit", text: "", crosshair: "", cfg: "fps_max 240", mods: [{ id: "600001", fileId: null, name: "Demon Coat", version: null }] },
  { n: 4, member: 503, at: Math.floor(Date.now() / 1000) - 100, kind: "gift", text: "", to: 1, mods: [{ id: "600009", fileId: null, name: "Funny Horn", version: null }] },
];

export function squadMock(method: string, path: string, body: Record<string, unknown> | null): unknown {
  const p = path.replace("/api/squads/", "").replace(/\?.*/, "");
  const say = () => ({ ...squad!, rev: ++squad!.rev });
  if (!p) return method === "POST" ? (squad = make(String(body?.name), 1)) : { squads: squad ? [{ id: squad.id, name: squad.name, count: 3, rev: squad.rev }] : [] };
  if (p.startsWith("invite/")) return method === "POST" ? (squad = make("Ночная смена", 502)) : { name: "Ночная смена", owner: { name: "Мира", avatar: null }, count: 2, full: false, member: false, id: null };
  if (!squad) throw new Error("site:not_found");
  if (p.endsWith("/looks/")) {
    Object.assign(squad.members[0], { looks: (body!.looks as Look[]).map((l) => ({ at: t0, look: l })), shown: body!.shown });
    return say();
  }
  const [, part, which] = p.split("/");
  if (part === "sounds") {
    if (which) return { data: "SUQz" };
    if (method === "PUT") {
      const slot = String(body!.slot);
      for (let i = sounds.length - 1; i >= 0; i--) if (sounds[i]!.member === 1 && sounds[i]!.slot === slot) sounds.splice(i, 1);
      if (body!.data) sounds.push({ member: 1, slot, at: 0 });
    }
    return { sounds };
  }
  if (part === "chat") {
    if (body) chat.push({ n: chat.length + 1, member: 1, at: Math.floor(Date.now() / 1000), kind: String(body.kind), text: String(body.text ?? ""), mods: body.mods as unknown, crosshair: body.crosshair as string, cfg: body.cfg as string, to: body.to as number });
    const after = Number(/after=(\d+)/.exec(path)?.[1] ?? 0);
    return { messages: chat.filter((m) => m.n > after) };
  }
  if (part === "parcels") {
    if (method === "POST") squad.parcels.push({ id: `p${squad.rev}`, from: 1, to: Number(body!.to), at: Math.floor(Date.now() / 1000), state: "sealed", text: String(body!.text), look: body!.look as Look });
    else squad.parcels = squad.parcels.map((x) => (x.id === which ? { ...x, state: body!.state as ParcelState } : x));
    return say();
  }
  if (part === "week") {
    const mine = body!.look as Look | null;
    squad.week = { ...squad.week, mine, sent: mine ? [1, 502, 503] : [502, 503] };
    return say();
  }
  if (part === "vote") {
    squad.week = { ...squad.week, vote: String(body!.entry) };
    return say();
  }
  if (part === "album") {
    if (!which) squad.album = { world: body!.world as string | null, taken: [] };
    else squad.album = { ...squad.album, taken: [...squad.album.taken.filter((x) => x.hero !== which), ...(body!.mod ? [{ hero: which, member: 1, mod: String(body!.mod) }] : [])] };
    return say();
  }
  if (p.endsWith("/kick/")) squad.members = squad.members.filter((m) => m.id !== body!.member);
  else if (p.endsWith("/leave/") || method === "DELETE") return void (squad = null);
  else if (method === "PUT") squad.name = String(body!.name);
  else if (method === "GET") return path.includes("rev=") ? { rev: squad.rev, same: true } : { ...squad };
  return say();
}
