import assert from "node:assert/strict";
import test from "node:test";
import { leftovers } from "./cleanup.ts";

const mod = (id, remote_id, enabled, name) => ({ id, source: "gamebanana", remote_id, enabled, files: [{ name, size: 1 }] });

test("copies of one mod, mods fully taken over and switched off ones are found", () => {
  const mods = [mod(1, "7", false, "a.vpk.disabled"), mod(2, "7", true, "b.vpk"), mod(3, "8", true, "c.vpk"), mod(4, "9", false, "d.vpk.disabled"), mod(5, "10", true, "e.vpk")];
  const files = new Map([["a.vpk", 2], ["b.vpk", 2], ["c.vpk", 3], ["d.vpk", 1], ["e.vpk", 3]]);
  const pairs = [{ winner: "b.vpk", loser: "c.vpk", count: 2 }, { winner: "x.vpk", loser: "c.vpk", count: 1 }, { winner: "b.vpk", loser: "e.vpk", count: 1 }];
  const r = leftovers(mods, files, pairs);
  assert.deepEqual([r.copies.map((m) => m.id), r.hidden.map((m) => m.id), r.off.map((m) => m.id)], [[1], [3], [4]]);
});
