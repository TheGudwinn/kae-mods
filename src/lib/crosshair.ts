import { stored } from "./stored";

export type Rgb = [number, number, number];
/** The crosshair as the game keeps it (see `game/crosshair.rs`). */
export type Crosshair = {
  gap: number;
  width: number;
  height: number;
  opacity: number;
  gap_static: boolean;
  gap_collapse: boolean;
  outline: number;
  outline_gap: number;
  outline_opacity: number;
  dot_size: number;
  dot_opacity: number;
  dot_outline: number;
  dot_outline_gap: number;
  dot_outline_opacity: number;
  color: Rgb;
  outline_color: Rgb;
};
export type SavedCrosshair = { id: string; name: string; c: Crosshair };

export const STANDARD: Crosshair = {
  gap: 4, width: 2, height: 16, opacity: 0.5, gap_static: false, gap_collapse: false,
  outline: 1, outline_gap: 0, outline_opacity: 0.7,
  dot_size: 4, dot_opacity: 0.7, dot_outline: 2, dot_outline_gap: 0, dot_outline_opacity: 0.7,
  color: [255, 255, 255], outline_color: [0, 0, 0],
};
const noDot = { dot_opacity: 0, dot_outline_opacity: 0 };
const lines0 = { opacity: 0, outline_opacity: 0 };
export const PRESETS: { id: string; c: Crosshair }[] = [
  { id: "standard", c: STANDARD },
  { id: "dot", c: { ...STANDARD, opacity: 0, outline_opacity: 0, dot_size: 5, dot_opacity: 1, dot_outline: 1, dot_outline_opacity: 1 } },
  { id: "small", c: { ...STANDARD, ...noDot, gap: 2, width: 2, height: 6, opacity: 1, gap_static: true, outline_opacity: 1, color: [0, 255, 120] } },
  { id: "plus", c: { ...STANDARD, ...noDot, gap: 0, width: 2, height: 8, opacity: 1, gap_static: true, outline: 0, outline_opacity: 0, color: [0, 255, 255] } },
  { id: "bold", c: { ...STANDARD, gap: 5, width: 4, height: 10, opacity: 1, gap_static: true, outline: 1, outline_opacity: 1, dot_opacity: 1, dot_outline: 1, color: [255, 80, 200] } },
  { id: "wide", c: { ...STANDARD, gap: 14, width: 2, height: 12, opacity: 0.9, gap_static: true, dot_size: 3, dot_opacity: 1, dot_outline: 1, color: [255, 230, 60] } },
  { id: "tiny", c: { ...STANDARD, ...lines0, dot_size: 2.5, dot_opacity: 1, dot_outline: 0.5, dot_outline_opacity: 1 } },
  { id: "bigdot", c: { ...STANDARD, ...lines0, dot_size: 9, dot_opacity: 0.85, dot_outline: 1, dot_outline_opacity: 1, color: [255, 70, 70] } },
  { id: "square", c: { ...STANDARD, ...noDot, gap: 0, width: 6, height: 3, opacity: 1, gap_static: true, outline: 1, outline_opacity: 1, color: [0, 255, 120] } },
  { id: "ring", c: { ...STANDARD, ...lines0, dot_size: 14, dot_opacity: 0, dot_outline: 2, dot_outline_opacity: 1, outline_color: [255, 255, 255] } },
  { id: "ringdot", c: { ...STANDARD, ...lines0, dot_size: 4, dot_opacity: 1, dot_outline: 1.5, dot_outline_gap: 6, dot_outline_opacity: 1, color: [0, 255, 255], outline_color: [0, 255, 255] } },
  { id: "classic", c: { ...STANDARD, ...noDot, gap: 3, width: 1, height: 7, opacity: 1, gap_static: true, outline: 0, outline_opacity: 0, color: [80, 255, 80] } },
  { id: "plusdot", c: { ...STANDARD, gap: 4, width: 2, height: 5, opacity: 1, gap_static: true, outline_opacity: 1, dot_size: 2.5, dot_opacity: 1, dot_outline: 1, dot_outline_opacity: 1 } },
  { id: "thin", c: { ...STANDARD, ...noDot, gap: 0, width: 1, height: 18, opacity: 0.9, gap_static: true, outline: 0, outline_opacity: 0 } },
  { id: "needles", c: { ...STANDARD, gap: 8, width: 1, height: 18, opacity: 1, gap_static: true, outline_opacity: 0, outline: 0, dot_size: 2, dot_opacity: 1, dot_outline: 0, color: [255, 150, 40] } },
  { id: "ticks", c: { ...STANDARD, gap: 10, width: 2, height: 4, opacity: 1, gap_static: true, outline_opacity: 1, dot_size: 3, dot_opacity: 1, dot_outline: 1, dot_outline_opacity: 1, color: [255, 80, 80] } },
  { id: "brackets", c: { ...STANDARD, gap: 13, width: 12, height: 2, opacity: 1, gap_static: true, outline_opacity: 1, dot_size: 3, dot_opacity: 1, dot_outline: 1, dot_outline_opacity: 1 } },
  { id: "blocks", c: { ...STANDARD, ...noDot, gap: 5, width: 5, height: 5, opacity: 1, gap_static: true, outline_opacity: 1, color: [190, 120, 255] } },
];

/** Limits of the numbers and the step of the sliders. The app checks them again before writing. */
export const RANGES = {
  gap: [-20, 50, 1], width: [0, 20, 0.5], height: [0, 60, 1], opacity: [0, 1, 0.05],
  outline: [0, 6, 0.5], outline_gap: [0, 6, 0.5], outline_opacity: [0, 1, 0.05],
  dot_size: [0, 30, 0.5], dot_opacity: [0, 1, 0.05],
  dot_outline: [0, 6, 0.5], dot_outline_gap: [0, 6, 0.5], dot_outline_opacity: [0, 1, 0.05],
} as const;
export type NumKey = keyof typeof RANGES;

const byte = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? Math.max(0, Math.min(255, Math.round(v))) : null);
const rgb = (v: unknown): Rgb | null => {
  if (!Array.isArray(v) || v.length !== 3) return null;
  const [r, g, b] = v.map(byte);
  return r === null || g === null || b === null ? null : [r, g, b];
};

/** A crosshair from someone else's text: every field checked, numbers put inside their limits. */
export function checked(v: unknown): Crosshair | null {
  if (!v || typeof v !== "object") return null;
  const o = v as Record<string, unknown>;
  const color = rgb(o.color);
  const outline_color = rgb(o.outline_color);
  if (!color || !outline_color) return null;
  const out = { ...STANDARD, color, outline_color, gap_static: o.gap_static === true, gap_collapse: o.gap_collapse === true };
  for (const k of Object.keys(RANGES) as NumKey[]) {
    const n = o[k];
    if (typeof n !== "number" || !Number.isFinite(n)) return null;
    out[k] = Math.max(RANGES[k][0], Math.min(RANGES[k][1], n));
  }
  return out;
}

const PREFIX = "kaex1:";
/** Order of the numbers inside a code; new ones may only be added at the end. */
const NUMS: NumKey[] = ["gap", "width", "height", "opacity", "outline", "outline_gap", "outline_opacity", "dot_size", "dot_opacity", "dot_outline", "dot_outline_gap", "dot_outline_opacity"];

export const toCode = (c: Crosshair) => PREFIX + [...NUMS.map((k) => +c[k].toFixed(3)), +c.gap_static, +c.gap_collapse, ...c.color, ...c.outline_color].join("_");

export function fromCode(text: string): Crosshair | null {
  const s = text.trim();
  if (!s.startsWith(PREFIX) || s.length > 300) return null;
  const n = s.slice(PREFIX.length).split("_").map((x) => (x === "" ? NaN : Number(x)));
  if (n.length !== NUMS.length + 8) return null;
  const at = NUMS.length;
  return checked({ ...Object.fromEntries(NUMS.map((k, i) => [k, n[i]])), gap_static: n[at] === 1, gap_collapse: n[at + 1] === 1, color: n.slice(at + 2, at + 5), outline_color: n.slice(at + 5, at + 8) });
}

export const same = (a: Crosshair, b: Crosshair) => toCode(a) === toCode(b);

export const savedCrosshairs = stored<SavedCrosshair[]>("kae.crosshairs", [], (v): v is SavedCrosshair[] => Array.isArray(v) && v.every((x) => typeof x?.id === "string" && typeof x?.name === "string" && !!checked(x?.c)));

/** Adds crosshairs that are not in the list yet; returns how many. */
export function saveCrosshairs(list: { name: string; c: Crosshair }[]): number {
  const fresh = list.filter((x, i) => !savedCrosshairs.get().some((s) => same(s.c, x.c)) && list.findIndex((y) => same(y.c, x.c)) === i);
  if (fresh.length) savedCrosshairs.set((cur) => [...cur, ...fresh.map((x) => ({ ...x, id: crypto.randomUUID() }))]);
  return fresh.length;
}
