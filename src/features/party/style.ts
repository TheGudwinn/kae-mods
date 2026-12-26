// One style for a whole team. Every texture has a colour of its own, so each gets its own shift towards the same one.
// No imports at run time, so `node --test` can load this file as it is.

export type StyleTint = { hue: number; saturation: number; brightness: number; only: number | null };
type Style = { id: string; /** For the button. */ swatch: string } & ({ to: number } | { saturation: number; brightness: number });

export const STYLES = [
  { id: "red", swatch: "hsl(0 70% 52%)", to: 0 },
  { id: "gold", swatch: "hsl(44 75% 52%)", to: 44 },
  { id: "green", swatch: "hsl(130 50% 45%)", to: 130 },
  { id: "blue", swatch: "hsl(210 70% 55%)", to: 210 },
  { id: "violet", swatch: "hsl(280 60% 58%)", to: 280 },
  { id: "noir", swatch: "linear-gradient(135deg, #f4f4f5 50%, #26272b 50%)", saturation: 0, brightness: 0.9 },
  { id: "bright", swatch: "conic-gradient(#ff5a5a, #ffd25a, #5aff8c, #5ab4ff, #c65aff, #ff5a5a)", saturation: 1.6, brightness: 1.05 },
] as const satisfies readonly Style[];
export type StyleId = (typeof STYLES)[number]["id"];
export const isStyle = (v: unknown): v is StyleId => STYLES.some((s) => s.id === v);

const BINS = 36;

/**
 * The colour a texture is mostly made of, in degrees, from its RGBA pixels. Null when it is nearly grey. Faces and
 * hands are left out: a team in blue clothes should not have blue faces.
 */
export function mainHue(pixels: ArrayLike<number>): number | null {
  const bins = new Float64Array(BINS);
  let all = 0;
  for (let i = 0; i + 3 < pixels.length; i += 4) {
    const [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
    const high = Math.max(r, g, b);
    const d = high - Math.min(r, g, b);
    all++;
    if (d === 0) continue;
    const h = ((high === r ? (g - b) / d : high === g ? (b - r) / d + 2 : (r - g) / d + 4) * 60 + 360) % 360;
    const s = d / high;
    const v = high / 255;
    if (h >= 8 && h <= 40 && s >= 0.2 && s <= 0.62 && v > 0.35) continue;
    bins[Math.floor(h / (360 / BINS)) % BINS] += s * v;
  }
  // a colour is rarely in one bin: its neighbours count as well
  const near = (i: number) => [-1, 0, 1].reduce((n, k) => n + bins[(i + k + BINS) % BINS], 0);
  let best = 0;
  for (let i = 1; i < BINS; i++) if (near(i) > near(best)) best = i;
  if (!all || near(best) / all < 0.03) return null;
  const off = (bins[(best + 1) % BINS] - bins[(best - 1 + BINS) % BINS]) / near(best);
  return ((best + 0.5 + off) * (360 / BINS) + 360) % 360;
}

/** What the style does to each texture. A texture without a colour to turn is not in the result. */
export function styleTints(hues: Record<string, number | null>, id: StyleId | null | undefined): Record<string, StyleTint> {
  const style: Style | undefined = STYLES.find((s) => s.id === id);
  if (!style) return {};
  const out: Record<string, StyleTint> = {};
  for (const [texture, main] of Object.entries(hues)) {
    if (!("to" in style)) out[texture] = { hue: 0, saturation: style.saturation, brightness: style.brightness, only: null };
    else if (main !== null) out[texture] = { hue: Math.round(((((style.to - main + 180) % 360) + 360) % 360) - 180), saturation: 1.15, brightness: 1, only: Math.round(main) };
  }
  return out;
}
