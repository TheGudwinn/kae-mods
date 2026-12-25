import * as THREE from "three";
import { addMaterialShaderHook, type Shader } from "./shaderHooks";

/** Parameters of the game's material as the model file carries them, with the game's own names. */
type SourceEffect = {
  shader?: unknown;
  material?: unknown;
  floats?: unknown;
  vectors?: unknown;
  flags?: unknown;
  textures?: unknown;
  maskTexture?: unknown;
};

export type Family = "flame" | "sparkle" | "slime" | "spectral" | "smoke" | "surface";
type Pair = [number, number];
type Triple = [number, number, number];
type UvMotion = { scroll: Pair; scale: Pair; offset: Pair; /** Radians. */ turn: number };
type Wave = { /** Strength along X, Y and Z, each for the waves running along x, y and z. */ amplitudes: [Triple, Triple, Triple]; frequencies: Triple; speed: number };

export type LiveParams = {
  family: Family;
  color: UvMotion;
  emissive: UvMotion;
  jitter: { a: Wave; b: Wave; timeStep: number; step: number } | null;
  opacity: number;
  additive: boolean;
  selfIllum: boolean;
  tint: Triple;
  glow: number;
  glowAlbedo: number;
  rim: number;
  sparkleSpeed: number;
  mask: { texture: number; use: "jitter" | "opacity" } | null;
};

export type LiveMaterials = { update(seconds: number): void; dispose(): void; diagnostics: string[] };

/** Looks parameters up whatever the case; the name with "1" at the end wins. */
function reader(effect: SourceEffect) {
  const table = (key: "floats" | "vectors" | "flags" | "textures") => {
    const from = effect[key] ?? {};
    if (typeof from !== "object" || Array.isArray(from)) throw new Error(`${key} are not a list of names`);
    return new Map(Object.entries(from as object).map(([k, v]) => [k.toLowerCase(), v as unknown]));
  };
  const [floats, vectors, flags, textures] = [table("floats"), table("vectors"), table("flags"), table("textures")];
  const find = (from: Map<string, unknown>, name: string) => {
    const key = name.toLowerCase();
    return from.get(from.has(`${key}1`) ? `${key}1` : key);
  };
  const isNumber = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
  const vectorsOf = <T extends number[]>(size: number, names: string[]) =>
    names.flatMap((name) => {
      const v = find(vectors, name);
      if (v === undefined) return [];
      if (!Array.isArray(v) || v.length < size || !v.slice(0, size).every(isNumber)) throw new Error(`${name} is not ${size} numbers`);
      return [v.slice(0, size) as T];
    });
  return {
    number: (...names: string[]) => {
      for (const name of names) {
        const v = find(floats, name);
        if (v === undefined) continue;
        if (!isNumber(v)) throw new Error(`${name} is not a number`);
        return v;
      }
      return undefined;
    },
    pairs: (...names: string[]) => vectorsOf<Pair>(2, names),
    triple: (...names: string[]) => vectorsOf<Triple>(3, names)[0] as Triple | undefined,
    flag: (...names: string[]) => names.some((n) => Number(find(flags, n) ?? 0) !== 0),
    hasTexture: (name: string) => find(textures, name) !== undefined,
  };
}

/** The effect a material was made for, judged by names: the game keeps it in shaders we do not run. */
export function familyOf(material: string, shader: string): Family {
  const name = `${material} ${shader}`.toLowerCase();
  const [file, kind] = [material.toLowerCase(), shader.toLowerCase()];
  if (/inferno|infernus/.test(file) && /flame|fire_hair|hair_flame/.test(file)) return "flame";
  if (file.includes("lash") && file.includes("sparkle")) return "sparkle";
  if (file.includes("viscous") && /slime|glass|swatch/.test(file)) return "slime";
  if (/spectral|ghost/.test(kind) || /haze.*spectral/.test(name)) return "spectral";
  if (kind.includes("smoke") || /haze.*(head_smoke|ui_smoke)/.test(name)) return "smoke";
  return "surface";
}

const clamp01 = (v: number) => Math.min(1, Math.max(0, v));
const any = (v: number[]) => v.some((x) => x !== 0);
const moves = (m: UvMotion) => any(m.scroll) || any(m.offset) || m.turn !== 0 || m.scale[0] !== 1 || m.scale[1] !== 1;

/** Reads the parameters. Null: nothing here is alive. Throws when they are damaged. */
export function readLiveParams(effect: SourceEffect, hasEmissiveMap: boolean): LiveParams | null {
  if (!effect || typeof effect !== "object") throw new Error("the parameters are not an object");
  const { shader = "", material = "", maskTexture } = effect;
  if (typeof shader !== "string" || typeof material !== "string") throw new Error("the names are not text");
  const p = reader(effect);
  const family = familyOf(material, shader);

  const radians = (degrees = 0) => THREE.MathUtils.degToRad(degrees);
  const color: UvMotion = {
    // the first one listed counts, also when it is zero
    scroll: p.pairs("g_vAlbedoScrollSpeed", "g_vTranslucentScrollSpeed0_1", "g_vTranslucentScrollSpeed1")[0] ?? [0, 0],
    scale: p.pairs("g_vTexCoordScale", "g_vAlbedoTexCoordScale")[0] ?? [1, 1],
    offset: p.pairs("g_vTexCoordOffset", "g_vAlbedoTexCoordOffset")[0] ?? [0, 0],
    turn: radians(p.number("g_flAlbedoTexcoordRotation", "g_flTexCoordRotation")),
  };
  const emissive: UvMotion = {
    scroll: p.pairs("g_vSelfIllumScrollSpeed")[0] ?? color.scroll,
    scale: p.pairs("g_vSelfIllumTexcoordScale")[0] ?? color.scale,
    offset: p.pairs("g_vSelfIllumTexcoordOffset")[0] ?? color.offset,
    turn: radians(p.number("g_flSelfIllumTexcoordRotation")),
  };

  const wave = (w: "A" | "B"): Wave => {
    const x = p.triple(`g_vJitterAmplitudesX${w}`, ...(w === "A" ? ["g_vJitterExpression"] : [])) ?? [0, 0, 0];
    const rest: Triple = w === "A" ? x : [0, 0, 0];
    return {
      amplitudes: [x, p.triple(`g_vJitterAmplitudesY${w}`) ?? rest, p.triple(`g_vJitterAmplitudesZ${w}`) ?? rest],
      frequencies: p.triple(`g_vJitterFrequencies${w}`) ?? [1, 1, 1],
      speed: p.number(`g_flJitterSpeed${w}`) ?? (w === "A" ? 1 : 0),
    };
  };
  const [a, b] = [wave("A"), wave("B")];
  const [timeStep, step] = [p.number("g_flJitterQuantizeTime") ?? 0, p.number("g_flJitterQuantizeDisplacement") ?? 0];
  const jitter = [...a.amplitudes, ...b.amplitudes].some(any) ? { a, b, timeStep, step } : null;

  const additive = family === "sparkle" || p.flag("F_ADDITIVE_BLEND", "F_ADDITIVE");
  const opacity = clamp01(p.number("g_flOpacityScale", "g_flAlphaScale") ?? 1);
  const selfIllum = p.flag("F_SELF_ILLUM");
  const tint = p.triple("g_vSelfIllumTint") ?? [1, 1, 1];
  const glow = Math.max(0, p.number("g_flSelfIllumScale") ?? 1);
  const glowAlbedo = clamp01(p.number("g_flSelfIllumAlbedoFactor") ?? 1);
  const rim = Math.max(0, p.number("g_flFresnelExponent") ?? (family === "slime" || family === "spectral" ? 3 : 0));
  const sparkleSpeed = p.number("g_flAnimationRate", "g_flSparkleSpeed") ?? 1;

  if (maskTexture !== undefined && !(Number.isInteger(maskTexture) && (maskTexture as number) >= 0)) throw new Error("maskTexture is not a number of a texture");
  // the file names one mask: the first of the known parameters, and the jitter one comes before the others
  const use = p.hasTexture("g_tJitterMask") ? "jitter" : "opacity";
  const mask = maskTexture === undefined || (use === "jitter" && !jitter) ? null : ({ texture: maskTexture as number, use } as const);

  const glowsWithoutMap = selfIllum && !hasEmissiveMap && glow > 0 && any(tint);
  const alive = family !== "surface" || moves(color) || any(emissive.scroll) || jitter || opacity !== 1 || additive || glowsWithoutMap;
  if (!alive) return null;
  return { family, color, emissive, jitter, opacity, additive, selfIllum, tint, glow, glowAlbedo, rim, sparkleSpeed, mask };
}

/** Scale, then turn around the middle, then the shift and what has scrolled by `seconds`. */
export function uvMatrix(m: UvMotion, seconds: number, out: THREE.Matrix3): THREE.Matrix3 {
  const [cos, sin] = [Math.cos(m.turn), Math.sin(m.turn)];
  const [sx, sy] = m.scale;
  // textures repeat, so whole turns are dropped: a large number would eat the precision of the shader
  const shift = (i: 0 | 1) => 0.5 + ((m.offset[i] + m.scroll[i] * seconds) % 1);
  return out.set(
    sx * cos, sy * sin, shift(0) - 0.5 * (sx * cos + sy * sin),
    -sx * sin, sy * cos, shift(1) - 0.5 * (sy * cos - sx * sin),
    0, 0, 1,
  ); // prettier-ignore
}

const TURN = Math.PI * 2;

/** How far waves A and B have run; time goes in steps when the material says so. */
export function jitterPhase(j: NonNullable<LiveParams["jitter"]>, seconds: number, out: THREE.Vector2): THREE.Vector2 {
  const t = j.timeStep > 0 ? Math.floor(seconds / j.timeStep) * j.timeStep : seconds;
  return out.set((t * j.a.speed) % TURN, (t * j.b.speed) % TURN);
}

type Motion = { key: string; apply: (shader: Shader) => void; followers: (() => void)[] };
/** What moves the vertices of a material, for shells that have to move along. */
const motions = new WeakMap<THREE.Material, Motion>();

/** Makes `follower` move its vertices the way `source` does, until the live materials are disposed. */
export function shareMotion(source: THREE.Material, follower: THREE.Material) {
  const motion = motions.get(source);
  if (motion) motion.followers.push(addMaterialShaderHook(follower, motion.key, motion.apply));
}

const inVertex = (shader: Shader, declarations: string, after: string, code: string) => {
  shader.vertexShader = shader.vertexShader.replace("void main() {", `${declarations}\nvoid main() {`).replace(`#include <${after}>`, `#include <${after}>\n${code}`);
};

function motionOf(j: NonNullable<LiveParams["jitter"]>, phase: { value: THREE.Vector2 }, mask: THREE.Texture | null): Motion {
  const rows = (w: Wave) => ({ value: new THREE.Matrix3().set(...w.amplitudes[0], ...w.amplitudes[1], ...w.amplitudes[2]) });
  const uniforms: Record<string, THREE.IUniform> = {
    uKaeJitterPhase: phase,
    uKaeJitterA: rows(j.a),
    uKaeJitterB: rows(j.b),
    uKaeJitterFrequencyA: { value: new THREE.Vector3(...j.a.frequencies) },
    uKaeJitterFrequencyB: { value: new THREE.Vector3(...j.b.frequencies) },
    uKaeJitterStep: { value: Math.max(0, j.step) },
  };
  if (mask) uniforms.uKaeJitterMask = { value: mask };
  return {
    key: `kae-jitter${mask ? "-mask" : ""}`,
    followers: [],
    apply: (shader) => {
      Object.assign(shader.uniforms, uniforms);
      inVertex(
        shader,
        `uniform vec2 uKaeJitterPhase;
uniform mat3 uKaeJitterA;
uniform mat3 uKaeJitterB;
uniform vec3 uKaeJitterFrequencyA;
uniform vec3 uKaeJitterFrequencyB;
uniform float uKaeJitterStep;
${mask ? "uniform sampler2D uKaeJitterMask;" : ""}`,
        "begin_vertex",
        `  {
    // the game's axes: Z is up
    vec3 p = vec3(position.x, -position.z, position.y);
    vec3 d = uKaeJitterA * sin(uKaeJitterPhase.x + p * uKaeJitterFrequencyA) + uKaeJitterB * sin(uKaeJitterPhase.y + p * uKaeJitterFrequencyB);
    d = vec3(d.x, d.z, -d.y);
    // the steps go down along the axes of the file, after the turn
    if (uKaeJitterStep > 0.0) d = floor(d / uKaeJitterStep) * uKaeJitterStep;
    ${mask ? "d *= texture2D(uKaeJitterMask, uv).r;" : ""}
    transformed += d;
  }`,
      );
    },
  };
}

type Look = { key: string; apply: (shader: Shader) => void };

/** Everything except the movement of the vertices. */
function lookOf(p: LiveParams, u: { color: THREE.IUniform; emissive: THREE.IUniform; time: THREE.IUniform }, hasEmissiveMap: boolean, mask: THREE.Texture | null): Look {
  const parts = {
    uv: moves(p.color),
    emissiveUv: hasEmissiveMap && moves(p.emissive),
    mask: !!mask,
    glow: p.selfIllum && !hasEmissiveMap && p.glow > 0,
    rim: p.rim > 0,
    sparkle: p.family === "sparkle",
  };
  const on = (Object.keys(parts) as (keyof typeof parts)[]).filter((k) => parts[k]);
  const when = (part: keyof typeof parts, text: string) => (parts[part] ? text : "");
  return {
    key: `kae-live:${on.join()}`,
    apply: (shader) => {
      Object.assign(shader.uniforms, {
        uKaeUv: u.color,
        uKaeEmissiveUv: u.emissive,
        uKaeTime: u.time,
        uKaeMask: { value: mask },
        uKaeGlow: { value: new THREE.Vector3(...p.tint).multiplyScalar(p.glow) },
        uKaeGlowAlbedo: { value: p.glowAlbedo },
        uKaeRim: { value: p.rim },
      });
      const varyings = `${when("mask", "varying vec2 vKaeUv;")}\n${when("sparkle", "varying vec2 vKaeCell;")}`;
      inVertex(
        shader,
        `uniform mat3 uKaeUv;\nuniform mat3 uKaeEmissiveUv;\n${varyings}`,
        "uv_vertex",
        `${when("mask", "vKaeUv = (uKaeUv * vec3(uv, 1.0)).xy;")}
${when("sparkle", "vKaeCell = uv * 13.0;")}
${when("uv", "#ifdef USE_MAP\n  vMapUv = (uKaeUv * vec3(vMapUv, 1.0)).xy;\n#endif")}
${when("emissiveUv", "#ifdef USE_EMISSIVEMAP\n  vEmissiveMapUv = (uKaeEmissiveUv * vec3(vEmissiveMapUv, 1.0)).xy;\n#endif")}`,
      );
      shader.fragmentShader = shader.fragmentShader
        .replace(
          "void main() {",
          `uniform float uKaeTime;
uniform sampler2D uKaeMask;
uniform vec3 uKaeGlow;
uniform float uKaeGlowAlbedo;
uniform float uKaeRim;
${varyings}
void main() {`,
        )
        // before the cut-out, so that the mask cuts as well
        .replace(
          "#include <alphatest_fragment>",
          `${when("mask", "diffuseColor.a *= texture2D(uKaeMask, vKaeUv).r;")}
${when(
  "sparkle",
  `{
    float moment = fract(uKaeTime + dot(floor(vKaeCell), vec2(0.137, 0.317)));
    diffuseColor.a *= smoothstep(0.0, 0.15, moment) * (1.0 - smoothstep(0.4, 0.8, moment));
  }`,
)}
#include <alphatest_fragment>`,
        )
        .replace(
          "#include <emissivemap_fragment>",
          `#include <emissivemap_fragment>
${when("glow", "totalEmissiveRadiance += uKaeGlow * mix(vec3(1.0), diffuseColor.rgb, uKaeGlowAlbedo);")}
${when("rim", "totalEmissiveRadiance += diffuseColor.rgb * pow(clamp(1.0 - abs(dot(normal, normalize(vViewPosition))), 0.0, 1.0), uKaeRim);")}`,
        );
    },
  };
}

const NO_CHANGE = { update: () => {}, dispose: () => {} };

function install(material: THREE.MeshStandardMaterial, p: LiveParams, mask: THREE.Texture | null) {
  const before = {
    transparent: material.transparent,
    depthWrite: material.depthWrite,
    blending: material.blending,
    opacity: material.opacity,
    emissiveIntensity: material.emissiveIntensity,
  };
  const emissive = material.emissive.clone();
  const undo: (() => void)[] = [];

  if (p.additive) material.blending = THREE.AdditiveBlending;
  if (p.additive || p.family === "smoke" || p.family === "spectral" || p.family === "slime") {
    material.transparent = true;
    material.depthWrite = false;
  }
  material.opacity *= p.opacity;
  if (material.emissiveMap && p.selfIllum) {
    material.emissive.setRGB(...p.tint);
    material.emissiveIntensity = p.glow;
  }

  const u = { color: { value: new THREE.Matrix3() }, emissive: { value: new THREE.Matrix3() }, time: { value: 0 } };
  const look = lookOf(p, u, !!material.emissiveMap, p.mask?.use === "opacity" ? mask : null);
  undo.push(addMaterialShaderHook(material, look.key, look.apply));
  const phase = { value: new THREE.Vector2() };
  if (p.jitter) {
    const motion = motionOf(p.jitter, phase, p.mask?.use === "jitter" ? mask : null);
    motions.set(material, motion);
    undo.push(addMaterialShaderHook(material, motion.key, motion.apply), () => {
      motion.followers.forEach((f) => f());
      motions.delete(material);
    });
  }
  return {
    update: (seconds: number) => {
      uvMatrix(p.color, seconds, u.color.value);
      uvMatrix(p.emissive, seconds, u.emissive.value);
      u.time.value = (seconds * p.sparkleSpeed) % 1;
      if (p.jitter) jitterPhase(p.jitter, seconds, phase.value);
    },
    dispose: () => {
      undo.forEach((f) => f());
      Object.assign(material, before);
      material.emissive.copy(emissive);
      material.needsUpdate = true;
    },
  };
}

/** Our own copy of a mask: read as numbers and not as colours, and repeating. The picture stays shared. */
function maskCopy(texture: THREE.Texture): THREE.Texture {
  const copy = texture.clone();
  copy.colorSpace = THREE.NoColorSpace;
  copy.wrapS = copy.wrapT = THREE.RepeatWrapping;
  copy.needsUpdate = true;
  return copy;
}

/**
 * Brings to life the materials the game animates: flowing textures, trembling edges, glow, sparkles.
 * `loadTexture` gives a texture of the model file by its number. The picture depends only on the time given to `update`.
 */
export async function installLiveMaterials(root: THREE.Object3D, loadTexture?: (index: number) => Promise<THREE.Texture>): Promise<LiveMaterials> {
  const diagnostics: string[] = [];
  const found = new Map<THREE.MeshStandardMaterial, LiveParams>();
  const seen = new Set<THREE.Material>();
  const shells: THREE.Mesh[] = [];
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    if (mesh.userData.previewOutline) {
      shells.push(mesh);
      return;
    }
    for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
      const material = m as THREE.MeshStandardMaterial;
      if (seen.has(m) || !material.isMeshStandardMaterial || m.userData.source2Effect === undefined) continue;
      seen.add(m);
      try {
        const params = readLiveParams(m.userData.source2Effect as SourceEffect, !!material.emissiveMap);
        if (params) found.set(material, params);
      } catch (e) {
        diagnostics.push(`${m.name || "material"}: ${(e as Error).message}`);
      }
    }
  });

  // all masks first: nothing changes on the model until everything is here
  const masks = new Map<number, Promise<THREE.Texture | null>>();
  if (loadTexture) {
    for (const { mask } of found.values()) {
      if (!mask || masks.has(mask.texture)) continue;
      // inside a function of its own: a loader may also throw at once
      const load = async () => maskCopy(await loadTexture(mask.texture));
      masks.set(
        mask.texture,
        load().catch((e: unknown) => {
          diagnostics.push(`mask ${mask.texture}: ${e instanceof Error ? e.message : String(e)}`);
          return null;
        }),
      );
    }
  }
  const ready = new Map(await Promise.all([...masks].map(async ([i, t]) => [i, await t] as const)));

  const live = [...found].map(([material, params]) => {
    const mask = params.mask ? ready.get(params.mask.texture) : undefined;
    // without its mask an effect would cover the whole piece
    return mask === null ? NO_CHANGE : install(material, params, mask ?? null);
  });
  const followed = new Set<THREE.Material>();
  for (const shell of shells) {
    const [source, own] = [(shell.parent as THREE.Mesh | null)?.material, shell.material];
    if (!source || Array.isArray(source) || Array.isArray(own) || followed.has(own)) continue;
    followed.add(own);
    shareMotion(source, own);
  }

  const update = (seconds: number) => live.forEach((l) => l.update(seconds));
  update(0);
  return {
    update,
    dispose: () => {
      live.splice(0).forEach((l) => l.dispose());
      ready.forEach((t) => t?.dispose());
      ready.clear();
    },
    diagnostics,
  };
}
