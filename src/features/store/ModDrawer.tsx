import { lazy, Suspense, useEffect, useRef, useState } from "react";
import Dialog from "../../components/Dialog";
import { useFlight } from "../../lib/flight";
import { useModal } from "../../lib/modal";
import { useTranslation } from "react-i18next";
import { call, type Mod, type ModDetails, type ModFile } from "../../lib/api";
import { openExternal } from "../../lib/open";
import StateMark from "../../components/StateMark";
import { compare } from "./compareList";
import { autoTranslate, useTranslated } from "../../lib/translate";
import type { GroupState } from "../../lib/foreign";
import Icon from "../../components/Icons";
import Gift from "../squad/Gift";
import { SoundPic, SoundVolume } from "./SoundPic";
import { cover } from "../../lib/nsfw";
import { favMods, toggleFavMod } from "../../lib/favs";
import { catName, fileExt, formatBytes, htmlToText, humanizeError, isInstallable } from "../../lib/format";

import { dressesHero } from "../../lib/dresses";
const TryOn = lazy(() => import("./TryOn")); // brings the 3D engine
/** Categories besides the heroes' own whose files may dress a hero. */

type Props = {
  mod: Mod;
  installed: boolean;
  /** Already waiting in the download queue (or downloading / installing). */
  queued: boolean;
  busy: boolean;
  /** Whether a mod with this catalog number is installed. */
  has: (id: string) => boolean;
  /** Shows another mod in this window. */
  onOpen: (mod: Mod) => void;
  onClose: () => void;
  /** `flagged`: the catalog's virus check did not pass or did not finish. */
  onInstall: (mod: Mod, fileId: string, flagged: boolean) => void;
  /** The mod is installed: what can be done with it from here. */
  manage?: { state: GroupState; onToggle: () => void; onUpdate?: () => void; onLibrary: () => void };
};

export default function ModDrawer({ mod, installed, queued, busy, has, onOpen, onClose, onInstall, manage }: Props) {
  const { t, i18n } = useTranslation();
  const [d, setD] = useState<ModDetails | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [shot, setShot] = useState(0); // screenshot shown in the header
  const [zoom, setZoom] = useState(false); // full-size viewer
  const [slow, setSlow] = useState(false); // details are taking long: offer a retry
  const [attempt, setAttempt] = useState(0);
  const [closing, setClosing] = useState(false);
  const [trying, setTrying] = useState<ModFile | null>(null);
  const close = () => {
    setClosing(true);
    window.setTimeout(onClose, 200);
  };

  useEffect(() => {
    let stale = false;
    setD(null);
    setError(null);
    setShot(0);
    setZoom(false);
    setSlow(false);
    const timer = window.setTimeout(() => setSlow(true), 10000);
    call<ModDetails>("mod_details", { id: mod.id }).then(
      (r) => !stale && setD(r),
      (e) => !stale && setError(humanizeError(t, e)),
    );
    return () => {
      stale = true;
      window.clearTimeout(timer);
    };
  }, [mod.id, t, attempt]);

  const shots = d?.images.length ? d.images : mod.thumbnail ? [mod.thumbnail] : [];
  const step = (by: number) => setShot((i) => (shots.length ? (i + by + shots.length) % shots.length : 0));

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!trying && shots.length > 1 && (e.key === "ArrowRight" || e.key === "ArrowLeft")) {
        step(e.key === "ArrowRight" ? 1 : -1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- step only depends on shots.length
  }, [shots.length, trying]);

  const box = useRef<HTMLElement>(null);
  const flown = useFlight(box, ".modal-shot");
  useModal(box, close);

  const rated = { nsfw: mod.nsfw || d?.summary.nsfw };
  const fav = favMods.use().some((m) => m.id === mod.id);
  const picks = compare.use();
  const tr = useTranslated(d?.description_html ? htmlToText(d.description_html) : "", i18n.language.startsWith("en") ? "en" : "ru");
  const desc = tr.text;
  const audio = d?.summary.audio ?? mod.audio;
  const image = shots[Math.min(shot, Math.max(0, shots.length - 1))] ?? null;
  const kind = d?.summary.category ?? mod.category;
  const dresses = !audio && dressesHero(kind);

  return (
    <>
      <div className={`scrim ${closing ? "is-closing" : ""}`} onClick={close} />
      <div className={`modal-wrap ${closing ? "is-closing" : ""}`} onClick={close}>
        <section ref={box} className={`modal ${flown ? "modal-flown" : ""}`} role="dialog" aria-modal="true" aria-label={mod.name} onClick={(e) => e.stopPropagation()}>
          <div className="modal-media">
            {image ? (
              <button type="button" className="modal-shot" onClick={() => setZoom(true)} aria-label={t("drawer.openShot")} title={t("drawer.openShot")}>
                <img className={cover(rated)} src={image} alt="" decoding="async" />
              </button>
            ) : audio ? (
              <>
                <SoundPic mod={mod} url={audio} count={56} className="modal-shot" />
                <SoundVolume />
              </>
            ) : (
              <div className="modal-shot modal-shot-empty" aria-hidden="true">
                {mod.name.slice(0, 1)}
              </div>
            )}
            {shots.length > 1 && (
              <div className="shots" role="list" aria-label={t("drawer.screens", { count: shots.length })}>
                {shots.map((u, i) => (
                  <button key={u} type="button" role="listitem" className={`shot ${i === shot ? "shot-on" : ""}`} aria-label={`${t("drawer.screen")} ${i + 1}`} onClick={() => setShot(i)}>
                    <img className={cover(rated)} src={u} alt="" loading="lazy" decoding="async" />
                  </button>
                ))}
              </div>
            )}
          </div>

          <div className="modal-info">
            <header className="modal-head">
              <h2>{mod.name}</h2>
              {/^s?\d+$/.test(mod.id) && (
                <button type="button" className={`btn-icon fav-btn ${fav ? "is-fav" : ""}`} aria-pressed={fav} aria-label={t(fav ? "catalog.unfav" : "catalog.fav")} title={t(fav ? "catalog.unfav" : "catalog.fav")} onClick={() => toggleFavMod(d?.summary ?? mod)}>
                  <Icon name="star" size={18} />
                </button>
              )}
              {!audio && /^\d+$/.test(mod.id) && (
                <button type="button" className="btn btn-sm" aria-pressed={picks.list.some((x) => x.id === mod.id)} onClick={() => compare.toggle(d?.summary ?? mod)}>
<Icon name="layers" size={14} /> {t(picks.list.some((x) => x.id === mod.id) ? "compare.added" : "compare.start")}
</button>
              )}
              {/^s?\d+$/.test(mod.id) && <Gift id={mod.id} name={mod.name} />}
              <button className="btn-icon modal-close" onClick={close} autoFocus aria-label={t("drawer.close")} title={t("drawer.close")}>
                <Icon name="close" size={18} />
              </button>
            </header>
            <div className="chips">
              {[mod.author, mod.category && catName(t, mod.category), mod.version && `v${mod.version}`].filter(Boolean).map((c) => (
                <span key={String(c)} className="chip">
                  {c}
                </span>
              ))}
              {d?.downloads != null && <span className="chip stat">{t("drawer.downloads", { count: d.downloads })}</span>}
            </div>
            {manage && (
              <div className="manage">
                <StateMark state={manage.state} label={mod.name} hint={manage.state === "on" ? t("home.disable") : t("home.enable")} disabled={busy} onClick={manage.onToggle} />
                <b>{manage.state === "off" ? t("library.disabled") : t("library.enabled")}</b>
                {manage.onUpdate && (
                  <button className="btn btn-primary" disabled={busy} onClick={manage.onUpdate}>
                    {t("library.update")}
                  </button>
                )}
                <button className="btn" onClick={manage.onLibrary}>
                  {t("drawer.toLibrary")}
                </button>
              </div>
            )}
            {tr.foreign && (
              <div className="tr-bar">
                <button type="button" className="btn btn-sm" aria-pressed={tr.on} onClick={() => autoTranslate.set(!tr.on)}>
                  {t(tr.on ? "translate.original" : "translate.do")}
                </button>
                {tr.on && <span className="note" role="status">{t(`translate.${tr.state}`)}</span>}
              </div>
            )}
            {desc && <p className="desc">{desc}</p>}
            <button type="button" className="btn btn-sm open-page" onClick={() => void openExternal(mod.page_url)}>
              {t("drawer.openPage")}
              <Icon name="external" size={13} />
            </button>

            {!!d?.needs?.length && (
              <>
                <h3 className="modal-label">{t("drawer.needs")}</h3>
                <ul className="files">
                  {d.needs.map((n) => (
                    <li className="file" key={n.id}>
                      <div className="file-info">
                        <div className="file-name">{n.name}</div>
                        <div className="file-sub">{t(has(n.id) ? "drawer.needsHave" : "drawer.needsMissing")}</div>
                      </div>
                      <div className="file-act">
                        <button type="button" className="btn" onClick={() => call<ModDetails>("mod_details", { id: n.id }).then((r) => onOpen(r.summary), (e) => setError(humanizeError(t, e)))}>
                          {t("drawer.needsOpen")}
                        </button>
                      </div>
                    </li>
                  ))}
                </ul>
              </>
            )}
            <h3 className="modal-label">{t("drawer.files")}</h3>
            {error && <p className="note note-warn">{error}</p>}
            {!d && !error && <div className="files-skeleton" aria-hidden="true" />}
            {!d && !error && slow && (
              <p className="note note-warn">
                {t("drawer.slow")}{" "}
                <button className="link" onClick={() => setAttempt((n) => n + 1)}>
                  {t("drawer.retry")}
                </button>
              </p>
            )}
            {error && (
              <button className="btn btn-sm" onClick={() => setAttempt((n) => n + 1)}>
                {t("drawer.retry")}
              </button>
            )}
            {d && d.files.length === 0 && <p className="note">{t("drawer.noFiles")}</p>}
            <ul className="files">
              {[...(d?.files ?? [])].sort((a, b) => Number(b.av_clean) - Number(a.av_clean)).map((f) => {
                const ok = isInstallable(f.name);
                return (
                  <li className="file" key={f.id}>
                    <div className="file-info">
                      <div className="file-name">{f.name}</div>
                      <div className="file-sub">
                        {formatBytes(f.size)}
                        {!f.av_clean && (
                          <>
                            {" · "}
                            <span className="av-warn">{t("drawer.av")}</span>
                          </>
                        )}
                      </div>
                      {!ok && <div className="file-sub">{t("drawer.unsupported", { ext: fileExt(f.name) || "?" })}</div>}
                    </div>
                    <div className="file-act">
                    {dresses && ok && f.av_clean && (
                      <button type="button" className="btn" title={t("tryOn.hint")} onClick={() => setTrying(f)}>
                        {t("tryOn.open")}
                      </button>
                    )}
                    {!manage && <button className={`btn ${queued ? "btn-wait" : installed || !f.av_clean ? "" : "btn-primary"}`} disabled={!ok || installed || queued || busy} onClick={() => onInstall(mod, f.id, !f.av_clean)}>
                      {installed ? t("drawer.installed") : queued ? t("drawer.queued") : t("drawer.install")}
                    </button>}
                    </div>
                  </li>
                );
              })}
            </ul>
          </div>
        </section>
      </div>
      {trying && (
        <Suspense fallback={null}>
          <TryOn
            modId={mod.id}
            name={mod.name}
            file={trying}
            onClose={() => setTrying(null)}
            onInstall={
              manage || installed || queued || busy
                ? undefined
                : () => {
                    setTrying(null);
                    onInstall(mod, trying.id, !trying.av_clean);
                  }
            }
          />
        </Suspense>
      )}
      {zoom && image && (
        <Dialog className="lightbox" label={mod.name} onClose={() => setZoom(false)} onClick={() => setZoom(false)}>
          <img src={image} alt="" onClick={(e) => e.stopPropagation()} />
          {shots.length > 1 && (
            <>
              <button
                className="lb-nav lb-prev"
                aria-label={t("drawer.prev")}
                onClick={(e) => {
                  e.stopPropagation();
                  step(-1);
                }}
              >
                <Icon name="left" size={26} />
              </button>
              <button
                className="lb-nav lb-next"
                aria-label={t("drawer.next")}
                onClick={(e) => {
                  e.stopPropagation();
                  step(1);
                }}
              >
                <Icon name="right" size={26} />
              </button>
              <span className="lb-count">
                {Math.min(shot, shots.length - 1) + 1} / {shots.length}
              </span>
            </>
          )}
          <button className="btn-icon lb-close" onClick={() => setZoom(false)} aria-label={t("drawer.close")}>
            <Icon name="close" size={18} />
          </button>
        </Dialog>
      )}
    </>
  );
}
