import { useEffect, useImperativeHandle, useRef, useState, type Ref } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { HEROES } from "../../lib/heroes";
import type { PreviewAnimationChoice } from "../skins/scene/actions";
import { createActor, textureLimit, type Actor } from "../skins/scene/actor";
import type { PreviewAnimation } from "../skins/scene/clip";
import { fetchModel } from "../skins/scene/modelSource";
import { stagingOf, type PoseWish, type StagingId } from "../skins/scene/stagings";
import { createTeam, type Team } from "../skins/scene/team";
import { styleTints, type StyleId } from "../party/style";
import { tintOf, type Tint } from "../skins/render/recolor";

/** One place of the team. The list may come from this computer or, later, from friends. */
export type SceneHero = {
  id: string;
  /** Display name, as in `HEROES`. */
  hero: string;
  /** The skin: the file in the addons folder and the folder name it uses for the hero. Null: the game's own look. */
  skin: { file: string; code: string } | null;
  /** Instead of the pose of the staging. */
  pose?: PoseWish;
  title: string;
  note?: string;
  /** Drawn in place of what this computer has for the skin. */
  look?: { tints: Record<string, Tint>; hidden: string[]; style?: StyleId | null };
};

export type TeamSceneHandle = {
  shot(): Promise<Blob | null>;
  film: Team["film"];
  reset(): void;
  /** The colours a hero with a `look` is drawn with, by texture. Null: the hero is not on the scene yet. */
  colors(id: string): Record<string, Tint> | null;
};

type Props = {
  members: SceneHero[];
  staging: StagingId;
  playing: boolean;
  labels: boolean;
  selected: string | null;
  onSelect: (id: string | null) => void;
  onOpen: (id: string) => void;
  /** Told whenever the last hero has arrived or a new one is awaited. */
  onBusy?: (busy: boolean) => void;
  ref?: Ref<TeamSceneHandle>;
};

const codesOf = (m: SceneHero) => {
  const own = HEROES.find((h) => h.name === m.hero)?.codes ?? [];
  return { hero: own[0] ?? m.hero, codes: m.skin ? [m.skin.code, ...own] : own };
};
const modelKey = (m: SceneHero) => `${m.hero}|${m.skin?.file ?? ""}`;
const poseKey = (m: SceneHero, staging: StagingId) => `${staging}|${m.pose ? `${m.pose.action}@${m.pose.at ?? ""}` : ""}`;

/** The actions of a hero; only movements are posed with, so the abilities need no names. */
const actionLists = new Map<string, Promise<PreviewAnimationChoice[]>>();
function actionsOf(hero: string) {
  let list = actionLists.get(hero);
  if (!list) {
    list = call<PreviewAnimationChoice[]>("hero_animations", { hero, abilityNames: [] }).then(
      (r) => r ?? [],
      () => {
        actionLists.delete(hero);
        return [];
      },
    );
    actionLists.set(hero, list);
  }
  return list;
}

/** Puts the hero into the first pose of the staging it has the movement for. */
async function poseActor(actor: Actor, m: SceneHero, staging: StagingId) {
  const { hero, codes } = codesOf(m);
  const wishes: readonly PoseWish[] = m.pose ? [m.pose, ...stagingOf(staging).poses] : stagingOf(staging).poses;
  const list = await actionsOf(hero);
  for (const wish of wishes) {
    const choice = list.find((c) => c.id === wish.action);
    if (!choice) continue;
    try {
      const tracks = await call<PreviewAnimation>("hero_animation", { hero, codes, addon: m.skin?.file ?? null, clipPaths: choice.clips });
      if (tracks) return actor.pose(tracks, wish.at);
    } catch (e) {
      console.error("hero animation", e);
    }
  }
  actor.pose(null);
}

const lookTints = (actor: Actor, look: NonNullable<SceneHero["look"]>): Record<string, Tint> => ({ ...look.tints, ...styleTints(actor.hues, look.style) });
function dress(actor: Actor, look: NonNullable<SceneHero["look"]>) {
  actor.hide(new Set(look.hidden));
  actor.tint(lookTints(actor, look));
}

/** The model with the parts hidden and the colours this computer has for the skin. */
async function loadActor(m: SceneHero, team: Team, heroes: number) {
  const { hero, codes } = codesOf(m);
  const addon = m.skin?.file ?? null;
  // the loader may keep views into the buffer, and the cached one is handed out again
  const buf = (await fetchModel(hero, codes, addon)).slice(0);
  const actor = await createActor(buf, team.renderer, textureLimit(heroes));
  if (m.look) {
    dress(actor, m.look);
    return actor;
  }
  const hidden = await call<{ material: string; hidden: boolean }[]>("hidden_parts", { hero, codes, addon }).catch(() => []);
  const off = new Set((hidden ?? []).filter((p) => p.hidden).map((p) => p.material));
  if (off.size) actor.hide(off);
  if (actor.textures.length) {
    const kept = await call<(Tint & { texture: string })[]>("recolor_state", { addon, textures: actor.textures }).catch(() => []);
    if (kept?.length) actor.tint(Object.fromEntries(kept.map((p) => [p.texture, tintOf(p)])));
  }
  return actor;
}

type Progress = { done: number; total: number; now: string | null; failed: string[] };

/** One to six heroes standing together. Models arrive one after another, and everything is freed on leaving. */
export default function TeamScene({ members, staging, playing, labels, selected, onSelect, onOpen, onBusy, ref }: Props) {
  const { t } = useTranslation();
  const host = useRef<HTMLDivElement>(null);
  const team = useRef<Team | null>(null);
  /** The graphics card dropped the scene: it is made again. */
  const [generation, setGeneration] = useState(0);
  const [error, setError] = useState(false);
  const [progress, setProgress] = useState<Progress>({ done: 0, total: 0, now: null, failed: [] });
  const wanted = useRef({ members, staging });
  wanted.current = { members, staging };
  const loaded = useRef(new Map<string, { model: string; pose: string }>());
  const failed = useRef(new Set<string>());
  const running = useRef(false);

  const report = (now: string | null) => {
    const list = wanted.current.members;
    setProgress({
      done: list.filter((m) => loaded.current.get(m.id)?.model === modelKey(m)).length,
      total: list.length,
      now,
      failed: list.filter((m) => failed.current.has(modelKey(m))).map((m) => m.title),
    });
  };

  // one hero at a time: whatever changed meanwhile is seen when the next one is chosen
  const work = async () => {
    if (running.current) return;
    running.current = true;
    try {
      for (;;) {
        const at = team.current;
        if (!at) break;
        const { members: list, staging: set } = wanted.current;
        const next = list.find((m) => {
          if (failed.current.has(modelKey(m))) return false;
          const have = loaded.current.get(m.id);
          return have?.model !== modelKey(m) || have.pose !== poseKey(m, set);
        });
        if (!next) break;
        const model = modelKey(next);
        const fresh = loaded.current.get(next.id)?.model !== model;
        if (fresh) report(next.title);
        let actor: Actor | undefined;
        try {
          actor = fresh ? await loadActor(next, at, list.length) : at.actor(next.id);
          if (actor) await poseActor(actor, next, set);
          if (actor && fresh) await at.prepare(actor);
        } catch (e) {
          console.error("team hero", next.hero, e);
          if (fresh) actor?.dispose();
          if (team.current === at) failed.current.add(model);
          continue;
        }
        // the scene or the place may be gone, or wear something else by now
        const still = wanted.current.members.find((m) => m.id === next.id);
        if (team.current !== at || !still || modelKey(still) !== model) {
          if (fresh) actor?.dispose();
          continue;
        }
        if (actor && fresh) {
          if (still.look) dress(actor, still.look);
          at.put(next.id, actor);
        }
        loaded.current.set(next.id, { model, pose: poseKey(next, set) });
        at.arrange(stagingOf(wanted.current.staging), false);
        report(null);
      }
    } finally {
      running.current = false;
      if (team.current) report(null);
    }
  };

  useEffect(() => {
    if (!host.current) return;
    let made: Team;
    try {
      made = createTeam(host.current, () => setGeneration((n) => n + 1));
    } catch (e) {
      console.error("team scene", e);
      setError(true);
      return;
    }
    team.current = made;
    return () => {
      team.current = null;
      loaded.current.clear();
      made.dispose();
    };
  }, [generation]);

  const listKey = JSON.stringify(members);
  useEffect(() => {
    const at = team.current;
    if (!at) return;
    at.members(members.map((m) => ({ id: m.id, label: { title: m.title, note: m.note } })));
    for (const id of [...loaded.current.keys()]) if (!members.some((m) => m.id === id)) loaded.current.delete(id);
    for (const m of members) {
      const actor = loaded.current.get(m.id)?.model === modelKey(m) ? at.actor(m.id) : undefined;
      if (actor && m.look) dress(actor, m.look);
    }
    at.arrange(stagingOf(wanted.current.staging), false);
    report(null);
    void work();
  }, [listKey, generation]);
  useEffect(() => {
    const at = team.current;
    if (!at) return;
    const set = stagingOf(staging);
    at.look(set.look);
    at.arrange(set, true);
    void work();
  }, [staging, generation]);
  useEffect(() => team.current?.play(playing), [playing, generation]);
  useEffect(() => team.current?.labels(labels), [labels, generation]);
  useEffect(() => team.current?.select(selected), [selected, listKey, generation]);

  const busy = progress.done + progress.failed.length < progress.total;
  useEffect(() => onBusy?.(busy), [busy]);

  useImperativeHandle(
    ref,
    () => ({
      shot: async () => (await team.current?.shot()) ?? null,
      film: (seconds) => team.current!.film(seconds),
      reset: () => team.current?.reset(),
      colors: (id) => {
        const m = wanted.current.members.find((x) => x.id === id);
        const actor = m?.look && loaded.current.get(id)?.model === modelKey(m) ? team.current?.actor(id) : undefined;
        return actor && m?.look ? lookTints(actor, m.look) : null;
      },
    }),
    [],
  );

  // a press that did not move the camera picks a hero
  const press = useRef<{ x: number; y: number } | null>(null);

  if (error) return <p className="note wd-scene-error">{t("skins.err.generic")}</p>;
  return (
    <div className="wd-scene">
      <div
        ref={host}
        className="wd-canvas"
        onPointerDown={(e) => (press.current = e.button === 0 ? { x: e.clientX, y: e.clientY } : null)}
        onPointerUp={(e) => {
          const from = press.current;
          press.current = null;
          if (from && Math.hypot(e.clientX - from.x, e.clientY - from.y) < 5) onSelect(team.current?.at(e.clientX, e.clientY) ?? null);
        }}
        onDoubleClick={(e) => {
          const id = team.current?.at(e.clientX, e.clientY);
          if (id) onOpen(id);
        }}
      />
      {busy && (
        <div className="wd-progress" role="status">
          <span>{t("wardrobe.loading", { done: progress.done, total: progress.total })}{progress.now ? ` · ${progress.now}` : ""}</span>
          <progress max={progress.total} value={progress.done} />
        </div>
      )}
      {!busy && progress.failed.length > 0 && (
        <div className="wd-progress" role="status">
          <span>{t("wardrobe.failed", { names: progress.failed.join(", ") })}</span>
          <button
            type="button"
            className="btn btn-sm"
            onClick={() => {
              failed.current.clear();
              report(null);
              void work();
            }}
          >
            {t("wardrobe.retry")}
          </button>
        </div>
      )}
    </div>
  );
}
