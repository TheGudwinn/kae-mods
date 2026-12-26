// node --test src/features/party/style.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { mainHue, styleTints } from "./style.ts";

const paint = (...parts) => parts.flatMap(([rgb, n]) => Array.from({ length: n }, () => [...rgb, 255]).flat());
const close = (a, b) => assert.ok(Math.abs(((a - b + 540) % 360) - 180) <= 10, `${a} is not near ${b}`);

test("the colour of the clothes is found, not the one of the face", () => {
  close(mainHue(paint([[40, 60, 200], 60], [[225, 170, 140], 100], [[120, 120, 120], 100])), 233);
  close(mainHue(paint([[200, 20, 25], 80], [[30, 200, 40], 20])), 0);
});

test("a grey texture has no colour to turn", () => {
  assert.equal(mainHue(paint([[90, 90, 90], 100], [[200, 201, 200], 50])), null);
  assert.equal(mainHue([]), null);
});

test("different colours come to the same one", () => {
  const t = styleTints({ a: 200, b: 30, c: null }, "blue");
  assert.deepEqual([t.a.hue, t.a.only, t.b.hue, t.c], [10, 200, -180, undefined]);
  assert.equal(styleTints({ a: 350 }, "red").a.hue, 10);
  // no colour at all works on every texture
  assert.equal(styleTints({ c: null }, "noir").c.saturation, 0);
  assert.deepEqual(styleTints({ a: 1 }, null), {});
});
