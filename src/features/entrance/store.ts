/** What the launcher keeps about entrances and how a picture of the hero is waited for. */
import { call } from "../../lib/api";
import type { ViewerHandle } from "../skins/HeroViewer";
import { base64, type Design, type Layers, type Pose } from "./draw";

export type Kept = { hero: string; codes: string[]; sign: string; motion: string; sound: string | null; seconds: number; design: Design & { pose?: Pose } };
export type Worn = { addon: string | null; sign: string };
export type State = { worn: Worn; banned: boolean; kept: Kept | null; stale: boolean; others: { file: string; merged: boolean }[]; sounds: string[] };

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));

async function settled(handle: ViewerHandle) {
  // a little longer than one "yes", so a change that is just beginning is not missed
  for (let i = 0, yes = 0; i < 200; i++) {
    await wait(150);
    yes = handle.settled() ? yes + 1 : 0;
    if (yes >= 4) return true;
  }
  return false;
}

/** Waits for the model; with a pose, puts the camera and the movement back first. */
export async function whenSettled(handle: ViewerHandle, pose?: Pose) {
  if (!(await settled(handle))) return false;
  if (!pose) return true;
  handle.apply(pose);
  if (!(await settled(handle))) return false;
  handle.hold(pose.time);
  await wait(200);
  return true;
}

export const save = (kept: Kept, layers: Layers) => call<{ changed: boolean }>("entrance_save", { kept, pictures: { back: base64(layers.back), figure: base64(layers.figure), title: base64(layers.title) } });
