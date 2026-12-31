import assert from "node:assert/strict";
import test from "node:test";
import { fromCode, toCode } from "./cfgcode.ts";

test("a config survives the trip as a code, junk is refused", () => {
  const cfg = "fps_max 240\n// прицел\nvolume 0.5\n";
  assert.equal(fromCode(` ${toCode(cfg)} `), cfg);
  assert.equal(fromCode("kaecfg1:???"), null);
  assert.equal(fromCode("fps_max 240"), null);
});
