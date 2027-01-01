/** Small pictures of the things a trooper can wear, drawn once from their own models. */
import * as THREE from "three";
import { useEffect, useState } from "react";
import { call } from "../../lib/api";
import { readHat } from "./hat";

const SIDE = 96;
const drawn = new Map<string, string>();

async function draw(ids: string[], done: () => void) {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.setSize(SIDE, SIDE);
  const scene = new THREE.Scene();
  const sun = new THREE.DirectionalLight(0xffffff, 1.6);
  sun.position.set(1, 2, 1);
  scene.add(new THREE.HemisphereLight(0xffffff, 0x555566, 2.4), sun);
  const camera = new THREE.PerspectiveCamera(28, 1, 0.01, 1000);
  const material = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.8, side: THREE.DoubleSide });
  for (const id of ids) {
    try {
      const raw = await call<ArrayBuffer | number[]>("creeps_hat", { id });
      // the things are made with z up
      const shape = readHat(raw instanceof ArrayBuffer ? raw : new Uint8Array(raw).buffer).rotateX(-Math.PI / 2);
      shape.computeBoundingSphere();
      const ball = shape.boundingSphere!;
      const mesh = new THREE.Mesh(shape, material);
      const away = ball.radius / Math.sin(THREE.MathUtils.degToRad(camera.fov / 2));
      camera.position.set(1, 0.55, 0.7).normalize().multiplyScalar(away * 1.02).add(ball.center);
      camera.lookAt(ball.center);
      scene.add(mesh);
      renderer.render(scene, camera);
      drawn.set(id, renderer.domElement.toDataURL());
      scene.remove(mesh);
      shape.dispose();
      done();
    } catch (e) {
      console.error("thumbnail", id, e);
    }
  }
  material.dispose();
  renderer.dispose();
  renderer.forceContextLoss();
}

/** The pictures drawn so far, by id; the list fills in as they are made. */
export function useThumbs(ids: string[]): (id: string) => string | undefined {
  const [, setCount] = useState(drawn.size);
  const key = ids.join(",");
  useEffect(() => {
    const missing = ids.filter((id) => !drawn.has(id));
    if (missing.length) void draw(missing, () => setCount(drawn.size));
  }, [key]); // eslint-disable-line react-hooks/exhaustive-deps
  return (id) => drawn.get(id);
}
