/** Puts colours on a trooper model the same way the package built for the game does. */
import * as THREE from "three";

export interface Look {
  /** The head colour of the side that is shown. */
  head: string;
  body: string | null;
  extra: string | null;
}

/** The same curve as `paint` in `game/creeps.rs`: the drawing stays as brightness. */
export const bodyShade = (luma: number) => 0.25 + 0.75 * Math.min(1, luma / 118);

type Kept = { map: THREE.Texture | null; vertexColors: boolean; color: THREE.Color };

function painted(map: THREE.Texture, hex: string): THREE.Texture {
  const image = map.image as ImageBitmap;
  const canvas = document.createElement("canvas");
  canvas.width = image.width;
  canvas.height = image.height;
  const ctx = canvas.getContext("2d", { willReadFrequently: true })!;
  ctx.drawImage(image, 0, 0);
  const data = ctx.getImageData(0, 0, canvas.width, canvas.height);
  const d = data.data;
  const color = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
  for (let i = 0; i < d.length; i += 4) {
    const k = bodyShade(0.2126 * d[i] + 0.7152 * d[i + 1] + 0.0722 * d[i + 2]);
    for (let c = 0; c < 3; c++) d[i + c] = color[c] * k;
  }
  ctx.putImageData(data, 0, 0);
  const next = map.clone();
  next.source = new THREE.Source(canvas);
  next.needsUpdate = true;
  return next;
}

export function dress(root: THREE.Object3D, look: Look) {
  // pieces share textures; each is painted once
  const done = new Map<string, THREE.Texture>();
  const paintedOnce = (map: THREE.Texture, hex: string) => {
    const key = `${map.uuid}${hex}`;
    const next = done.get(key) ?? painted(map, hex);
    done.set(key, next);
    return next;
  };
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh || mesh.userData.hat) return;
    const bits: number[] = Array.isArray(mesh.geometry.userData.meshGroups) ? mesh.geometry.userData.meshGroups : [];
    // the living body and the head of a healthy trooper; the other pieces are its wounds and its death
    mesh.visible = !bits.length || bits.includes(0) || bits.includes(2);
    // head and body share one material in places, so every piece gets its own
    if (!mesh.userData.kept) {
      mesh.material = (mesh.material as THREE.Material).clone();
      const m = mesh.material as THREE.MeshStandardMaterial;
      mesh.userData.kept = { map: m.map, vertexColors: m.vertexColors, color: m.color.clone() } satisfies Kept;
    }
    const m = mesh.material as THREE.MeshStandardMaterial;
    const kept = mesh.userData.kept as Kept;
    const name = m.name.split("/").pop() ?? "";
    const headOnly = bits.length > 0 && bits.every((b) => b >= 2);
    const meleeHead = name.includes("melee_head");
    const head = meleeHead || name.includes("_wax_color") || (name.includes("sapphire_trooper_01_color") && headOnly);
    const color = head ? null : /weapon_color|banner_color/.test(name) ? look.extra : /body_color|melee_color|sapphire_trooper_01_color/.test(name) ? look.body : null;

    if (m.map && m.map !== kept.map) m.map.dispose();
    m.map = color && kept.map ? paintedOnce(kept.map, color) : kept.map;
    m.color.copy(kept.color);
    if (head) {
      m.color.set(look.head);
      if (meleeHead) {
        // its own colours are baked into the mesh; the mod turns them off and dims the plain head a little
        m.vertexColors = false;
        m.color.multiplyScalar(0.7);
      }
    }
    m.needsUpdate = true;
  });
}
