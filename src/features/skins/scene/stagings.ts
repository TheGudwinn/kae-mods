import type { Size } from "./actor";

/** Where a hero stands: `x` to the right of the picture, `z` towards the camera, `turn` in radians. */
export type Place = { x: number; y: number; z: number; turn: number };

/** What a hero does: the first of the actions it has. `at` holds one moment of it instead of playing. */
export type PoseWish = { action: string; at?: number };

export type Look = {
  /** The backdrop from top to bottom, and the glow behind the heroes. */
  top: string;
  bottom: string;
  glow: string;
  floor: string;
  key: { color: string; power: number; from: [number, number, number] };
  rim: { color: string; power: number; from: [number, number, number] };
  sky: { color: string; ground: string; power: number };
  /** Strength of the reflections of the room. */
  room: number;
};

export const LOOKS = {
  graphite: {
    top: "#17181b", bottom: "#08080a", glow: "#4a4d55", floor: "#2a2b30",
    key: { color: "#fff6ea", power: 2.1, from: [0.55, 1.1, 1] },
    rim: { color: "#c4d2ff", power: 1.9, from: [-0.9, 0.9, -1] },
    sky: { color: "#f2f3f8", ground: "#2c2c32", power: 1 },
    room: 0.55,
  },
  ember: {
    top: "#1a0c0a", bottom: "#070405", glow: "#b0432a", floor: "#3a2220",
    key: { color: "#ffd9b8", power: 2, from: [0.9, 0.9, 0.8] },
    rim: { color: "#ff5a2e", power: 4.2, from: [-1, 0.7, -0.9] },
    sky: { color: "#ffd8cc", ground: "#331512", power: 0.7 },
    room: 0.35,
  },
  night: {
    top: "#070b1a", bottom: "#04050b", glow: "#2f4f9e", floor: "#1c2338",
    key: { color: "#dfe8ff", power: 1.8, from: [-0.6, 1.2, 0.9] },
    rim: { color: "#5f9bff", power: 3.8, from: [1, 0.8, -1] },
    sky: { color: "#b9caff", ground: "#141a30", power: 0.8 },
    room: 0.4,
  },
  gold: {
    top: "#201708", bottom: "#0a0704", glow: "#a8762a", floor: "#3d3019",
    key: { color: "#ffe9c4", power: 2.3, from: [0.4, 1.2, 1] },
    rim: { color: "#ffc45e", power: 3, from: [-1, 1, -0.9] },
    sky: { color: "#fff0d6", ground: "#33260f", power: 0.9 },
    room: 0.5,
  },
} satisfies Record<string, Look>;
export type LookId = keyof typeof LOOKS;

export type Staging = {
  id: string;
  look: LookId;
  /** Tried one after another; a hero without any of them stands still. */
  poses: PoseWish[];
  /** Angle of the camera above the ground and to the side in degrees, and its field of view. */
  camera: { up: number; side: number; fov: number };
  places: (sizes: Size[]) => Place[];
};

/** 0, -1, 1, -2, 2...: the first hero in the middle, the others beside it by turns. */
const fromMiddle = (i: number) => (i % 2 ? -1 : 1) * Math.ceil(i / 2);

/** Puts heroes next to each other, as wide as they are, the first one in the middle. */
function row(sizes: Size[], gap: number): number[] {
  const order = sizes.map((_, i) => i).sort((a, b) => fromMiddle(a) - fromMiddle(b));
  const room = (i: number) => Math.min(78, Math.max(34, sizes[i].width)) + gap;
  const all = order.reduce((n, i) => n + room(i), 0);
  const xs: number[] = [];
  let x = -all / 2;
  for (const i of order) {
    xs[i] = x + room(i) / 2;
    x += room(i);
  }
  return xs;
}

export const STAGINGS = [
  {
    id: "photo",
    look: "graphite",
    poses: [{ action: "idle" }],
    camera: { up: 5, side: 0, fov: 28 },
    places: (sizes) => {
      // one arc: nobody hides anybody, whatever the sizes
      const xs = row(sizes, 8);
      return sizes.map((_, i) => ({ x: xs[i], y: 0, z: -Math.abs(xs[i]) * 0.3, turn: -xs[i] * 0.0022 }));
    },
  },
  {
    id: "entrance",
    look: "night",
    poses: [{ action: "run" }, { action: "run_weapon" }, { action: "idle" }],
    camera: { up: 3, side: 12, fov: 36 },
    places: (sizes) => {
      const xs = row(sizes, 10);
      return sizes.map((_, i) => ({ x: xs[i], y: 0, z: -Math.ceil(i / 2) * 30, turn: 0 }));
    },
  },
  {
    id: "battle",
    look: "ember",
    poses: [{ action: "stand" }, { action: "idle" }],
    camera: { up: 4, side: -14, fov: 32 },
    places: (sizes) => {
      const xs = row(sizes, 8);
      return sizes.map((_, i) => ({ x: xs[i], y: 0, z: i % 2 ? -26 : -Math.abs(xs[i]) * 0.12, turn: xs[i] * 0.004 }));
    },
  },
  {
    id: "attack",
    look: "gold",
    poses: [{ action: "jump", at: 0.3 }, { action: "quick_melee", at: 0.2 }, { action: "idle" }],
    camera: { up: 7, side: 18, fov: 34 },
    places: (sizes) => {
      const xs = row(sizes, 16);
      return sizes.map((_, i) => ({ x: xs[i], y: 0, z: (i % 2 ? -1 : 0) * 30, turn: 0.25 }));
    },
  },
] as const satisfies readonly Staging[];
export type StagingId = (typeof STAGINGS)[number]["id"];
export const stagingOf = (id: string): Staging => STAGINGS.find((s) => s.id === id) ?? STAGINGS[0];
