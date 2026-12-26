import type * as THREE from "three";

/** One changeable part of the hero (a weapon, a hat) and what it can be. `bit` is the variant's number in the model. */
export type BodyGroup = { name: string; choices: { name: string; bit: number }[] };
/** Group name to the bit of the chosen variant. */
export type ChosenGroups = Record<string, number>;

const isBit = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;
const bitsOf = (v: unknown): number[] => (Array.isArray(v) ? v.filter(isBit) : []);

/** Pieces of the model. Outlines hang on them and follow them by themselves. */
function eachPiece(root: THREE.Object3D, visit: (mesh: THREE.Mesh, bits: number[]) => void) {
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (mesh.isMesh && !mesh.userData.previewOutline) visit(mesh, bitsOf(mesh.geometry.userData.meshGroups));
  });
}

/** The groups worth showing: only variants that have something to draw, and at least two of them. */
export function readGroups(root: THREE.Object3D): { groups: BodyGroup[]; chosen: ChosenGroups } {
  const drawn = new Set<number>();
  eachPiece(root, (_, bits) => bits.forEach((b) => drawn.add(b)));

  const byName = new Map<string, BodyGroup>();
  const listed: unknown = root.userData.meshGroups;
  for (const entry of Array.isArray(listed) ? (listed as { bodyGroup?: unknown; name?: unknown; bit?: unknown }[]) : []) {
    const { bodyGroup, name, bit } = entry ?? {};
    if (typeof bodyGroup !== "string" || typeof name !== "string" || !isBit(bit) || !drawn.has(bit)) continue;
    const group = byName.get(bodyGroup) ?? { name: bodyGroup, choices: [] };
    byName.set(bodyGroup, group);
    group.choices.push({ name, bit });
  }

  const groups = [...byName.values()].filter((g) => g.choices.length > 1);
  const usual = new Set(bitsOf(root.userData.defaultMeshGroups));
  const chosen = Object.fromEntries(groups.map((g) => [g.name, (g.choices.find((c) => usual.has(c.bit)) ?? g.choices[0]).bit]));
  return { groups, chosen };
}

/** The material file a piece is drawn with, spelled the way `hidden::plain_material` does it. */
export function materialOf(mesh: THREE.Mesh): string {
  const path: unknown = mesh.geometry.userData.material;
  return typeof path === "string" ? path.toLowerCase().replace(/\\/g, "/").replace(/_c$/, "") : "";
}

/** Material files of all pieces. */
export function materialsOf(root: THREE.Object3D): string[] {
  const out = new Set<string>();
  eachPiece(root, (mesh) => out.add(materialOf(mesh)));
  return [...out];
}

/**
 * Shows the chosen variants. A piece with a number in a listed group needs one of its numbers chosen; the rest is always
 * visible. Pieces of the materials in `hidden` are left out.
 */
export function applyGroups(root: THREE.Object3D, groups: BodyGroup[], chosen: ChosenGroups, hidden: ReadonlySet<string>) {
  const switched = new Set(groups.flatMap((g) => g.choices.map((c) => c.bit)));
  const on = new Set(groups.map((g) => chosen[g.name] ?? g.choices[0]?.bit));
  eachPiece(root, (mesh, bits) => {
    mesh.visible = !hidden.has(materialOf(mesh)) && (!bits.some((b) => switched.has(b)) || bits.some((b) => on.has(b)));
  });
}
