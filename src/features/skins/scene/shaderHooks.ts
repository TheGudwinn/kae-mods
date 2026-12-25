import type * as THREE from "three";

export type Shader = THREE.WebGLProgramParametersWithUniforms;
type Hook = { key: string; apply: (shader: Shader) => void };
type Hooked = { hooks: Hook[]; giveBack: () => void };

const hasOwn = (o: object, key: string) => Object.prototype.hasOwnProperty.call(o, key);
const hooked = new WeakMap<THREE.Material, Hooked>();
/**
 * How many hooks a material has lost. It is a part of the key: three keeps every program of a material but only the
 * uniforms of the last one it built, so a set of hooks that comes back must not look like one that was already built.
 */
const removals = new WeakMap<THREE.Material, number>();

/** Puts our own `onBeforeCompile` on a material. What the material had before still runs, first. */
function take(material: THREE.Material): Hooked {
  const { onBeforeCompile, customProgramCacheKey } = material;
  // a method of the class must not become the material's own when it is put back
  const own = { compile: hasOwn(material, "onBeforeCompile"), cacheKey: hasOwn(material, "customProgramCacheKey") };
  const hooks: Hook[] = [];
  const compile: typeof onBeforeCompile = (shader, renderer) => {
    onBeforeCompile.call(material, shader, renderer);
    for (const hook of hooks) hook.apply(shader);
  };
  material.onBeforeCompile = compile;
  material.customProgramCacheKey = () =>
    JSON.stringify([own.cacheKey ? customProgramCacheKey.call(material) : onBeforeCompile.toString(), removals.get(material) ?? 0, ...hooks.map((h) => h.key)]);
  return {
    hooks,
    giveBack: () => {
      // somebody else put theirs over ours: ours stays under it and does nothing
      if (material.onBeforeCompile !== compile) return;
      hooked.delete(material);
      const plain = material as Partial<THREE.Material>;
      if (own.compile) material.onBeforeCompile = onBeforeCompile;
      else delete plain.onBeforeCompile;
      if (own.cacheKey) material.customProgramCacheKey = customProgramCacheKey;
      else delete plain.customProgramCacheKey;
    },
  };
}

/**
 * Lets several features change the shader of one material. Returns the undo, which may be called in any order.
 * Materials with the same keys share a program, so `key` has to name everything the change of the text depends on;
 * numbers that differ belong in uniforms. Changes should put text next to an `#include`, not in its place.
 */
export function addMaterialShaderHook(material: THREE.Material, key: string, apply: (shader: Shader) => void): () => void {
  const state = hooked.get(material) ?? take(material);
  hooked.set(material, state);
  const hook = { key, apply };
  state.hooks.push(hook);
  material.needsUpdate = true;
  return () => {
    const at = state.hooks.indexOf(hook);
    if (at < 0) return;
    state.hooks.splice(at, 1);
    removals.set(material, (removals.get(material) ?? 0) + 1);
    if (!state.hooks.length) state.giveBack();
    material.needsUpdate = true;
  };
}
