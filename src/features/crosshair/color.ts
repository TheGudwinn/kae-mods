import type { Rgb } from "../../lib/crosshair";

export const rgbCss = (c: Rgb) => `rgb(${c.join(" ")})`;
export const toHex = (c: Rgb) => `#${c.map((x) => x.toString(16).padStart(2, "0")).join("")}`;
export const fromHex = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
