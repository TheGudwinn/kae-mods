/** The medic's clips carry the flag slanted through the body. In the preview it stands upright in the right hand. */
import * as THREE from "three";

export function standFlag(root: THREE.Object3D) {
  const staff = root.getObjectByName("staff_0");
  const hand = root.getObjectByName("hand_R");
  if (!staff?.parent || !hand) return;
  root.updateMatrixWorld(true);
  // how the staff lies in the pose the mesh was made in: upright
  let bind: THREE.Matrix4 | null = null;
  root.traverse((o) => {
    const mesh = o as THREE.SkinnedMesh;
    if (bind || !mesh.isSkinnedMesh) return;
    const i = mesh.skeleton.bones.indexOf(staff as THREE.Bone);
    if (i >= 0) bind = mesh.matrixWorld.clone().multiply(mesh.skeleton.boneInverses[i].clone().invert());
  });
  if (!bind) return;
  const rotation = new THREE.Quaternion();
  const scale = new THREE.Vector3();
  (bind as THREE.Matrix4).decompose(new THREE.Vector3(), rotation, scale);
  const at = hand.getWorldPosition(new THREE.Vector3());
  // a little further out than the fist, so the cloth does not hide the face
  at.z += Math.sign(at.z || 1) * 9;
  const world = new THREE.Matrix4().compose(at, rotation, scale);
  staff.parent.matrixWorld.clone().invert().multiply(world).decompose(staff.position, staff.quaternion, staff.scale);
  root.updateMatrixWorld(true);
}
