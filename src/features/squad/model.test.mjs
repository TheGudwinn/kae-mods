// node --test src/features/squad/model.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import { choices, fresh, inviteCode, known, plainLook, sealedFor, skinId, skinLook, takenIn, theirs } from "./model.ts";
import { squadLink } from "../community/link.ts";

const look = (hero, at = 1) => ({ at, look: { hero, name: hero } });
const squad = {
  id: "S", me: 1, members: [
    { id: 2, looks: [look("ghost", 5), look("haze", 6)], shown: "haze" },
    { id: 1, looks: [look("haze", 7)], shown: null },
    { id: 3, looks: [look("ghost", 8)], shown: "gone" },
  ],
};

test("one look per hero: mine, then the picked one, then the earliest", () => {
  const who = (picks) => Object.fromEntries(choices(squad, picks).map((c) => [c.hero, c.member.id]));
  assert.deepEqual(who({}), { ghost: 2, haze: 1 });
  assert.deepEqual(who({ "S:haze": 2, "S:ghost": 3 }), { ghost: 3, haze: 2 });
  assert.deepEqual(who({ "S:ghost": 99, "other:haze": 2 }), { ghost: 2, haze: 1 }, "one who left is not chosen");
  assert.deepEqual(theirs(squad, {}).map((c) => c.hero), ["ghost"]);
});

test("an answered look is new again only after it changes", () => {
  assert.equal(fresh(squad, {}, {}).length, 1);
  assert.equal(fresh(squad, {}, { "S:2:ghost": 5 }).length, 0);
  assert.equal(fresh(squad, {}, { "S:2:ghost": 4 }).length, 1);
  assert.equal(fresh(squad, { "S:ghost": 3 }, { "S:2:ghost": 5 }).length, 1, "another player's look is another look");
});

test("heroes go by one name and unknown ones are left out", () => {
  const k = known(squad, (c) => ({ ghost: "ghost", haze: "ghost2" })[c] ?? null);
  assert.deepEqual(k.members.map((m) => m.shown), ["ghost2", "ghost2", "ghost"]);
  assert.equal(known(squad, () => null).members[0].shown, null);
});

test("an invitation is a link of the site or its code", () => {
  assert.equal(inviteCode(" https://kaemods.cc/ru/squad/?code=mHoDaz35PUjm "), "mHoDaz35PUjm");
  assert.equal(inviteCode("mHoDaz35PUjm"), "mHoDaz35PUjm");
  for (const bad of ["", "https://kaemods.cc/ru/builds/?code=mHoDaz35PUjm", "https://kaemods.cc/ru/squad/?code=../x", "привет"]) assert.equal(inviteCode(bad), null, bad);
});

test("only a link to a squad opens one", () => {
  assert.equal(squadLink("kaemods://squad?id=WWWDtMjy"), "WWWDtMjy");
  assert.equal(squadLink("kaemods://squad/?id=a-b_c123"), "a-b_c123");
  for (const bad of ["kaemods://squad?id=", "kaemods://squad?id=../me", "kaemods://squad?id=a&x=1", "https://squad?id=a", "kaemods://install?id=1"]) assert.equal(squadLink(bad), null, bad);
});

test("a plain look keeps the skin and the sounds, and only the mods they need", () => {
  const from = {
    format: "kae-look", version: 1, name: "n", hero: "haze", mods: [{ id: "1", name: "effects" }, { id: "2", name: "skin" }, { id: "s3", name: "voice" }], skin: 1,
    colors: [{ texture: "a", hue: 1, saturation: 1, brightness: 1 }],
    abilities: [{ class: "a", tint: { hue: 1 }, over: 0 }, { class: "b", tint: { hue: 1 }, over: 0, sound: { mod: 2 } }, { class: "c", sound: "game" }],
  };
  const p = plainLook(from);
  assert.deepEqual(p.mods.map((m) => m.id), ["2", "s3"]);
  assert.equal(p.skin, 0);
  assert.deepEqual(p.colors, []);
  assert.deepEqual(p.abilities, [{ class: "b", sound: { mod: 1 } }, { class: "c", sound: "game" }]);
  assert.equal(skinId(p), "2");
  const bare = plainLook({ ...from, skin: undefined, abilities: [] });
  assert.deepEqual([bare.mods, bare.skin, skinId(bare)], [[], undefined, null]);
});

test("a skin alone becomes a look with a name that fits", () => {
  const l = skinLook("haze", "77", ` ${"\u{1F431}".repeat(80)} `);
  assert.equal([...l.name].length, 60);
  assert.equal(skinId(l), "77");
  assert.equal(skinLook("haze", "77", "  ").name, "77");
});

test("the badge counts only unopened parcels to the player", () => {
  const p = (to, state) => ({ to, state });
  assert.equal(sealedFor({ me: 1, parcels: [p(1, "sealed"), p(1, "opened"), p(2, "sealed")] }), 1);
  assert.equal(sealedFor({ me: 1 }), 0, "an older site sends none");
});

test("looks of parcels and of the week get one name of a hero, unknown heroes are left out", () => {
  const l = (hero) => ({ look: { hero } });
  const k = known({ ...squad, parcels: [l("ghost"), l("new")], week: { mine: { hero: "new" }, entries: [l("ghost")], past: [{ winners: [l("new")] }] } }, (c) => (c === "ghost" ? "ghost" : null));
  assert.equal(k.parcels.length, 1);
  assert.equal(k.week.mine, null);
  assert.deepEqual([k.week.entries.length, k.week.past[0].winners.length], [1, 0]);
  assert.equal("parcels" in known(squad, (c) => c), false);
});

test("a place of the shared album counts while its player and skin are there", () => {
  const heroes = new Map([["Haze", [{ mod: "7" }]], ["Ghost", [{ mod: "8" }]]]);
  const names = { haze: "Haze", ghost: "Ghost" };
  const of = (...taken) => [...takenIn(squad, { world: "w", taken }, heroes, (c) => names[c] ?? null).keys()];
  assert.deepEqual(of({ hero: "haze", member: 2, mod: "7" }, { hero: "ghost", member: 99, mod: "8" }), ["Haze"], "one who left");
  assert.deepEqual(of({ hero: "haze", member: 2, mod: "8" }, { hero: "x", member: 2, mod: "7" }), []);
});
