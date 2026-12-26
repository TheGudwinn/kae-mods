import * as THREE from "three";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { mainHue } from "../../party/style";
import { installRecolor, textureOf, type Tint } from "../render/recolor";
import { applyGroups, readGroups } from "./bodyGroups";
import { createPreviewClip, type PreviewAnimation } from "./clip";
import { installLiveMaterials } from "./liveMaterials";
import { disposeTree } from "./modelSource";
import { attachOutlines } from "./outline";

/** Room a hero takes, in the units of the game (a hero is about 80 tall). */
export type Size = { width: number; height: number; depth: number };

/** One hero of a scene with several of them. Stands on the ground at the middle of `root` and looks along +Z. */
export type Actor = {
  root: THREE.Group;
  /** Colour textures of the model, as the recolouring names them. */
  textures: string[];
  /** The colour each of them is mostly made of, in degrees; null for grey ones. */
  hues: Record<string, number | null>;
  size(): Size;
  /** Whether the hero changes from frame to frame. */
  moves(): boolean;
  /** Plays the tracks over and over, or holds the moment `at` (0 to 1). Null: the still pose of the model. */
  pose(animation: PreviewAnimation | null, at?: number): void;
  update(dt: number): void;
  tint(tints: Record<string, Tint>): void;
  hide(materials: ReadonlySet<string>): void;
  setViewportHeight(cssPx: number): void;
  dispose(): void;
};

type Maps = Pick<THREE.MeshStandardMaterial, "map" | "emissiveMap" | "normalMap" | "roughnessMap" | "metalnessMap" | "aoMap">;
const COLOR: (keyof Maps)[] = ["map", "emissiveMap"];
const DETAIL: (keyof Maps)[] = ["normalMap", "roughnessMap", "metalnessMap", "aoMap"];

/** The largest side of a texture in a scene of `heroes` heroes: colours and the finer maps. */
export const textureLimit = (heroes: number) => (heroes <= 2 ? { color: 1024, detail: 1024 } : { color: 1024, detail: 512 });
export type TextureLimit = ReturnType<typeof textureLimit>;

function eachMaterial(root: THREE.Object3D, visit: (m: THREE.MeshStandardMaterial) => void) {
  const seen = new Set<THREE.Material>();
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
      if (seen.has(m)) continue;
      seen.add(m);
      visit(m as THREE.MeshStandardMaterial);
    }
  });
}

/** Makes the pictures of a model smaller where they are larger than the scene needs. A picture used twice keeps the larger limit. */
async function shrinkTextures(root: THREE.Object3D, limit: TextureLimit) {
  const pictures = new Map<THREE.Source, { side: number; textures: THREE.Texture[] }>();
  eachMaterial(root, (m) => {
    for (const [names, side] of [[COLOR, limit.color], [DETAIL, limit.detail]] as const) {
      for (const name of names) {
        const t = m[name];
        if (!t) continue;
        const known = pictures.get(t.source) ?? { side: 0, textures: [] };
        known.side = Math.max(known.side, side);
        known.textures.push(t);
        pictures.set(t.source, known);
      }
    }
  });
  for (const [source, { side, textures }] of pictures) {
    const full = source.data as ImageBitmap | undefined;
    if (!(full instanceof ImageBitmap) || Math.max(full.width, full.height) <= side) continue;
    const part = side / Math.max(full.width, full.height);
    source.data = await createImageBitmap(full, {
      resizeWidth: Math.max(1, Math.round(full.width * part)),
      resizeHeight: Math.max(1, Math.round(full.height * part)),
      resizeQuality: "medium",
      premultiplyAlpha: "none",
      colorSpaceConversion: "none",
    });
    full.close();
    for (const t of textures) t.needsUpdate = true;
  }
}

/** Looked at on a small copy, before the pictures leave the memory of the page. */
function readHues(root: THREE.Object3D): Record<string, number | null> {
  const out: Record<string, number | null> = {};
  const side = 48;
  const g = new OffscreenCanvas(side, side).getContext("2d", { willReadFrequently: true });
  eachMaterial(root, (m) => {
    const texture = textureOf(m);
    const picture = m.map?.source.data as unknown;
    if (!g || !texture || texture in out || !(picture instanceof ImageBitmap)) return;
    g.clearRect(0, 0, side, side);
    g.drawImage(picture, 0, 0, side, side);
    out[texture] = mainHue(g.getImageData(0, 0, side, side).data);
  });
  return out;
}

const percentile = (sorted: number[], p: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * p))] ?? 0;
/** Points looked at when a hero is measured: all of them would take a moment for every hero. */
const POINTS = 4000;

/** The space the visible pieces take in the pose they are in now, seen from `space`. Single points that stick out (a cape, a barrel) do not count. */
function measure(model: THREE.Object3D, space: THREE.Object3D) {
  space.updateWorldMatrix(true, false);
  // not updateWorldMatrix for the children: skinned pieces only take their own new place in updateMatrixWorld
  space.updateMatrixWorld(true);
  const into = space.matrixWorld.clone().invert();
  const pieces: THREE.Mesh[] = [];
  model.traverse((o) => {
    const m = o as THREE.Mesh;
    if (m.isMesh && m.visible && !m.userData.previewOutline && !Array.isArray(m.material) && !m.material.transparent) pieces.push(m);
  });
  const total = pieces.reduce((n, m) => n + m.geometry.attributes.position.count, 0);
  const step = Math.max(1, Math.floor(total / POINTS));
  const [xs, ys, zs]: number[][] = [[], [], []];
  const v = new THREE.Vector3();
  for (const m of pieces) {
    for (let i = 0; i < m.geometry.attributes.position.count; i += step) {
      m.getVertexPosition(i, v).applyMatrix4(m.matrixWorld).applyMatrix4(into);
      xs.push(v.x);
      ys.push(v.y);
      zs.push(v.z);
    }
  }
  const span = (list: number[]) => {
    list.sort((a, b) => a - b);
    return { low: percentile(list, 0.02), high: percentile(list, 0.98) };
  };
  const [x, z] = [span(xs), span(zs)];
  ys.sort((a, b) => a - b);
  return { x: (x.low + x.high) / 2, z: (z.low + z.high) / 2, size: { width: x.high - x.low, height: percentile(ys, 0.999), depth: z.high - z.low } };
}

/** Prepares a hero for a scene. The pictures leave the memory of the page once the graphics card has them, so a lost context needs new actors. */
export async function createActor(buf: ArrayBuffer, renderer: THREE.WebGLRenderer, limit: TextureLimit): Promise<Actor> {
  const gltf = await new GLTFLoader().parseAsync(buf, "");
  const model = gltf.scene;
  await shrinkTextures(model, limit);
  const hues = readHues(model);
  // masks are uploaded a second time by the live materials, at their first frame
  const masks = new Set<THREE.Source>();
  const live = await installLiveMaterials(model, async (index) => {
    const t = (await gltf.parser.getDependency("texture", index)) as THREE.Texture;
    masks.add(t.source);
    return t;
  });
  const recolor = installRecolor(model);
  const outlines = attachOutlines(model);
  const { groups, chosen } = readGroups(model);
  applyGroups(model, groups, chosen, new Set());

  const pictures = new Set<THREE.Source>();
  eachMaterial(model, (m) => {
    for (const name of [...COLOR, ...DETAIL]) {
      const t = m[name];
      if (!t) continue;
      renderer.initTexture(t);
      if (!masks.has(t.source)) pictures.add(t.source);
    }
  });
  for (const s of pictures) if (s.data instanceof ImageBitmap) s.data.close();

  const bones: { bone: THREE.Object3D; position: THREE.Vector3; quaternion: THREE.Quaternion; scale: THREE.Vector3 }[] = [];
  model.traverse((o) => {
    const m = o as THREE.Mesh;
    if (m.isMesh && !m.userData.previewOutline) {
      const see = Array.isArray(m.material) ? m.material.some((x) => x.transparent) : m.material.transparent;
      m.castShadow = !see;
      m.receiveShadow = !see;
      // the pose moves the pieces away from where the file has them
      m.frustumCulled = false;
    }
    if ((o as THREE.Bone).isBone) bones.push({ bone: o, position: o.position.clone(), quaternion: o.quaternion.clone(), scale: o.scale.clone() });
  });

  // the models of the game look along +X
  const turned = new THREE.Group();
  turned.rotation.y = -Math.PI / 2;
  turned.add(model);
  const root = new THREE.Group();
  root.add(turned);

  const mixer = new THREE.AnimationMixer(model);
  let action: THREE.AnimationAction | null = null;
  let plays = false;
  let seconds = 0;
  let size: Size = { width: 45, height: 80, depth: 45 };

  const settle = () => {
    turned.position.set(0, 0, 0);
    const now = measure(model, root);
    size = now.size;
    turned.position.set(-now.x, 0, -now.z);
  };
  const pose: Actor["pose"] = (animation, at) => {
    if (action) {
      action.stop();
      const old = action.getClip();
      mixer.uncacheClip(old);
      action = null;
    }
    plays = false;
    for (const b of bones) {
      b.bone.position.copy(b.position);
      b.bone.quaternion.copy(b.quaternion);
      b.bone.scale.copy(b.scale);
    }
    if (animation) {
      action = mixer.clipAction(createPreviewClip(model, animation));
      action.reset().play();
      action.time = animation.duration * Math.min(0.999, Math.max(0, at ?? 0));
      mixer.update(0);
      // the game keeps still poses as clips of a few equal frames
      plays = at === undefined && animation.duration > 0.4;
    }
    settle();
  };
  settle();

  return {
    root,
    textures: recolor.textures,
    hues,
    size: () => size,
    moves: () => plays || live.alive,
    pose,
    update: (dt) => {
      seconds += dt;
      if (plays) mixer.update(dt);
      live.update(seconds);
    },
    tint: (tints) => recolor.set(tints),
    hide: (materials) => applyGroups(model, groups, chosen, materials),
    setViewportHeight: (px) => outlines.setViewportHeight(px),
    dispose: () => {
      mixer.stopAllAction();
      mixer.uncacheRoot(model);
      live.dispose();
      recolor.dispose();
      outlines.dispose();
      root.removeFromParent();
      model.traverse((o) => (o as THREE.SkinnedMesh).isSkinnedMesh && (o as THREE.SkinnedMesh).skeleton.dispose());
      disposeTree(model);
    },
  };
}
