// node --test src/features/city/crop.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { deal, MIDDLE, part } from "./crop.ts";

test("the picture covers the poster and stays inside", () => {
  assert.deepEqual(part({ width: 100, height: 200 }, { width: 400, height: 200 }, MIDDLE), { x: 150, y: 0, w: 100, h: 200 });
  const p = part({ width: 100, height: 100 }, { width: 300, height: 200 }, { zoom: 2, x: 1, y: 1 });
  assert.deepEqual([p.x + p.w, p.y + p.h, p.w], [300, 200, 100]);
});

test("all pictures are used and shapes are matched", () => {
  const wide = { width: 200, height: 100 };
  const tall = { width: 100, height: 200 };
  assert.deepEqual(deal([tall, wide, tall], [wide, tall]), [1, 0, 1]);
  assert.deepEqual(new Set(deal(Array(5).fill(tall), [wide, tall, wide])).size, 3);
});
