// The universe album: every hero of the game, dressed from one world.
import { lazy, Suspense, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Icon from "../../components/Icons";
import Leave from "../../components/Leave";
import { call, type AddonContent, type ForeignAddon, type InstalledMod, type Mod, type ModDetails, type ModFile, type Profile, type QueueRow } from "../../lib/api";
import { isInstallable, humanizeError } from "../../lib/format";
import type { ForeignGroup } from "../../lib/foreign";
import { HEROES } from "../../lib/heroes";
import { skinsByHero, type Skin as HeroSkin } from "../../lib/heroSkins";
import type { CachedMod } from "../../lib/modcache";
import { cover } from "../../lib/nsfw";
import { useHeroPortraits } from "../../lib/portraits";
import { useModInfo } from "../../lib/thumbs";
import { saveCapture } from "../skins/viewerConfig";
import Lineup, { type Plan } from "./Lineup";
import { byHero, lineup, progress, switchPlan, type Skin, type World } from "./model";
import { drawLineup } from "./picture";
import { openWorld, picks, returnPoint, useAlbums } from "./state";
import "./album.css";

const TryOn = lazy(() => import("../store/TryOn")); // brings the 3D engine
const NUMBERED = /pak\d+_dir/i;

type Props = {
  mods: InstalledMod[] | null;
  foreign: ForeignAddon[];
  groups: ForeignGroup[];
  known: Record<string, CachedMod | null>;
  contents: AddonContent[];
  queue: QueueRow[];
  /** Catalog numbers installed by any manager, and those on their way. */
  installedIds: ReadonlySet<string>;
  queuedIds: ReadonlySet<string>;
  onOpen: (mod: Mod) => void;
  /** Opens the catalog searching for this text (a hero name). */
  onFind: (text: string) => void;
  onBack: () => void;
  onChanged: () => void;
  onSay: (text: string, failed?: string[]) => void;
};

export default function Album(props: Props) {
  const { t, i18n } = useTranslation();
  const albums = useAlbums();
  const worldId = openWorld.use();
  const world = albums.worlds.find((w) => w.id === worldId);
  const name = (w: World) => (i18n.language.startsWith("ru") ? w.name.ru : w.name.en);
  // the list shows a few pictures of each world, the open world all of its own
  const info = useModInfo(world ? world.skins.map((s) => s.mod) : albums.worlds.flatMap((w) => [...byHero(w).values()].slice(0, 4).map((l) => l[0].mod)));

  if (!world)
    return (
      <div className="view alb">
        <header className="view-head alb-head">
          <div>
            <h1 className="view-title">{t("album.title")}</h1>
            <p className="view-sub">{t("album.subtitle")}</p>
          </div>
          <button type="button" className="btn-icon" onClick={props.onBack} aria-label={t("album.back")} title={t("album.back")}><Icon name="left" size={16} /></button>
        </header>
        <ul className="alb-worlds">
          {albums.worlds.map((w) => {
            const p = progress(w, props.installedIds);
            return (
              <li key={w.id}>
                <button type="button" className={`alb-world ${p.have === p.total ? "alb-full" : ""}`} onClick={() => openWorld.set(w.id)}>
                  <span className="alb-strip" aria-hidden="true">
                    {[...byHero(w).values()].slice(0, 4).map(([s]) => {
                      const m = info[s.mod];
                      return m?.thumbnail ? <img key={s.mod} className={cover(m)} src={m.thumbnail} alt="" loading="lazy" decoding="async" /> : <i key={s.mod} />;
                    })}
                  </span>
                  <b>{name(w)}</b>
                  <small>{t("album.progress", { have: p.have, total: p.total })}</small>
                  <span className="alb-bar" aria-hidden="true">
                    <i style={{ transform: `scaleX(${p.have / p.total})` }} />
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    );

  return <WorldPage key={world.id} {...props} world={world} title={name(world)} info={info} />;
}

function WorldPage({ world, title, info, ...props }: Props & { world: World; title: string; info: Record<string, CachedMod> }) {
  const { t } = useTranslation();
  const portrait = useHeroPortraits();
  const chosenByPlayer = picks.use()[world.id];
  const back = returnPoint.use();
  const heroes = useMemo(() => byHero(world), [world]);
  const chosen = lineup(world, props.installedIds, chosenByPlayer);
  const { have, total } = progress(world, props.installedIds);
  const full = have === total;
  const [hero, setHero] = useState<string | null>(null);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [trying, setTrying] = useState<{ skin: Skin; file: ModFile; name: string } | null>(null);
  const [busy, setBusy] = useState(false);

  const fail = (e: unknown) => props.onSay("", [humanizeError(t, e)]);
  const pick = (name: string, mod: string) => picks.set((all) => ({ ...all, [world.id]: { ...all[world.id], [name]: mod } }));

  function startLineup() {
    const present = skinsByHero(props.mods ?? [], props.groups, props.known, props.contents, t) as Map<string, HeroSkin[]>;
    // a chosen skin that does not replace the whole model is still found by its catalog number
    for (const [name, s] of chosen) {
      const list = present.get(name) ?? [];
      if (list.some((p) => p.rid === s.mod)) continue;
      const own = (props.mods ?? []).find((m) => m.remote_id === s.mod);
      const group = props.groups.find((g) => g.id === s.mod);
      const extra = own
        ? { key: `m${own.id}`, rid: s.mod, title: own.name, enabled: own.enabled, own: own.id, foreign: null }
        : group
          ? { key: `f${group.key}`, rid: s.mod, title: s.as, enabled: group.enabled > 0, own: null, foreign: group }
          : null;
      if (extra) present.set(name, [...list, { thumb: null, file: "", slot: 99, code: "", ...extra }]);
    }
    setPlan(switchPlan(chosen, present, props.installedIds, props.queuedIds));
  }

  const enabledFiles =
    (props.mods ?? []).filter((m) => m.enabled).reduce((n, m) => n + m.files.filter((f) => NUMBERED.test(f.name)).length, 0) +
    props.foreign.filter((f) => f.enabled && NUMBERED.test(f.name)).length;

  async function goBack() {
    if (!back) return;
    setBusy(true);
    try {
      // applying a build that is gone would switch every mod off
      if (!(await call<Profile[]>("list_profiles")).some((b) => b.id === back.build)) {
        returnPoint.set(null);
        return props.onSay("", [t("album.returnGone", { name: t("album.backupName") })]);
      }
      for (const r of props.queue) {
        if (back.queued.includes(r.remote_id) && ["queued", "downloading", "paused"].includes(r.state)) await call("cancel_download", { id: r.id });
      }
      await call("apply_profile", { id: back.build });
      await call("set_active_profile", { id: back.active });
      for (const id of back.local) await call("set_mod_enabled", { id, enabled: true }).catch(() => {});
      for (const g of props.groups.filter((x) => back.foreign.includes(x.key))) {
        await call("set_foreign_enabled", { files: g.files.map((f) => f.name), id: g.id, enabled: true }).catch(() => {});
      }
      returnPoint.set(null);
      props.onSay(t("album.restored"));
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
      props.onChanged();
    }
  }

  async function savePicture() {
    setBusy(true);
    try {
      const cells = [...heroes].flatMap(([name, list]) => {
        const s = list.find((x) => x.mod === chosenByPlayer?.[name] && props.installedIds.has(x.mod)) ?? list.find((x) => props.installedIds.has(x.mod));
        return s ? [{ image: info[s.mod]?.thumbnail ?? null, who: s.as, hero: name }] : [];
      });
      cells.sort((a, b) => a.hero.localeCompare(b.hero));
      const blob = await drawLineup(title, t("album.pictureSub", { count: cells.length }), cells);
      if (await saveCapture(blob, `kae-album-${world.id}`, "png", t("album.picture"))) props.onSay(t("album.pictureSaved"));
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  }

  /** The mod's page is asked for only when the player wants to see more of it. */
  async function details(s: Skin) {
    setBusy(true);
    try {
      return await call<ModDetails>("mod_details", { id: s.mod });
    } catch (e) {
      fail(e);
      return null;
    } finally {
      setBusy(false);
    }
  }
  async function preview(s: Skin) {
    const d = await details(s);
    if (!d) return;
    const files = d.files.filter((f) => isInstallable(f.name) && f.av_clean);
    if (!files.length) return props.onSay("", [t("album.skip.nofile", { who: s.as, hero: s.hero })]);
    setTrying({ skin: s, name: d.summary.name, file: files.reduce((a, b) => (b.size > a.size ? b : a)) });
  }
  async function card(s: Skin) {
    const d = await details(s);
    if (!d) return;
    setHero(null);
    props.onOpen(d.summary);
  }

  const list = hero ? (heroes.get(hero) ?? []) : [];

  return (
    <div className={`view alb ${full ? "alb-done" : ""}`}>
      <header className="view-head alb-head">
        <div>
          <h1 className="view-title">{title}</h1>
          <p className="view-sub">{t("album.progress", { have, total })}</p>
          <span className="alb-bar alb-bar-wide" aria-hidden="true">
            <i style={{ transform: `scaleX(${have / total})` }} />
          </span>
        </div>
        <div className="head-actions">
          <button type="button" className="btn" onClick={() => openWorld.set("")}>
            {t("album.allWorlds")}
          </button>
          {back && (
            <button type="button" className="btn" disabled={busy} onClick={() => void goBack()} title={t("album.returnHint")}>
              {t("album.return")}
            </button>
          )}
          <button type="button" className="btn btn-primary" disabled={busy || props.mods === null || chosen.size === 0} onClick={startLineup}>
            {t("album.putOn")}
          </button>
        </div>
      </header>

      {full && (
        <section className="alb-reward">
          <div>
            <b>{t("album.fullTitle")}</b>
            <span>{t("album.fullText", { count: total, name: title })}</span>
          </div>
          <button type="button" className="btn" disabled={busy} onClick={() => void savePicture()}>
            {t("album.savePicture")}
          </button>
        </section>
      )}

      <ul className="alb-grid">
        {HEROES.map((h) => {
          const skins = heroes.get(h.name);
          const face = portrait(h.name);
          if (!skins)
            return (
              <li key={h.name}>
                <button type="button" className="alb-slot alb-empty" onClick={() => props.onFind(h.name)} title={t("album.findFor", { name: h.name })}>
                  <span className="alb-pic">{face && <img src={face} alt="" loading="lazy" decoding="async" />}</span>
                  <b>{h.name}</b>
                  <small>{t("album.find")}</small>
                </button>
              </li>
            );
          const s = chosen.get(h.name);
          const m = s ? info[s.mod] : undefined;
          const state = !s ? "skipped" : props.installedIds.has(s.mod) ? "have" : props.queuedIds.has(s.mod) ? "coming" : "missing";
          return (
            <li key={h.name}>
              <button type="button" className={`alb-slot alb-${state}`} onClick={() => setHero(h.name)}>
                <span className="alb-pic">
                  {m?.thumbnail ? <img className={cover(m)} src={m.thumbnail} alt="" loading="lazy" decoding="async" /> : face && <img className="alb-face" src={face} alt="" />}
                  {state === "have" && (
                    <span className="alb-mark">
                      <Icon name="check" size={14} />
                    </span>
                  )}
                  {skins.length > 1 && <span className="alb-count">{t("album.options", { count: skins.length })}</span>}
                </span>
                <b>{s ? s.as : h.name}</b>
                <small>
                  {s ? `${h.name} · ` : ""}
                  {t(`album.state.${state}`)}
                </small>
              </button>
            </li>
          );
        })}
      </ul>

      {/* windows are drawn over the whole app, the rail and the top bar included */}
      <Leave top>
        {hero && (
          <>
            <div className="scrim scrim-top" />
            <div className="modal-wrap modal-wrap-top" onClick={() => setHero(null)}>
              <Dialog className="pick alb-pick" label={t("album.who", { name: hero })} onClose={() => setHero(null)}>
                <h2 className="pick-title">{t("album.who", { name: hero })}</h2>
                <ul className="alb-options alb-scroll">
                  {list.map((s) => {
                    const m = info[s.mod];
                    const on = chosen.get(hero)?.mod === s.mod;
                    return (
                      <li key={s.mod} className={on ? "alb-on" : ""}>
                        <button type="button" className="alb-choose" aria-pressed={on} onClick={() => pick(hero, s.mod)}>
                          <span className="alb-thumb">{m?.thumbnail && <img className={cover(m)} src={m.thumbnail} alt="" />}</span>
                          <span>
                            <b>{s.as}</b>
                            <small>{m?.name ?? `#${s.mod}`}</small>
                            <small>{props.installedIds.has(s.mod) ? t("album.state.have") : ""}</small>
                          </span>
                        </button>
                        <button type="button" className="btn btn-small" disabled={busy} onClick={() => void preview(s)}>
                          3D
                        </button>
                        <button type="button" className="btn btn-small" disabled={busy} onClick={() => void card(s)}>
                          {t("album.page")}
                        </button>
                      </li>
                    );
                  })}
                </ul>
                <div className="confirm-actions">
                  <button type="button" className="btn" aria-pressed={!chosen.has(hero)} onClick={() => (pick(hero, ""), setHero(null))}>
                    {t("album.leave")}
                  </button>
                  <button type="button" className="btn btn-primary" onClick={() => setHero(null)}>
                    {t("album.ok")}
                  </button>
                </div>
              </Dialog>
            </div>
          </>
        )}
      </Leave>
      <Leave top>
        {trying && (
          <Suspense fallback={null}>
            <TryOn
              modId={trying.skin.mod}
              name={trying.name}
              file={trying.file}
              onClose={() => setTrying(null)}
              onInstall={
                props.installedIds.has(trying.skin.mod) || props.queuedIds.has(trying.skin.mod)
                  ? undefined
                  : () => {
                      setTrying(null);
                      call("enqueue_install", { modId: trying.skin.mod, fileId: trying.file.id }).then(() => {
                        props.onSay(t("downloads.added", { name: trying.name }));
                        props.onChanged();
                      }, fail);
                    }
              }
            />
          </Suspense>
        )}
      </Leave>
      <Leave top>
        {plan && (
          <Lineup
            world={{ id: world.id, name: title }}
            plan={plan}
            enabledFiles={enabledFiles}
            mods={props.mods ?? []}
            groups={props.groups}
            onClose={() => setPlan(null)}
            onDone={(text, failed) => {
              setPlan(null);
              props.onSay(text, failed);
              props.onChanged();
            }}
          />
        )}
      </Leave>
    </div>
  );
}
