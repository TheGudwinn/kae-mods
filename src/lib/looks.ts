/** Looks of heroes: a look is a recipe (mod, colours, hidden parts, sounds), never files. See `game/looks.rs`. */
import type { TFunction } from "i18next";
import { call } from "./api";
import { humanizeError } from "./format";

export type Tint = { hue: number; saturation: number; brightness: number; only?: number };
export type ModRef = { id?: string; file?: string; name: string; version?: string; print?: string };
export type Sound = "silence" | "game" | { mod: number };
export type AbilityLook = { class: string; tint?: Tint; over?: number; sound?: Sound };
export type Origin = { name: string; author?: string; id?: string };
export type Look = {
  format: "kae-look";
  version: number;
  name: string;
  author?: string;
  hero: string;
  based_on?: Origin;
  mods: ModRef[];
  skin?: number;
  colors: (Tint & { texture: string })[];
  hidden: string[];
  abilities: AbilityLook[];
};
export type Saved = { id: number; look: Look };
export type Shelf = { looks: Saved[]; worn: { parcel: boolean; look: Look } | null };
export type ModState = {
  role: "skin" | "sounds" | "effects";
  status: "here" | "other" | "useless" | "missing";
  id: string | null;
  name: string;
  version: string | null;
  have_version: string | null;
  file_id: string | null;
  size: number | null;
  nsfw: boolean;
  /** Not cleared by the virus check of the catalog. */
  flagged?: boolean;
  forbidden: boolean;
};
export type Inspect = { mods: ModState[]; skin_file: string | null };
/** How the viewer draws a look without changing anything in the game. */
export type LookPreview = { addon: string | null; tints: Record<string, Tint>; hidden: string[]; title: string };

/** One player of a team and what their hero wears. */
export type Mate = { player: string; look: Look };

export const looksApi = {
  partyCode: (mates: Mate[]) => call<string>("look_party_code", { mates }),
  partyRead: (code: string) => call<Mate[]>("look_party_read", { code }),
  state: (hero: string) => call<Shelf>("looks_state", { hero }),
  now: (hero: string, codes: string[]) => call<Look>("look_now", { hero, codes }),
  put: (look: Look, replace: number | null) => call<Saved>("look_put", { look, replace }),
  rename: (id: number, name: string) => call<void>("look_rename", { id, name }),
  remove: (id: number) => call<void>("look_delete", { id }),
  code: (look: Look, parcel: boolean) => call<string>("look_code", { look, parcel }),
  read: (code: string) => call<{ parcel: boolean; look: Look }>("look_read", { code }),
  same: (a: Look, b: Look) => call<boolean>("look_same", { a, b }),
  inspect: (look: Look, codes: string[]) => call<Inspect>("look_inspect", { look, codes }),
  wear: (look: Look, codes: string[], parcel: boolean) => call<{ missed: number; repair: boolean }>("look_wear", { look, codes, parcel }),
  keep: (hero: string) => call<void>("look_keep", { hero }),
  back: (hero: string) => call<{ repair: boolean }>("look_return", { hero }),
};

export const tintsOf = (look: Look): Record<string, Tint> => Object.fromEntries(look.colors.map(({ texture, ...tint }) => [texture, tint]));

export const modPage = (id: string) => (id.startsWith("s") ? `https://gamebanana.com/sounds/${id.slice(1)}` : `https://gamebanana.com/mods/${id}`);

/** What went wrong, in words; the codes come from `game/looks.rs`. */
export function lookError(t: TFunction, e: unknown): string {
  const raw = e instanceof Error ? e.message : String(e);
  const [first, ...rest] = raw.split(":");
  return first.startsWith("look_") || first === "not_a_look" || first === "addon_missing"
    ? t(`looks.err.${first}`, { name: rest.join(":"), defaultValue: t("looks.err.generic") })
    : humanizeError(t, e);
}
