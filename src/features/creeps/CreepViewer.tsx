/** One trooper in 3D with the player's colours on it. The model comes as the mod draws it; colours go on here. */
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { GLTFLoader } from "three/examples/jsm/loaders/GLTFLoader.js";
import { call } from "../../lib/api";
import { createStage, VIEW_FROM, type Stage } from "../skins/scene/stage";
import { disposeTree } from "../skins/scene/modelSource";
import { dress, type Look } from "./paint";
import { standFlag } from "./flag";
import { findHead, readHat, wear, type Hat, type Place } from "./hat";

export default function CreepViewer({ kind, side, look, hat, place }: { kind: string; side: string; look: Look; hat?: Hat; place?: Place }) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const scene = useRef<{ stage: Stage; controls: OrbitControls } | null>(null);
  const [model, setModel] = useState<THREE.Object3D | null>(null);
  const [state, setState] = useState<"loading" | "ready" | "failed">("loading");
  const [shape, setShape] = useState<{ id: string; g: THREE.BufferGeometry } | null>(null);
  const id = hat?.id;

  useEffect(() => {
    if (!id) return;
    let gone = false;
    call<ArrayBuffer | number[]>("creeps_hat", { id })
      .then((raw) => {
        if (!gone) setShape({ id, g: readHat(raw instanceof ArrayBuffer ? raw : new Uint8Array(raw).buffer) });
      })
      .catch((e) => console.error("creep hat", e));
    return () => {
      gone = true;
    };
  }, [id]);

  useEffect(() => {
    const el = host.current!;
    const stage = createStage(el);
    const controls = new OrbitControls(stage.camera, stage.renderer.domElement);
    controls.enableDamping = true;
    scene.current = { stage, controls };
    const watch = new ResizeObserver(() => stage.setSize(el.clientWidth, el.clientHeight));
    watch.observe(el);
    let frame = requestAnimationFrame(function tick() {
      controls.update();
      stage.composer.render();
      frame = requestAnimationFrame(tick);
    });
    return () => {
      cancelAnimationFrame(frame);
      watch.disconnect();
      controls.dispose();
      stage.dispose();
      scene.current = null;
    };
  }, []);

  useEffect(() => {
    let gone = false;
    let shown: THREE.Object3D | null = null;
    setState("loading");
    call<ArrayBuffer | number[]>("creeps_model", { kind, side })
      .then((raw) => new GLTFLoader().parseAsync(raw instanceof ArrayBuffer ? raw : new Uint8Array(raw).buffer, ""))
      .then((gltf) => {
        const now = scene.current;
        if (gone || !now) return disposeTree(gltf.scene);
        shown = gltf.scene;
        standFlag(shown);
        now.stage.scene.add(shown);
        const box = new THREE.Box3().setFromObject(shown);
        const size = box.getSize(new THREE.Vector3());
        const mid = box.getCenter(new THREE.Vector3());
        const r = Math.max(size.x, size.y, size.z) || 1;
        const { camera } = now.stage;
        // the medic is seen from the other side: its flag stands on this one and would hide the face
        const from = VIEW_FROM.clone();
        if (kind === "medic") from.z *= -1;
        camera.position.copy(mid).addScaledVector(from, (r / 2 / Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) * 1.6);
        camera.near = r / 100;
        camera.far = r * 100;
        camera.updateProjectionMatrix();
        now.controls.target.copy(mid);
        now.controls.minDistance = r * 0.3;
        now.controls.maxDistance = r * 6;
        setModel(shown);
        setState("ready");
      })
      .catch((e) => {
        console.error("creep model", e);
        if (!gone) setState("failed");
      });
    return () => {
      gone = true;
      setModel(null);
      if (shown) {
        scene.current?.stage.scene.remove(shown);
        disposeTree(shown);
      }
    };
  }, [kind, side]);

  useEffect(() => {
    if (!model) return;
    // a colour being dragged changes faster than textures can be painted
    const frame = requestAnimationFrame(() => dress(model, look));
    return () => cancelAnimationFrame(frame);
  }, [model, look]);

  useEffect(() => {
    if (!model || !hat || !place || shape?.id !== hat.id) return;
    let worn: THREE.SkinnedMesh | null = null;
    // after the pieces that are shown have been chosen
    const frame = requestAnimationFrame(() => {
      const head = findHead(model);
      if (head) worn = wear(head, shape.g, hat, place);
    });
    return () => {
      cancelAnimationFrame(frame);
      if (!worn) return;
      worn.removeFromParent();
      worn.geometry.dispose();
      (worn.material as THREE.Material).dispose();
    };
  }, [model, shape, hat, place]);

  return (
    <div className="skin-viewer">
      <div className="skin-canvas" ref={host} />
      {state !== "ready" && (
        <div className="skin-veil" role="status">
          <b>{t(state === "loading" ? "creeps.loading" : "creeps.failed")}</b>
        </div>
      )}
    </div>
  );
}
