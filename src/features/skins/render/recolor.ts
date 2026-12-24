import * as THREE from "three";
import { addMaterialShaderHook } from "../scene/shaderHooks";

/** How the colours of one texture change: hue in degrees, the others as a factor (1 = as it was). */
export type Tint = { hue: number; saturation: number; brightness: number };
export const NO_TINT: Tint = { hue: 0, saturation: 1, brightness: 1 };
export const sameTint = (a: Tint, b: Tint) => a.hue === b.hue && a.saturation === b.saturation && a.brightness === b.brightness;

/** The texture file a material takes its colour from, as the launcher's commands name it. */
export function textureOf(material: THREE.Material): string | null {
  const name = (material.userData as { colorTexture?: string }).colorTexture;
  if (!name || !/^(models|materials)\//i.test(name) || /^materials\/default\//i.test(name)) return null;
  return name.endsWith("_c") ? name : `${name}_c`;
}

// the same sums as `vtex_write::shift`, on the same values: the stored (sRGB) colours, not the linear ones
const GLSL = `
uniform vec3 uKaeTint;
vec3 kaeTint(vec3 linear) {
  if (uKaeTint == vec3(0.0, 1.0, 1.0)) return linear;
  vec3 low = clamp(linear, 0.0, 1.0);
  vec3 c = mix(low * 12.92, 1.055 * pow(low, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, low));
  float high = max(c.r, max(c.g, c.b));
  float d = high - min(c.r, min(c.g, c.b));
  float h = 0.0;
  if (d > 0.0) h = high == c.r ? (c.g - c.b) / d : high == c.g ? (c.b - c.r) / d + 2.0 : (c.r - c.g) / d + 4.0;
  h = mod(h + uKaeTint.x / 60.0, 6.0);
  float s = high > 0.0 ? clamp(d / high * uKaeTint.y, 0.0, 1.0) : 0.0;
  float v = clamp(high * uKaeTint.z, 0.0, 1.0);
  vec3 k = mod(vec3(5.0, 3.0, 1.0) + h, 6.0);
  c = v - v * s * clamp(min(k, 4.0 - k), 0.0, 1.0);
  return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
}
`;

export type Recolor = { textures: string[]; set: (tints: Record<string, Tint>) => void; dispose: () => void };

/** Lets the colours of the model's textures be changed while it is shown. */
export function installRecolor(root: THREE.Object3D): Recolor {
  const uniforms = new Map<string, { value: THREE.Vector3 }>();
  const undo: (() => void)[] = [];
  const seen = new Set<THREE.Material>();
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    for (const m of Array.isArray(mesh.material) ? mesh.material : [mesh.material]) {
      const texture = textureOf(m);
      if (!texture || seen.has(m) || !(m as THREE.MeshStandardMaterial).map) continue;
      seen.add(m);
      const u = uniforms.get(texture) ?? { value: new THREE.Vector3(0, 1, 1) };
      uniforms.set(texture, u);
      undo.push(
        addMaterialShaderHook(m, "kae-tint", (shader) => {
          shader.uniforms.uKaeTint = u;
          shader.fragmentShader = shader.fragmentShader
            .replace("void main() {", `${GLSL}\nvoid main() {`)
            .replace("#include <map_fragment>", "#include <map_fragment>\n  diffuseColor.rgb = kaeTint(diffuseColor.rgb);");
        }),
      );
    }
  });
  return {
    textures: [...uniforms.keys()],
    set: (tints) => {
      for (const [texture, u] of uniforms) {
        const t = tints[texture] ?? NO_TINT;
        u.value.set(t.hue, t.saturation, t.brightness);
      }
    },
    dispose: () => undo.forEach((f) => f()),
  };
}

/** "…/wraith_clothes_color_png_33543699.vtex_c" -> "wraith clothes". */
export const partLabel = (texture: string) =>
  (texture.split("/").pop() ?? texture)
    .replace(/\.vtex_c$/i, "")
    .replace(/[\W_]+(color|colour|albedo|basecolor|diffuse)[\W_]+(png|psd|tga|jpg)([\W_].*)?$/i, "")
    .replace(/_(png|psd|tga|jpg)_[0-9a-f]+$/i, "")
    .replace(/_[0-9a-f]{6,8}$/i, "")
    .replace(/_(png|psd|tga|jpg)$/i, "")
    .replace(/_vmat_g_tcolor\w*$/i, "")
    .replace(/_(color|colour|albedo|basecolor|diffuse)$/i, "")
    .replace(/_+/g, " ")
    .trim();

/** Names of the parts without the word most of them start with (the hero's name). */
export function partLabels(textures: string[]): Record<string, string> {
  const words = textures.map((x) => partLabel(x).split(" "));
  const first = new Map<string, number>();
  for (const w of words) first.set(w[0], (first.get(w[0]) ?? 0) + 1);
  const hero = [...first].find(([, n]) => n > 1 && n * 2 >= words.length)?.[0];
  const used = new Map<string, number>();
  return Object.fromEntries(
    textures.map((x, i) => {
      const label = (words[i].length > 1 && words[i][0] === hero ? words[i].slice(1) : words[i]).join(" ");
      const n = (used.get(label) ?? 0) + 1;
      used.set(label, n);
      return [x, n > 1 ? `${label} ${n}` : label];
    }),
  );
}
