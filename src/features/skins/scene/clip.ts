import * as THREE from "three";

/** What `game::tracks` sends: every bone at every moment of `times`, the numbers one after another. */
export type PreviewAnimation = {
  duration: number;
  times: number[];
  tracks: { name: string; positions: number[]; rotations: number[]; scales: number[] }[];
};

/** The bones are addressed by uuid: names may repeat, and the loader changes some of them. Unknown bones are left out. */
export function createPreviewClip(root: THREE.Object3D, animation: PreviewAnimation): THREE.AnimationClip {
  const original = new Map<string, THREE.Object3D>();
  const byName = new Map<string, THREE.Object3D>();
  root.traverse((o) => {
    if (!(o as THREE.Bone).isBone) return;
    const name: unknown = o.userData.name;
    if (typeof name === "string" && !original.has(name)) original.set(name, o);
    if (!byName.has(o.name)) byName.set(o.name, o);
  });
  // one array for all tracks: three keeps a Float32Array as it is
  const times = new Float32Array(animation.times);
  const tracks: THREE.KeyframeTrack[] = [];
  for (const t of animation.tracks) {
    const bone = original.get(t.name) ?? byName.get(THREE.PropertyBinding.sanitizeNodeName(t.name));
    if (!bone) continue;
    tracks.push(
      new THREE.VectorKeyframeTrack(`${bone.uuid}.position`, times, t.positions),
      new THREE.QuaternionKeyframeTrack(`${bone.uuid}.quaternion`, times, t.rotations),
      new THREE.VectorKeyframeTrack(`${bone.uuid}.scale`, times, t.scales),
    );
  }
  return new THREE.AnimationClip("preview", animation.duration, tracks);
}
