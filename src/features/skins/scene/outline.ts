import * as THREE from "three";
import { shareMotion } from "./liveMaterials";
import { addMaterialShaderHook } from "./shaderHooks";

export type Outlines = {
  /** Height of the picture in CSS pixels: the line keeps its width on the screen. */
  setViewportHeight(cssPx: number): void;
  setVisible(on: boolean): void;
  dispose(): void;
};

const WIDTH = 1.6;
/** How far the shell stands behind the model, in line widths: keeps it out of folds. */
const BEHIND = 6;
const STENCIL = 1;
/** After every piece of the model, so that the stencil is complete. */
const ORDER = 1000;

const stencilOf = (m: THREE.Material) => ({
  stencilWrite: m.stencilWrite,
  stencilRef: m.stencilRef,
  stencilFunc: m.stencilFunc,
  stencilFuncMask: m.stencilFuncMask,
  stencilWriteMask: m.stencilWriteMask,
  stencilFail: m.stencilFail,
  stencilZFail: m.stencilZFail,
  stencilZPass: m.stencilZPass,
});

const singleMaterial = (mesh: THREE.Mesh) => (Array.isArray(mesh.material) ? null : (mesh.material as THREE.MeshStandardMaterial));

function wantsOutline(mesh: THREE.Mesh): mesh is THREE.SkinnedMesh {
  const m = singleMaterial(mesh);
  return (mesh as THREE.SkinnedMesh).isSkinnedMesh && !!mesh.geometry.attributes.normal && !!m && !m.transparent && m.alphaTest === 0 && !!m.userData.outline;
}

function shellMaterial(source: THREE.MeshStandardMaterial, height: { value: number }): THREE.MeshBasicMaterial {
  const tint = (source.userData.outline as { tint?: number[] | null }).tint;
  const material = new THREE.MeshBasicMaterial({
    side: THREE.BackSide,
    depthWrite: false,
    stencilWrite: true,
    stencilRef: STENCIL,
    stencilFunc: THREE.NotEqualStencilFunc,
  });
  if (tint) {
    material.color.fromArray(tint).multiplyScalar(0.35);
  } else {
    material.color.setScalar(0.22);
    material.map = source.map;
    // lets the recolouring find it: the line takes the colour of the piece
    if (source.userData.colorTexture) material.userData.colorTexture = source.userData.colorTexture;
  }
  addMaterialShaderHook(material, "kae-outline", (shader) => {
    shader.uniforms.uKaeViewportHeight = height;
    shader.vertexShader = shader.vertexShader.replace("void main() {", "uniform float uKaeViewportHeight;\nvoid main() {").replace(
      "#include <project_vertex>",
      `#include <project_vertex>
  {
    // objectNormal is already turned by the bones; transformedNormal looks inwards on back faces
    vec2 side = (projectionMatrix * vec4(normalMatrix * objectNormal, 0.0)).xy;
    float len = length(side);
    // the same share of the frame across and along, so a wide window has wider lines at the sides
    float share = ${WIDTH.toFixed(1)} * 2.0 / uKaeViewportHeight;
    if (len > 1e-5) gl_Position.xy += side / len * share * gl_Position.w;
    float width = share * -mvPosition.z / projectionMatrix[1][1];
    // only the depth moves back, the place on the screen stays
    vec4 back = projectionMatrix * vec4(mvPosition.xy, mvPosition.z - width * ${BEHIND.toFixed(1)}, 1.0);
    gl_Position.z = back.z / back.w * gl_Position.w;
  }`,
    );
  });
  return material;
}

/**
 * The dark line the game draws around its characters. Attach it after the live materials are installed (they decide what
 * is see-through) and before the recolouring (it has to find the lines). Needs a stencil in the buffer drawn to.
 */
export function attachOutlines(root: THREE.Object3D): Outlines {
  const height = { value: 800 };
  const materials = new Map<THREE.Material, THREE.MeshBasicMaterial>();
  const marked = new Map<THREE.Material, ReturnType<typeof stencilOf>>();
  const shells: THREE.SkinnedMesh[] = [];
  const pieces: THREE.Mesh[] = [];
  root.traverse((o) => {
    if ((o as THREE.Mesh).isMesh && !o.userData.previewOutline) pieces.push(o as THREE.Mesh);
  });

  for (const mesh of pieces.filter(wantsOutline)) {
    const source = singleMaterial(mesh)!;
    let material = materials.get(source);
    if (!material) {
      material = shellMaterial(source, height);
      shareMotion(source, material);
      materials.set(source, material);
    }
    const shell = new THREE.SkinnedMesh(mesh.geometry, material);
    shell.name = `${mesh.name}_outline`;
    shell.userData.previewOutline = true;
    shell.frustumCulled = false;
    shell.renderOrder = ORDER;
    shell.bind(mesh.skeleton, mesh.bindMatrix);
    // a child disappears with its piece
    mesh.add(shell);
    shells.push(shell);
  }

  // only pieces with a line keep it off themselves; it may be drawn over the others
  for (const m of materials.keys()) {
    marked.set(m, stencilOf(m));
    Object.assign(m, {
      stencilWrite: true,
      stencilRef: STENCIL,
      stencilFunc: THREE.AlwaysStencilFunc,
      stencilFail: THREE.KeepStencilOp,
      stencilZFail: THREE.KeepStencilOp,
      stencilZPass: THREE.ReplaceStencilOp,
    });
  }

  return {
    setViewportHeight: (cssPx) => {
      height.value = Math.max(1, cssPx);
    },
    setVisible: (on) => {
      for (const shell of shells) shell.visible = on;
    },
    dispose: () => {
      for (const shell of shells) shell.removeFromParent();
      // the geometry, the skeleton and the texture belong to the model
      for (const m of materials.values()) m.dispose();
      for (const [m, before] of marked) Object.assign(m, before);
      shells.length = 0;
      materials.clear();
      marked.clear();
    },
  };
}
