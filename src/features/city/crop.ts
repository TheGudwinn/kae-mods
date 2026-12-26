/** Cutting a picture to the shape of a poster. No imports, so `node --test` can load this file as it is. */
export type Spot = { id: string; group: string; width: number; height: number; original: string | null; mine: string | null };
/** `x`, `y`: which part is seen, 0 = the left or top end, 1 = the other; `zoom` 1 = as much of the picture as fits. */
export type Frame = { zoom: number; x: number; y: number };
export const MIDDLE: Frame = { zoom: 1, x: 0.5, y: 0.5 };
type Size = { width: number; height: number };

/** The part of the picture that covers the poster. */
export function part(spot: Size, picture: Size, f: Frame) {
  const scale = Math.max(spot.width / picture.width, spot.height / picture.height) * f.zoom;
  const [w, h] = [spot.width / scale, spot.height / scale];
  return { x: (picture.width - w) * f.x, y: (picture.height - h) * f.y, w, h };
}

export function draw(spot: Size, picture: ImageBitmap, f: Frame, on: HTMLCanvasElement = document.createElement("canvas")): HTMLCanvasElement {
  // long banners do not need all their pixels to be sent
  const small = Math.min(1, 2048 / Math.max(spot.width, spot.height));
  on.width = Math.round(spot.width * small);
  on.height = Math.round(spot.height * small);
  const g = on.getContext("2d")!;
  g.fillStyle = "#121316"; // under pictures with transparent places
  g.fillRect(0, 0, on.width, on.height);
  g.imageSmoothingQuality = "high";
  const p = part(spot, picture, f);
  g.drawImage(picture, p.x, p.y, p.w, p.h, 0, 0, on.width, on.height);
  return on;
}

/** Which picture goes where: all are used as evenly as can be, and each place takes the one whose shape fits it best. */
export function deal(spots: Size[], pictures: Size[]): number[] {
  const used = pictures.map(() => 0);
  return spots.map((s) => {
    const least = Math.min(...used);
    const off = (p: Size) => Math.abs(Math.log(s.width / s.height / (p.width / p.height)));
    let best = -1;
    pictures.forEach((p, i) => {
      if (used[i] === least && (best < 0 || off(p) < off(pictures[best]))) best = i;
    });
    used[best]++;
    return best;
  });
}
