import * as THREE from "three";
import { call } from "../../../lib/api";

// decoded models are heavy: only the last few are kept so switching back and forth is quick
const cache = new Map<string, ArrayBuffer>();
const KEEP = 4;

export async function fetchModel(hero: string, codes: string[], addon: string | null): Promise<ArrayBuffer> {
  const key = `${hero}|${codes[0]}|${addon ?? ""}`;
  const hit = cache.get(key);
  if (hit) return hit;
  const raw = await call<ArrayBuffer | number[]>("hero_model", { hero, codes, addon });
  const buf = raw instanceof ArrayBuffer ? raw : new Uint8Array(raw).buffer;
  cache.set(key, buf);
  while (cache.size > KEEP) cache.delete(cache.keys().next().value as string);
  return buf;
}

export function disposeTree(root: THREE.Object3D) {
  root.traverse((o) => {
    const m = o as THREE.Mesh;
    if (!m.isMesh) return;
    m.geometry.dispose();
    for (const mat of Array.isArray(m.material) ? m.material : [m.material]) {
      for (const v of Object.values(mat)) if (v instanceof THREE.Texture) v.dispose();
      mat.dispose();
    }
  });
}
