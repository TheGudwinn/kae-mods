import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { Actor, Size } from "./actor";
import { createStage } from "./stage";
import { LOOKS, type LookId, type Place, type Staging } from "./stagings";

export type Label = { title: string; note?: string };
export type TeamMember = { id: string; label: Label };

export type Team = {
  renderer: THREE.WebGLRenderer;
  /** Who is on the scene and in which order. A hero that stays keeps its model. */
  members(list: TeamMember[]): void;
  /** Puts the model of a member on the scene in place of the one it had. */
  put(id: string, actor: Actor): void;
  /** The model of a member, when it is there. */
  actor(id: string): Actor | undefined;
  /** Arranges everybody and moves the camera there, unless it was turned by hand since the staging was chosen. */
  arrange(staging: Staging, fresh: boolean): void;
  look(id: LookId): void;
  labels(on: boolean): void;
  select(id: string | null): void;
  play(on: boolean): void;
  reset(): void;
  /** The member under a point of the page. */
  at(x: number, y: number): string | null;
  /** Compiles the shaders of a model beforehand, so that the picture does not stop when it appears. */
  prepare(actor: Actor): Promise<void>;
  shot(): Promise<Blob | null>;
  /** Starts a slow move of the camera and gives the picture as a stream; the promise ends with the move. */
  film(seconds: number): { stream: MediaStream; done: Promise<void>; stop: () => void };
  dispose(): void;
};

/** Milliseconds between frames: 60 a second, whatever the screen can do. */
const FRAME = 1000 / 60;
const GLIDE = 700;
/** Width of a saved picture in pixels. */
const SHOT_WIDTH = 3200;
const FLOOR = 900;
const GUESS: Size = { width: 46, height: 80, depth: 40 };
const LABEL_WIDTH = 512;
const LABEL_HEIGHT = 128;

type Member = TeamMember & { place: Place; actor: Actor | null; sprite: THREE.Sprite; drawn: string };
type View = { eye: THREE.Vector3; target: THREE.Vector3 };

function canvasOf(width: number, height: number, draw: (ctx: CanvasRenderingContext2D) => void) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (ctx) draw(ctx);
  const texture = new THREE.CanvasTexture(canvas);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

const backdrop = (look: (typeof LOOKS)[LookId]) =>
  canvasOf(1024, 512, (ctx) => {
    const down = ctx.createLinearGradient(0, 0, 0, 512);
    down.addColorStop(0, look.top);
    down.addColorStop(1, look.bottom);
    ctx.fillStyle = down;
    ctx.fillRect(0, 0, 1024, 512);
    const glow = ctx.createRadialGradient(0, 0, 0, 0, 0, 1);
    glow.addColorStop(0, look.glow);
    glow.addColorStop(1, look.glow + "00");
    ctx.setTransform(560, 0, 0, 300, 512, 270);
    ctx.fillStyle = glow;
    ctx.fillRect(-1, -1, 2, 2);
  });

/** A line that fits: the end is cut off when it is too long. */
function fitted(ctx: CanvasRenderingContext2D, text: string, width: number) {
  if (ctx.measureText(text).width <= width) return text;
  let end = text.length;
  while (end > 1 && ctx.measureText(text.slice(0, end) + "…").width > width) end--;
  return text.slice(0, end).trimEnd() + "…";
}

const plate = ({ title, note }: Label) =>
  canvasOf(LABEL_WIDTH, LABEL_HEIGHT, (ctx) => {
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.shadowColor = "rgb(0 0 0 / 0.9)";
    ctx.shadowBlur = 12;
    ctx.fillStyle = "#f5f5f6";
    ctx.font = "600 44px Onest, system-ui, sans-serif";
    ctx.fillText(fitted(ctx, title, LABEL_WIDTH - 24), LABEL_WIDTH / 2, note ? 40 : 70);
    if (!note) return;
    ctx.fillStyle = "#b4b6bc";
    ctx.font = "500 28px Onest, system-ui, sans-serif";
    ctx.fillText(fitted(ctx, note, LABEL_WIDTH - 24), LABEL_WIDTH / 2, 90);
  });

/**
 * A scene with a team of heroes. It draws only when something changes: a still scene, a window that is not in use and a
 * scene that is scrolled away cost nothing. `onLost`: the graphics card dropped everything, the scene has to be made anew.
 */
export function createTeam(host: HTMLElement, onLost: () => void): Team {
  const stage = createStage(host);
  const { renderer, scene, camera, composer } = stage;
  const { key, rim, hemi } = stage.lights;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFSoftShadowMap;
  renderer.info.autoReset = false;
  stage.bloom.enabled = false;
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  key.shadow.bias = -0.0008;
  key.shadow.normalBias = 0.6;
  scene.add(key.target, rim.target);

  // names go over the finished picture: neither the light nor the smoothing touches them
  const overlay = new THREE.Scene();

  // it fades into the backdrop; drawn before the heroes, so their outlines stay on top of it
  const fade = canvasOf(256, 256, (ctx) => {
    const g = ctx.createRadialGradient(128, 128, 0, 128, 128, 128);
    g.addColorStop(0, "#ffffff");
    g.addColorStop(0.35, "#c8c8c8");
    g.addColorStop(1, "#000000");
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 256, 256);
  });
  fade.colorSpace = THREE.NoColorSpace;
  const ground = new THREE.MeshStandardMaterial({ alphaMap: fade, roughness: 0.85, metalness: 0, blending: THREE.CustomBlending, depthWrite: false });
  const floor = new THREE.Mesh(new THREE.PlaneGeometry(FLOOR, FLOOR), ground);
  floor.rotation.x = -Math.PI / 2;
  floor.renderOrder = -10;
  floor.receiveShadow = true;
  scene.add(floor);
  const ring = new THREE.Mesh(new THREE.RingGeometry(0.93, 1, 64), new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.85, depthWrite: false }));
  ring.rotation.x = -Math.PI / 2;
  ring.visible = false;
  scene.add(ring);

  const controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = true;
  controls.maxPolarAngle = Math.PI / 2 - 0.01;
  controls.enablePan = false;

  let members: Member[] = [];
  let staging: Staging | null = null;
  let playing = true;
  let named = true;
  let selected: string | null = null;
  let turned = false;
  let glide: { from: View; to: View; start: number } | null = null;
  let filming: { start: number; ms: number; from: View; end: () => void } | null = null;

  let raf = 0;
  let last = 0;
  let dirty = true;
  let gone = false;
  let seen = true;
  const clock = new THREE.Clock();
  const active = () => filming !== null || (seen && !document.hidden && document.hasFocus());
  const wake = () => {
    dirty = true;
    if (!raf && !gone) raf = requestAnimationFrame(loop);
  };

  const draw = () => {
    renderer.info.reset();
    composer.render();
    if (!named) return;
    renderer.setRenderTarget(null);
    renderer.autoClear = false;
    renderer.render(overlay, camera);
    renderer.autoClear = true;
  };
  const ease = (t: number) => 1 - (1 - t) ** 3;
  const loop = (now: number) => {
    raf = 0;
    const on = active();
    if (gone || (!on && !dirty)) return;
    const late = now - last;
    if (on && late < FRAME - 1) {
      raf = requestAnimationFrame(loop);
      return;
    }
    last = late > FRAME * 2 ? now : last + FRAME;
    dirty = false;
    const dt = Math.min(clock.getDelta(), 0.1);
    let more = false;
    if (filming) {
      const part = Math.min(1, (now - filming.start) / filming.ms);
      const { eye, target } = filming.from;
      // from one side to the other, a little closer in the middle
      const side = new THREE.Vector3().subVectors(eye, target).applyAxisAngle(new THREE.Vector3(0, 1, 0), (part - 0.5) * 0.7);
      camera.position.copy(target).addScaledVector(side, 1 - Math.sin(part * Math.PI) * 0.12);
      camera.lookAt(target);
      more = true;
      if (part >= 1) filming.end();
    } else if (glide) {
      const part = Math.min(1, (now - glide.start) / GLIDE);
      camera.position.lerpVectors(glide.from.eye, glide.to.eye, ease(part));
      controls.target.lerpVectors(glide.from.target, glide.to.target, ease(part));
      camera.lookAt(controls.target);
      more = true;
      if (part >= 1) glide = null;
    } else if (controls.update()) more = true;
    if (playing || filming) {
      for (const m of members) {
        if (!m.actor?.moves()) continue;
        m.actor.update(dt);
        more = true;
      }
    }
    draw();
    if (on && (more || dirty) && !raf) raf = requestAnimationFrame(loop);
  };

  const sizeOf = (m: Member) => m.actor?.size() ?? GUESS;
  /** Where the camera sees everybody. */
  const wholeView = (): View => {
    const s = staging;
    const points: THREE.Vector3[] = [];
    for (const m of members) {
      const { width, height, depth } = sizeOf(m);
      const [w, d] = [Math.min(width, 90) / 2, Math.min(depth, 90) / 2];
      const r = Math.max(w, d);
      for (const x of [-r, r]) for (const y of [0, Math.min(height, 120) + (named ? 16 : 4)]) for (const z of [-d, d]) points.push(new THREE.Vector3(m.place.x + x, m.place.y + y, m.place.z + z));
    }
    if (!points.length) points.push(new THREE.Vector3(-40, 0, 0), new THREE.Vector3(40, 90, 0));
    const box = new THREE.Box3().setFromPoints(points);
    const target = box.getCenter(new THREE.Vector3());
    const up = THREE.MathUtils.degToRad(s?.camera.up ?? 5);
    const side = THREE.MathUtils.degToRad(s?.camera.side ?? 0);
    const back = new THREE.Vector3(Math.sin(side) * Math.cos(up), Math.sin(up), Math.cos(side) * Math.cos(up));
    const right = new THREE.Vector3(0, 1, 0).cross(back).normalize();
    const above = back.clone().cross(right);
    const tall = Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
    const wide = tall * camera.aspect;
    let away = 60;
    for (const p of points) {
      const d = p.clone().sub(target);
      away = Math.max(away, d.dot(back) + Math.max(Math.abs(d.dot(right)) / wide, Math.abs(d.dot(above)) / tall));
    }
    return { eye: target.clone().addScaledVector(back, away * 1.06), target };
  };
  const goHome = (smooth: boolean) => {
    const to = wholeView();
    const reach = to.eye.distanceTo(to.target);
    controls.minDistance = 50;
    controls.maxDistance = reach * 2.2;
    camera.near = 2;
    camera.far = reach * 4 + FLOOR;
    camera.updateProjectionMatrix();
    if (smooth && active() && !matchMedia("(prefers-reduced-motion: reduce)").matches && document.documentElement.dataset.motion !== "off") {
      glide = { from: { eye: camera.position.clone(), target: controls.target.clone() }, to, start: performance.now() };
    } else {
      glide = null;
      camera.position.copy(to.eye);
      controls.target.copy(to.target);
      controls.update();
    }
    wake();
  };

  const settle = () => {
    if (!staging) return;
    const places = staging.places(members.map(sizeOf));
    members.forEach((m, i) => {
      m.place = places[i];
      const { x, y, z, turn } = m.place;
      if (m.actor) {
        m.actor.root.position.set(x, y, z);
        m.actor.root.rotation.y = turn;
      }
      m.sprite.position.set(x, y + Math.min(sizeOf(m).height, 130) + 9, z);
    });
    const around = Math.max(120, ...members.map((m) => Math.hypot(m.place.x, m.place.z) + 90));
    const cam = key.shadow.camera;
    [cam.left, cam.right, cam.top, cam.bottom, cam.near, cam.far] = [-around, around, around, -around, 10, 1200];
    cam.updateProjectionMatrix();
    mark();
  };
  const mark = () => {
    const m = members.find((x) => x.id === selected);
    ring.visible = !!m;
    if (m) {
      const { width, depth } = sizeOf(m);
      ring.scale.setScalar(Math.min(48, Math.max(24, Math.max(width, depth) / 2 + 4)));
      ring.position.set(m.place.x, m.place.y + 0.6, m.place.z);
    }
    wake();
  };

  const dropLabel = (m: Member) => {
    overlay.remove(m.sprite);
    m.sprite.material.map?.dispose();
    m.sprite.material.dispose();
  };
  const writeLabel = (m: Member) => {
    const text = JSON.stringify(m.label);
    if (m.drawn === text) return;
    m.drawn = text;
    m.sprite.material.map?.dispose();
    m.sprite.material.map = plate(m.label);
    m.sprite.material.needsUpdate = true;
  };

  const resize = () => {
    stage.setSize(host.clientWidth || 1, host.clientHeight || 1);
    for (const m of members) m.actor?.setViewportHeight(Math.max(host.clientHeight, 1));
    if (!turned && !filming) goHome(false);
    wake();
  };
  const sizes = new ResizeObserver(resize);
  sizes.observe(host);
  const sight = new IntersectionObserver(([e]) => {
    seen = e.isIntersecting;
    if (seen) wake();
  });
  sight.observe(host);
  const byHand = () => {
    turned = true;
    glide = null;
    wake();
  };
  const lost = (e: Event) => {
    e.preventDefault();
    if (!gone) onLost();
  };
  controls.addEventListener("start", byHand);
  controls.addEventListener("change", wake);
  window.addEventListener("focus", wake);
  document.addEventListener("visibilitychange", wake);
  renderer.domElement.addEventListener("webglcontextlost", lost);

  const api: Team = {
    renderer,
    members: (list) => {
      const before = new Map(members.map((m) => [m.id, m]));
      members = list.map(({ id, label }) => {
        const known = before.get(id);
        before.delete(id);
        if (known) {
          known.label = label;
          writeLabel(known);
          return known;
        }
        const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ depthTest: false, toneMapped: false }));
        sprite.scale.set(56, (56 * LABEL_HEIGHT) / LABEL_WIDTH, 1);
        overlay.add(sprite);
        const m: Member = { id, label, sprite, actor: null, place: { x: 0, y: 0, z: 0, turn: 0 }, drawn: "" };
        writeLabel(m);
        return m;
      });
      for (const m of before.values()) {
        m.actor?.dispose();
        dropLabel(m);
      }
      wake();
    },
    put: (id, actor) => {
      const m = members.find((x) => x.id === id);
      if (!m) return actor.dispose();
      m.actor?.dispose();
      m.actor = actor;
      actor.setViewportHeight(Math.max(host.clientHeight, 1));
      scene.add(actor.root);
    },
    actor: (id) => members.find((m) => m.id === id)?.actor ?? undefined,
    arrange: (next, fresh) => {
      staging = next;
      if (camera.fov !== next.camera.fov) {
        camera.fov = next.camera.fov;
        camera.updateProjectionMatrix();
      }
      if (fresh) turned = false;
      settle();
      if (!turned && !filming) goHome(true);
      wake();
    },
    look: (id) => {
      const l = LOOKS[id];
      if (scene.background instanceof THREE.Texture) scene.background.dispose();
      scene.background = backdrop(l);
      scene.environmentIntensity = l.room;
      for (const [light, from] of [[key, l.key], [rim, l.rim]] as const) {
        light.color.set(from.color);
        light.intensity = from.power;
        light.position.fromArray(from.from).multiplyScalar(320);
      }
      hemi.color.set(l.sky.color);
      hemi.groundColor.set(l.sky.ground);
      hemi.intensity = l.sky.power;
      ground.color.set(l.floor);
      wake();
    },
    labels: (on) => {
      named = on;
      if (!turned && !filming) goHome(true);
      wake();
    },
    select: (id) => {
      selected = id;
      mark();
    },
    play: (on) => {
      playing = on;
      clock.getDelta();
      wake();
    },
    reset: () => {
      turned = false;
      goHome(true);
    },
    at: (x, y) => {
      const r = renderer.domElement.getBoundingClientRect();
      const ray = new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(((x - r.left) / r.width) * 2 - 1, 1 - ((y - r.top) / r.height) * 2), camera);
      let best: { id: string; away: number } | null = null;
      for (const m of members) {
        const { width, height, depth } = sizeOf(m);
        const half = Math.min(38, Math.max(12, Math.max(width, depth) * 0.42));
        const box = new THREE.Box3(new THREE.Vector3(m.place.x - half, m.place.y, m.place.z - half), new THREE.Vector3(m.place.x + half, m.place.y + height, m.place.z + half));
        const hit = ray.ray.intersectBox(box, new THREE.Vector3());
        const away = hit?.distanceTo(camera.position) ?? Infinity;
        if (hit && (!best || away < best.away)) best = { id: m.id, away };
      }
      return best?.id ?? null;
    },
    prepare: async (actor) => {
      // the shaders depend on where the picture goes, and that is the buffer of the composer
      renderer.setRenderTarget(composer.readBuffer);
      const ready = renderer.compileAsync(actor.root, camera, scene);
      renderer.setRenderTarget(null);
      await ready;
    },
    shot: async () => {
      const [w, h] = [host.clientWidth || 1, host.clientHeight || 1];
      const usual = renderer.getPixelRatio();
      const large = Math.max(usual, Math.min(SHOT_WIDTH / w, renderer.capabilities.maxTextureSize / Math.max(w, h)));
      const scale = (ratio: number) => {
        renderer.setPixelRatio(ratio);
        composer.setPixelRatio(ratio);
        stage.setSize(w, h);
      };
      const marked = ring.visible;
      ring.visible = false;
      scale(large);
      draw();
      const blob = new Promise<Blob | null>((ok) => renderer.domElement.toBlob(ok, "image/png"));
      const picture = await blob;
      if (gone) return picture;
      scale(usual);
      ring.visible = marked;
      wake();
      return picture;
    },
    film: (seconds) => {
      const from = { eye: camera.position.clone(), target: controls.target.clone() };
      glide = null;
      ring.visible = false;
      controls.enabled = false;
      let finish = () => {};
      const done = new Promise<void>((ok) => (finish = ok));
      const end = () => {
        if (!filming) return;
        filming = null;
        controls.enabled = true;
        if (!gone) {
          camera.position.copy(from.eye);
          controls.target.copy(from.target);
          controls.update();
          mark();
        }
        finish();
      };
      filming = { start: performance.now(), ms: seconds * 1000, from, end };
      wake();
      return { stream: renderer.domElement.captureStream(30), done, stop: end };
    },
    dispose: () => {
      gone = true;
      cancelAnimationFrame(raf);
      filming?.end();
      sizes.disconnect();
      sight.disconnect();
      window.removeEventListener("focus", wake);
      document.removeEventListener("visibilitychange", wake);
      renderer.domElement.removeEventListener("webglcontextlost", lost);
      controls.dispose();
      for (const m of members) {
        m.actor?.dispose();
        dropLabel(m);
      }
      members = [];
      if (scene.background instanceof THREE.Texture) scene.background.dispose();
      for (const mesh of [floor, ring]) {
        mesh.geometry.dispose();
        (mesh.material as THREE.Material).dispose();
      }
      fade.dispose();
      stage.dispose();
    },
  };
  // how much a frame costs, for measuring by hand
  if (import.meta.env.DEV) Object.assign(window, { kaeTeam: { api, scene, renderer, controls, composer } });
  return api;
}
