/** Sample looks for the window outside the app (see `mock.ts`). Codes here are stand-ins, the real ones are made in Rust. */
import type { Look, Saved, Shelf } from "./looks";

const base: Look = {
  format: "kae-look",
  version: 1,
  name: "Ночная смена",
  author: "Гость",
  hero: "inferno",
  mods: [{ id: "600001", file: "1", name: "Demon Coat", version: "1.2" }],
  skin: 0,
  colors: [
    { texture: "a.vtex_c", hue: 140, saturation: 1.2, brightness: 1 },
    { texture: "b.vtex_c", hue: -60, saturation: 1, brightness: 0.9 },
  ],
  hidden: ["models/a/hat.vmat"],
  abilities: [{ class: "ability_1", tint: { hue: 200, saturation: 1, brightness: 1 }, sound: "game" }],
};

let saved: Saved[] | null = null;
let worn: Shelf["worn"] = null;
let next = 3;

const shelf = (hero: string) =>
  (saved ??= [
    { id: 1, look: { ...base, hero } },
    { id: 2, look: { ...base, hero, name: "Медный", based_on: { name: "Ночная смена", author: "Гость" }, colors: base.colors.slice(0, 1), hidden: [], abilities: [] } },
  ]);

export function looksMock(cmd: string, args?: Record<string, unknown>): unknown {
  const look = args?.look as Look | undefined;
  const hero = String(args?.hero ?? "inferno");
  switch (cmd) {
    case "looks_state":
      return { looks: shelf(hero).filter((s) => s.look.hero === hero), worn: worn?.look.hero === hero ? worn : null };
    case "look_now":
      return { ...base, hero, name: "", author: "" };
    case "look_put": {
      const old = shelf(hero).find((s) => s.id === args?.replace);
      if (old) return Object.assign(old, { look: look! });
      const s = { id: next++, look: look! };
      shelf(hero).push(s);
      return s;
    }
    case "look_rename": {
      const s = shelf(hero).find((x) => x.id === args?.id);
      if (s) s.look = { ...s.look, name: String(args?.name) };
      return undefined;
    }
    case "look_delete":
      saved = shelf(hero).filter((s) => s.id !== args?.id);
      return undefined;
    case "look_same":
      return true;
    case "look_code":
      return `kael1:sample-${args?.parcel ? "parcel" : "open"}-${look!.hero}`;
    case "look_read": {
      const code = String(args?.code ?? "").trim();
      const found = /^kael1:sample-(parcel|open)-(\w+)$/.exec(code);
      if (!found) throw new Error(code.startsWith("kael1:") ? "look_broken" : "not_a_look");
      return { parcel: found[1] === "parcel", look: { ...base, hero: found[2], name: "Подарок", mods: [...base.mods, { id: "s600002", file: "2", name: "Deep Voice" }], abilities: [{ class: "ability_1", sound: { mod: 1 } }] } };
    }
    case "look_party_code":
      return `kaep1:sample-${(args?.mates as unknown[]).length}`;
    case "look_party_read":
      if (!String(args?.code ?? "").trim().startsWith("kaep1:sample")) throw new Error("not_a_look");
      return ["ghost", "gigawatt", "haze"].map((h, i) => ({ player: ["Мира", "Tom", "Кай"][i], look: { ...base, hero: h, name: ["Полночь", "Искра", "Туман"][i] } }));
    case "look_inspect":
      return {
        skin_file: null,
        mods: look!.mods.map((m, i) => ({ role: i === look!.skin ? "skin" : "sounds", status: i === 0 ? "here" : "missing", id: m.id ?? null, name: m.name, version: m.version ?? null, have_version: m.version ?? null, file_id: m.file ?? null, size: i === 0 ? null : 18_400_000, nsfw: false, forbidden: false })),
      };
    case "look_wear":
      worn = { parcel: !!args?.parcel, look: look! };
      return { missed: 0, repair: false };
    case "look_keep":
    case "look_return":
      worn = null;
      return { repair: false };
    default:
      return undefined;
  }
}
