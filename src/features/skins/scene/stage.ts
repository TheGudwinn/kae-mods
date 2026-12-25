import * as THREE from "three";
import { RoomEnvironment } from "three/examples/jsm/environments/RoomEnvironment.js";
import { EffectComposer } from "three/examples/jsm/postprocessing/EffectComposer.js";
import { OutputPass } from "three/examples/jsm/postprocessing/OutputPass.js";
import { RenderPass } from "three/examples/jsm/postprocessing/RenderPass.js";
import { SMAAPass } from "three/examples/jsm/postprocessing/SMAAPass.js";
import { UnrealBloomPass } from "three/examples/jsm/postprocessing/UnrealBloomPass.js";

/** Where the camera looks from, seen from the hero, who faces +X. */
export const VIEW_FROM = new THREE.Vector3(0.88, 0.12, 0.46).normalize();

export type Stage = {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.PerspectiveCamera;
  composer: EffectComposer;
  lights: { key: THREE.DirectionalLight; rim: THREE.DirectionalLight; hemi: THREE.HemisphereLight };
  bloom: UnrealBloomPass;
  smaa: SMAAPass;
  /** In CSS pixels. */
  setSize(width: number, height: number): void;
  dispose(): void;
};

/** The empty scene with its light and post-processing. Draw it with `composer.render()`. */
export function createStage(canvasHost: HTMLElement): Stage {
  // smooth edges come from SMAA: the scene goes into a buffer first, where the canvas's own smoothing does nothing
  const renderer = new THREE.WebGLRenderer({ antialias: false });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 0.95;
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  canvasHost.appendChild(renderer.domElement);

  const scene = new THREE.Scene();
  const pmrem = new THREE.PMREMGenerator(renderer);
  const room = new RoomEnvironment();
  const environment = pmrem.fromScene(room, 0.04);
  room.dispose();
  pmrem.dispose();
  scene.environment = environment.texture;

  const hemi = new THREE.HemisphereLight(0xe9eef9, 0x242022, 0.35);
  const key = new THREE.DirectionalLight(0xfff1dc, 1.1);
  key.position.set(2.8, 4.2, 3.6);
  const rim = new THREE.DirectionalLight(0xff4965, 0.6);
  rim.position.set(-3.5, 2.4, -2.4);
  scene.add(hemi, key, rim);

  // a hero is about 80 units tall; the viewer puts the camera where the model needs it
  const camera = new THREE.PerspectiveCamera(35, 1, 0.5, 5000);
  camera.position.copy(VIEW_FROM).multiplyScalar(200);
  camera.lookAt(0, 0, 0);

  // the outline needs the stencil, bright parts need more than 8 bits for the glow
  const target = new THREE.WebGLRenderTarget(1, 1, { type: THREE.HalfFloatType, stencilBuffer: true });
  const composer = new EffectComposer(renderer, target);
  const bloom = new UnrealBloomPass(new THREE.Vector2(1, 1), 0.3, 0.3, 1.2);
  const smaa = new SMAAPass(1, 1);
  const passes = [new RenderPass(scene, camera), bloom, new OutputPass(), smaa];
  for (const pass of passes) composer.addPass(pass);

  const setSize = (width: number, height: number) => {
    const [w, h] = [Math.max(1, Math.round(width)), Math.max(1, Math.round(height))];
    renderer.setSize(w, h);
    composer.setSize(w, h);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
  };
  setSize(canvasHost.clientWidth, canvasHost.clientHeight);

  return {
    renderer,
    scene,
    camera,
    composer,
    lights: { key, rim, hemi },
    bloom,
    smaa,
    setSize,
    dispose: () => {
      for (const pass of passes) pass.dispose();
      composer.dispose();
      environment.dispose();
      for (const light of [key, rim, hemi]) light.dispose();
      renderer.dispose();
      // browsers keep only a few contexts alive, and the viewer is opened again and again
      renderer.forceContextLoss();
      renderer.domElement.remove();
    },
  };
}
