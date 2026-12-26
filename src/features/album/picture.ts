// The picture of a finished album: the skins of one world, drawn from the catalog's own screenshots.
export type Cell = { image: string | null; who: string; hero: string };

const load = (url: string) =>
  new Promise<HTMLImageElement | null>((done) => {
    const img = new Image();
    // the catalog's image server allows this; without it the canvas could not be saved
    img.crossOrigin = "anonymous";
    img.onload = () => done(img);
    img.onerror = () => done(null);
    img.src = url;
  });

function cut(g: CanvasRenderingContext2D, text: string, max: number) {
  if (g.measureText(text).width <= max) return text;
  let s = text;
  while (s && g.measureText(`${s}…`).width > max) s = s.slice(0, -1);
  return `${s}…`;
}

export async function drawLineup(title: string, sub: string, cells: Cell[]): Promise<Blob> {
  const W = 1600;
  const pad = 48;
  const gap = 16;
  const cols = cells.length > 8 ? 6 : 4;
  const w = (W - pad * 2 - gap * (cols - 1)) / cols;
  const h = Math.round((w * 9) / 16);
  const row = h + 70;
  const top = 160;
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = top + Math.ceil(cells.length / cols) * (row + gap) - gap + pad;
  const g = canvas.getContext("2d");
  if (!g) throw new Error("no_canvas");
  const [images] = await Promise.all([Promise.all(cells.map((c) => (c.image ? load(c.image) : null))), document.fonts.ready]);
  const font = (size: number, weight = 400) => `${weight} ${size}px Onest, system-ui, sans-serif`;

  g.fillStyle = "#121315";
  g.fillRect(0, 0, W, canvas.height);
  g.textBaseline = "alphabetic";
  g.fillStyle = "#f4f4f5";
  g.font = font(52, 600);
  g.fillText(cut(g, title, W - pad * 2), pad, 90);
  g.fillStyle = "#8f9197";
  g.font = font(22);
  g.fillText(sub, pad, 126);
  g.textAlign = "right";
  g.fillText("Kae Mods", W - pad, 126);
  g.textAlign = "left";

  cells.forEach((cell, i) => {
    const x = pad + (i % cols) * (w + gap);
    const y = top + Math.floor(i / cols) * (row + gap);
    g.save();
    g.beginPath();
    g.roundRect(x, y, w, row, 20);
    g.clip();
    g.fillStyle = "#1b1c1f";
    g.fillRect(x, y, w, row);
    const img = images[i];
    if (img) {
      const scale = Math.max(w / img.width, h / img.height);
      const sw = w / scale;
      const sh = h / scale;
      g.drawImage(img, (img.width - sw) / 2, (img.height - sh) / 2, sw, sh, x, y, w, h);
    }
    g.fillStyle = "#f4f4f5";
    g.font = font(19, 600);
    g.fillText(cut(g, cell.who, w - 28), x + 14, y + h + 30);
    g.fillStyle = "#8f9197";
    g.font = font(15);
    g.fillText(cut(g, cell.hero, w - 28), x + 14, y + h + 54);
    g.restore();
  });

  return new Promise((done, fail) => canvas.toBlob((b) => (b ? done(b) : fail(new Error("no_picture"))), "image/png"));
}
