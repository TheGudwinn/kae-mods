/** Draws the three layers of an entrance: the backdrop with its frame, the hero and the words. */

export const W = 1920;
export const H = 1080;
export const BACKS = ["band", "burst", "card", "none"] as const;
export const FRAMES = ["lines", "corners", "none"] as const;
export const MOTIONS = ["slam", "fly", "rise", "fade"] as const;
export const SIDES = ["left", "right"] as const;
export const ACCENTS = ["#e8b04b", "#e0533f", "#57c4a0", "#5b9cf2", "#b77ce8", "#f0ede6"] as const;

export type Design = {
  back: (typeof BACKS)[number];
  frame: (typeof FRAMES)[number];
  accent: string;
  /** Which side the hero stands on; the words take the other. */
  side: (typeof SIDES)[number];
  /** Height of the hero in parts of the screen. */
  size: number;
  title: string;
  subtitle: string;
};

/** How the hero was standing when the picture was taken, to take it again with another skin. */
export type Pose = { action: string | null; time: number; pos: [number, number, number]; target: [number, number, number] };

export type Layers = { back: HTMLCanvasElement; figure: HTMLCanvasElement; title: HTMLCanvasElement };

const sheet = () => {
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  return [c, c.getContext("2d")!] as const;
};

const rgba = (hex: string, a: number) => {
  const n = parseInt(hex.slice(1), 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${a})`;
};

/** The band the picture sits in, a little slanted. */
const TOP = 230;
const BOTTOM = 850;
const LEAN = 70;

function bandPath(g: CanvasRenderingContext2D, top: number, bottom: number) {
  g.beginPath();
  g.moveTo(0, top + LEAN);
  g.lineTo(W, top);
  g.lineTo(W, bottom - LEAN);
  g.lineTo(0, bottom);
  g.closePath();
}

function drawBack(d: Design) {
  const [canvas, g] = sheet();
  const heroX = d.side === "left" ? W * 0.3 : W * 0.7;
  if (d.back === "band") {
    const fill = g.createLinearGradient(0, TOP, 0, BOTTOM);
    fill.addColorStop(0, "rgba(14, 16, 22, 0.94)");
    fill.addColorStop(1, rgba(d.accent, 0.42));
    bandPath(g, TOP, BOTTOM);
    g.fillStyle = fill;
    g.fill();
  } else if (d.back === "burst") {
    const glow = g.createRadialGradient(heroX, H / 2, 40, heroX, H / 2, W * 0.55);
    glow.addColorStop(0, rgba(d.accent, 0.75));
    glow.addColorStop(0.35, "rgba(14, 16, 22, 0.82)");
    glow.addColorStop(1, "rgba(14, 16, 22, 0)");
    g.fillStyle = glow;
    g.fillRect(0, 0, W, H);
    // the rays melt away before their ends could be seen
    const rays = g.createRadialGradient(heroX, H / 2, 60, heroX, H / 2, W * 0.5);
    rays.addColorStop(0, rgba(d.accent, 0.28));
    rays.addColorStop(1, rgba(d.accent, 0));
    g.fillStyle = rays;
    for (let i = 0; i < 24; i += 2) {
      g.beginPath();
      g.moveTo(heroX, H / 2);
      g.arc(heroX, H / 2, W * 0.5, (i * Math.PI) / 12, ((i + 0.8) * Math.PI) / 12);
      g.closePath();
      g.fill();
    }
  } else if (d.back === "card") {
    const x = d.side === "left" ? 120 : W - 820;
    const fill = g.createLinearGradient(0, 90, 0, H - 90);
    fill.addColorStop(0, "rgba(14, 16, 22, 0.95)");
    fill.addColorStop(1, rgba(d.accent, 0.5));
    g.fillStyle = fill;
    g.fillRect(x, 90, 700, H - 180);
  }
  g.strokeStyle = d.accent;
  if (d.frame === "lines") {
    for (const [width, gap] of [
      [10, 0],
      [3, 22],
    ]) {
      g.lineWidth = width;
      g.beginPath();
      g.moveTo(0, TOP + LEAN - gap);
      g.lineTo(W, TOP - gap);
      g.moveTo(0, BOTTOM + gap);
      g.lineTo(W, BOTTOM - LEAN + gap);
      g.stroke();
    }
  } else if (d.frame === "corners") {
    g.lineWidth = 12;
    const m = 70;
    const arm = 170;
    for (const [x, y, sx, sy] of [
      [m, m, 1, 1],
      [W - m, m, -1, 1],
      [m, H - m, 1, -1],
      [W - m, H - m, -1, -1],
    ]) {
      g.beginPath();
      g.moveTo(x, y + sy * arm);
      g.lineTo(x, y);
      g.lineTo(x + sx * arm, y);
      g.stroke();
    }
  }
  return canvas;
}

function drawFigure(d: Design, cutout: HTMLCanvasElement | null) {
  const [canvas, g] = sheet();
  if (!cutout) return canvas;
  let h = H * d.size;
  let w = (cutout.width / cutout.height) * h;
  // a wide pose is kept inside its half of the screen and a bit more
  if (w > W * 0.62) {
    h *= (W * 0.62) / w;
    w = W * 0.62;
  }
  const cx = d.side === "left" ? W * 0.3 : W * 0.7;
  g.shadowColor = rgba(d.accent, 0.9);
  g.shadowBlur = 36;
  g.imageSmoothingQuality = "high";
  g.drawImage(cutout, cx - w / 2, H / 2 - h / 2 + 20, w, h);
  return canvas;
}

/** The biggest size at which the line is not wider than the room for it. */
function fit(g: CanvasRenderingContext2D, text: string, font: (px: number) => string, px: number, room: number) {
  g.font = font(px);
  const wide = g.measureText(text).width;
  if (wide > room) g.font = font(Math.floor((px * room) / wide));
}

function drawTitle(d: Design, family: string) {
  const [canvas, g] = sheet();
  const x = d.side === "left" ? W * 0.72 : W * 0.28;
  const room = W * 0.46;
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.lineJoin = "round";
  const line = (text: string, y: number, px: number, color: string) => {
    if (!text.trim()) return;
    fit(g, text, (size) => `800 ${size}px ${family}`, px, room);
    g.lineWidth = px / 10;
    g.strokeStyle = "rgba(10, 11, 15, 0.9)";
    g.strokeText(text, x, y);
    g.fillStyle = color;
    g.fillText(text, x, y);
  };
  line(d.title.toLocaleUpperCase(), H / 2 - 30, 150, "#f7f4ec");
  line(d.subtitle, H / 2 + 100, 60, d.accent);
  return canvas;
}

export function draw(d: Design, cutout: HTMLCanvasElement | null, family: string): Layers {
  return { back: drawBack(d), figure: drawFigure(d, cutout), title: drawTitle(d, family) };
}

export const base64 = (c: HTMLCanvasElement) => c.toDataURL("image/png").split(",")[1] ?? "";

/** The part of the picture that is not empty. */
export function trim(source: HTMLCanvasElement): HTMLCanvasElement | null {
  const g = source.getContext("2d");
  if (!g) return null;
  const { width, height } = source;
  const data = g.getImageData(0, 0, width, height).data;
  let [left, top, right, bottom] = [width, height, -1, -1];
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (data[(y * width + x) * 4 + 3] < 12) continue;
      if (x < left) left = x;
      if (x > right) right = x;
      if (y < top) top = y;
      if (y > bottom) bottom = y;
    }
  }
  if (right < left) return null;
  const out = document.createElement("canvas");
  out.width = right - left + 1;
  out.height = bottom - top + 1;
  out.getContext("2d")!.drawImage(source, -left, -top);
  return out;
}

/** The font of titles of the app, for text drawn on a canvas. */
export const titleFont = () => getComputedStyle(document.documentElement).getPropertyValue("--font-title").trim() || "system-ui, sans-serif";
