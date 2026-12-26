// node --test src/features/album/model.test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { byHero, keepsReturn, lineup, newest, parseAlbums, progress, switchPlan } from "./model.ts";

const file = readFileSync(new URL("../../../content/worlds.json", import.meta.url), "utf8");
const heroesFile = readFileSync(new URL("../../lib/heroes.ts", import.meta.url), "utf8");

const world = {
  id: "tf2",
  name: { ru: "TF2", en: "TF2" },
  skins: [
    { mod: "1", hero: "Abrams", as: "Heavy" },
    { mod: "2", hero: "Abrams", as: "Medic" },
    { mod: "3", hero: "Bebop", as: "Demoman" },
  ],
};

test("the shipped file is read whole", () => {
  const raw = JSON.parse(file);
  const albums = parseAlbums(file);
  assert.equal(albums.version, raw.version);
  assert.ok(albums.worlds.length >= 8);
  // nothing was dropped as broken or repeated
  assert.deepEqual(albums.worlds.map((w) => w.skins.length), raw.worlds.map((w) => w.skins.length));
  const known = new Set([...heroesFile.matchAll(/name: "([^"]+)"/g)].map((m) => m[1]));
  for (const w of albums.worlds) for (const s of w.skins) assert.ok(known.has(s.hero), `${w.id}: unknown hero ${s.hero}`);
});

test("a damaged file gives nothing, and the shipped copy stays", () => {
  for (const bad of ["", "{", "[]", "null", '{"format":2,"version":1,"worlds":[]}', '{"format":1,"version":1,"worlds":"x"}', '{"format":1,"version":1,"worlds":[{"id":"a"}]}']) {
    assert.equal(parseAlbums(bad), null, bad);
  }
  const shipped = parseAlbums(file);
  assert.equal(newest(shipped, "<html>"), shipped);
  assert.equal(newest(shipped, file), shipped);
  const later = JSON.stringify({ format: 1, version: shipped.version + 1, worlds: [world] });
  assert.equal(newest(shipped, later).worlds.length, 1);
});

test("broken entries are dropped one by one", () => {
  const albums = parseAlbums({
    format: 1,
    version: 3,
    worlds: [
      { ...world, skins: [...world.skins, null, { mod: "x", hero: "Haze" }, { mod: 4 }, { mod: "1", hero: "Haze" }] },
      { ...world, name: { ru: "повтор" } },
      { id: "Bad Id", name: { en: "x" }, skins: world.skins },
    ],
  });
  assert.equal(albums.worlds.length, 1);
  assert.deepEqual(albums.worlds[0].skins, world.skins);
});

test("progress counts heroes, not skins", () => {
  assert.deepEqual(progress(world, new Set()), { have: 0, total: 2 });
  assert.deepEqual(progress(world, new Set(["1", "2"])), { have: 1, total: 2 });
  assert.deepEqual(progress(world, new Set(["2", "3", "99"])), { have: 2, total: 2 });
});

test("one skin a hero: the choice, then what is installed, then the first", () => {
  const mods = (m) => [...m.values()].map((s) => s.mod);
  assert.deepEqual(mods(lineup(world, new Set())), ["1", "3"]);
  assert.deepEqual(mods(lineup(world, new Set(["2"]))), ["2", "3"]);
  assert.deepEqual(mods(lineup(world, new Set(["2"]), { Abrams: "1" })), ["1", "3"]);
  assert.deepEqual(mods(lineup(world, new Set(), { Abrams: "", Bebop: "77" })), ["3"]);
  for (const w of parseAlbums(file).worlds) {
    const chosen = lineup(w, new Set(w.skins.map((s) => s.mod)));
    assert.equal(chosen.size, byHero(w).size);
    assert.equal(new Set([...chosen.values()].map((s) => s.mod)).size, chosen.size);
  }
});

test("switching: other skins go off, the chosen ones go on or are downloaded", () => {
  const p = (key, rid, enabled) => ({ key, rid, enabled });
  const present = new Map([
    ["Abrams", [p("a", "900", true), p("b", "1", false)]],
    ["Bebop", [p("c", "901", false)]],
    ["Haze", [p("d", "902", true)]],
  ]);
  const plan = switchPlan(lineup(world, new Set(["1"])), present, new Set(["1"]), new Set());
  assert.deepEqual(plan.off.map((x) => x.skin.key), ["a"]);
  assert.deepEqual(plan.on.map((x) => x.key), ["b"]);
  assert.deepEqual(plan.download.map((s) => s.mod), ["3"]);
  assert.deepEqual(switchPlan(lineup(world, new Set()), new Map(), new Set(), new Set(["3"])).waiting.map((s) => s.mod), ["3"]);
});

test("a second lineup in a row does not replace the set to come back to", () => {
  const before = { build: 7, active: null };
  assert.equal(keepsReturn(before, [{ id: 7, active: false }, { id: 8, active: false }]), true);
  assert.equal(keepsReturn({ build: 7, active: 8 }, [{ id: 7, active: false }, { id: 8, active: true }]), true);
  // the player put on another build since, or deleted the kept one
  assert.equal(keepsReturn(before, [{ id: 7, active: false }, { id: 8, active: true }]), false);
  assert.equal(keepsReturn(before, [{ id: 8, active: false }]), false);
  assert.equal(keepsReturn(null, []), false);
});
