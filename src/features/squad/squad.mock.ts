/** A made-up squad for the page in a browser. */
import type { Look } from "../../lib/looks";

const look = (hero: string, name: string): Look => ({ format: "kae-look", version: 1, name, hero, mods: [{ id: "600001", file: "1400001", name: "Demon Coat" }, { id: "s81950", file: "1400002", name: "Deep Voice" }], skin: 0, colors: [], hidden: [], abilities: [{ class: "ability_a", sound: { mod: 1 } }] });
const t0 = Math.floor(Date.now() / 1000);
const make = (name: string, owner: number) => ({
  id: "WWWDtMjy", name, rev: 3, owner, me: 1, max: 6, site: "https://kaemods.cc", invite: { code: "mHoDaz35PUjm", expires: t0 + 600_000 },
  members: [
    { id: 1, name: "Player", avatar: null, joined: t0, shown: "haze" as string | null, looks: [{ at: t0, look: look("haze", "Туман") }] },
    { id: 502, name: "Мира", avatar: null, joined: t0, shown: "ghost" as string | null, looks: [{ at: t0, look: look("ghost", "Полночь") }, { at: t0, look: look("haze", "Дым") }] },
    { id: 503, name: "Tom", avatar: null, joined: t0, shown: null, looks: [] },
  ],
});
let squad: ReturnType<typeof make> | null = null;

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
  if (p.endsWith("/kick/")) squad.members = squad.members.filter((m) => m.id !== body!.member);
  else if (p.endsWith("/leave/") || method === "DELETE") return void (squad = null);
  else if (method === "PUT") squad.name = String(body!.name);
  else if (method === "GET") return path.includes("rev=") ? { rev: squad.rev, same: true } : { ...squad };
  return say();
}
