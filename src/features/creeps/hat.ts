/** What a trooper wears in the preview: the model of the thing, placed on the head and bound to the head bone. */
import * as THREE from "three";

export interface Hat {
  id: string;
  x: number;
  y: number;
  z: number;
  turn: number;
  tilt: number;
  size: number;
}

export interface Place {
  size: number;
  x: number;
  z: number;
}

/** How wide a thing of size 1 is, in the model's units. */
const WIDTH = 12;

export function readHat(raw: ArrayBuffer): THREE.BufferGeometry {
  const head = new DataView(raw);
  const n = head.getUint32(0, true);
  const colors = new Uint8Array(raw, 8 + n * 24, n * 4);
  const linear = new Float32Array(n * 3);
  const c = new THREE.Color();
  for (let i = 0; i < n; i++) {
    c.setRGB(colors[i * 4] / 255, colors[i * 4 + 1] / 255, colors[i * 4 + 2] / 255, THREE.SRGBColorSpace);
    linear.set([c.r, c.g, c.b], i * 3);
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(new Float32Array(raw, 8, n * 3), 3));
  g.setAttribute("normal", new THREE.BufferAttribute(new Float32Array(raw, 8 + n * 12, n * 3), 3));
  g.setAttribute("color", new THREE.BufferAttribute(linear, 3));
  g.setIndex(new THREE.BufferAttribute(new Uint16Array(raw, 8 + n * 28, head.getUint32(4, true)), 1));
  return g;
}

interface Head {
  mesh: THREE.SkinnedMesh;
  bone: number;
  /** The top of the head, in the space the preview's meshes were made in: y up, facing x. */
  top: THREE.Vector3;
}

/** The highest point of the healthy head's pieces; flames and wicks stand above it and do not count. */
export function findHead(root: THREE.Object3D): Head | null {
  let found: { mesh: THREE.SkinnedMesh; bone: number } | null = null;
  const points: THREE.Vector3[] = [];
  root.traverse((o) => {
    const mesh = o as THREE.SkinnedMesh;
    if (!mesh.isSkinnedMesh || mesh.userData.hat) return;
    // group 2 of the game's models is the head of a healthy trooper
    const bits: number[] = mesh.geometry.userData.meshGroups ?? [];
    if (!bits.includes(2) || /flame|trooper_01_vc/.test((mesh.material as THREE.Material).name)) return;
    const bone = mesh.skeleton.bones.findIndex((b) => b.name === "head");
    if (bone < 0) return;
    found ??= { mesh, bone };
    const position = mesh.geometry.attributes.position as THREE.BufferAttribute;
    for (let i = 0; i < position.count; i++) points.push(new THREE.Vector3().fromBufferAttribute(position, i));
  });
  const head = found as { mesh: THREE.SkinnedMesh; bone: number } | null;
  if (!head) return null;
  const top = points.reduce((m, p) => Math.max(m, p.y), -Infinity);
  const cap = points.filter((p) => p.y > top - 8);
  const middle = (pick: (p: THREE.Vector3) => number) => (Math.min(...cap.map(pick)) + Math.max(...cap.map(pick))) / 2;
  return { ...head, top: new THREE.Vector3(middle((p) => p.x), top, middle((p) => p.z)) };
}

export function wear(head: Head, shape: THREE.BufferGeometry, hat: Hat, place: Place): THREE.SkinnedMesh {
  const size = WIDTH * place.size * hat.size;
  // forward, up, and to the side (the preview's z runs the other way than the player's "sideways")
  const at = new THREE.Vector3(head.top.x + place.x + hat.x, head.top.y + place.z + hat.z, head.top.z - hat.y);
  // turn around the upright axis, tilt forward and back
  const turned = new THREE.Quaternion().setFromEuler(new THREE.Euler(0, THREE.MathUtils.degToRad(hat.turn), -THREE.MathUtils.degToRad(hat.tilt), "YZX"));
  // the things are made with z up
  const upright = new THREE.Matrix4().makeRotationX(-Math.PI / 2);
  const g = shape.clone().applyMatrix4(upright).applyMatrix4(new THREE.Matrix4().compose(at, turned, new THREE.Vector3(size, size, size)));
  const n = g.attributes.position.count;
  const bones = new Uint16Array(n * 4);
  const weights = new Float32Array(n * 4);
  for (let i = 0; i < n; i++) {
    bones[i * 4] = head.bone;
    weights[i * 4] = 1;
  }
  g.setAttribute("skinIndex", new THREE.BufferAttribute(bones, 4));
  g.setAttribute("skinWeight", new THREE.BufferAttribute(weights, 4));
  const mesh = new THREE.SkinnedMesh(g, new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.8, side: THREE.DoubleSide }));
  mesh.userData.hat = true;
  mesh.frustumCulled = false;
  head.mesh.parent?.add(mesh);
  mesh.position.copy(head.mesh.position);
  mesh.quaternion.copy(head.mesh.quaternion);
  mesh.scale.copy(head.mesh.scale);
  mesh.bind(head.mesh.skeleton, head.mesh.bindMatrix);
  return mesh;
}
