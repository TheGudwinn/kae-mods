import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { HEROES } from "../../lib/heroes";
import type { Skin } from "../../lib/heroSkins";
import { MAINS, mainHeroes, toggleMain } from "../../lib/mains";
import { still } from "../../lib/motion";
import { useHeroPortraits } from "../../lib/portraits";
import { stored } from "../../lib/stored";
import { saveCapture, videoType } from "../skins/viewerConfig";
import { STAGINGS, type StagingId } from "../skins/scene/stagings";
import TeamScene, { type SceneHero, type TeamSceneHandle } from "./TeamScene";
import "./wardrobe.css";

const SIX = 6;
/** Seconds a short clip lasts. */
const CLIP = 6;

/** The heroes on the scene. Null: nothing chosen yet, so the wardrobe puts some there itself. */
const team = stored<string[] | null>("kae.wardrobeTeam", null, (v): v is string[] | null => v === null || (Array.isArray(v) && v.length <= SIX && v.every((x) => typeof x === "string")));
const stage = stored<StagingId>("kae.wardrobeStaging", "photo", (v): v is StagingId => STAGINGS.some((s) => s.id === v));

type Props = {
  byHero: Map<string, Skin[]>;
  onToggle: (s: Skin) => void;
  /** Opens the usual view of a hero. */
  onOpen: (hero: string) => void;
};

const wornBy = (skins: Skin[]) => [...skins].sort((a, b) => a.slot - b.slot).find((s) => s.enabled) ?? null;

export default function Wardrobe({ byHero, onToggle, onOpen }: Props) {
  const { t } = useTranslation();
  const portrait = useHeroPortraits();
  const mains = mainHeroes.use();
  const chosen = team.use();
  const staging = stage.use();
  const scene = useRef<TeamSceneHandle>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [playing, setPlaying] = useState(() => !still());
  const [labels, setLabels] = useState(true);
  const [busy, setBusy] = useState(false);
  const [filming, setFilming] = useState(false);
  const [note, setNote] = useState("");

  const skinsOf = (name: string) => byHero.get(name) ?? [];
  // the main heroes first, then those who wear a skin, then those who have one
  const rank = (name: string) => (mains.includes(name) ? mains.indexOf(name) : wornBy(skinsOf(name)) ? MAINS : skinsOf(name).length ? MAINS + 1 : MAINS + 2);
  const ranked = HEROES.map((h) => h.name).sort((a, b) => rank(a) - rank(b));
  const six = (chosen ?? ranked.slice(0, SIX)).filter((n) => ranked.includes(n)).sort((a, b) => rank(a) - rank(b));

  const members: SceneHero[] = six.map((name) => {
    const worn = wornBy(skinsOf(name));
    return { id: name, hero: name, skin: worn ? { file: worn.file, code: worn.code } : null, title: name, note: worn?.title ?? t("skins.default") };
  });
  const picked = selected && six.includes(selected) ? selected : null;

  const toggleSeat = (name: string) => team.set(six.includes(name) ? six.filter((x) => x !== name) : six.length < SIX ? [...six, name] : six);

  // switching mods goes one at a time: the next one starts when the lists show the one before
  const [queue, setQueue] = useState<{ key: string; enabled: boolean; hero: string }[]>([]);
  const sent = useRef<string | null>(null);
  useEffect(() => {
    const [head, ...rest] = queue;
    if (!head) return;
    const skin = skinsOf(head.hero).find((s) => s.key === head.key);
    const id = `${head.key}|${head.enabled}`;
    if (!skin || skin.enabled === head.enabled) {
      sent.current = null;
      setQueue(rest);
    } else if (sent.current !== id) {
      sent.current = id;
      onToggle(skin);
    }
  }, [queue, byHero]);
  // a switch that failed changes nothing in the lists: the buttons must not wait for it for good
  useEffect(() => {
    if (!queue.length) return;
    const id = window.setTimeout(() => {
      sent.current = null;
      setQueue([]);
    }, 8000);
    return () => window.clearTimeout(id);
  }, [queue]);
  /** Null: the game's own look. The other skins of the hero are switched off, or the game would not show this one. */
  const wear = (hero: string, next: Skin | null) => {
    const off = skinsOf(hero).filter((s) => s.enabled && s.key !== next?.key);
    sent.current = null;
    setQueue([...off.map((s) => ({ key: s.key, enabled: false, hero })), ...(next && !next.enabled ? [{ key: next.key, enabled: true, hero }] : [])]);
  };

  useEffect(() => {
    if (!note) return;
    const id = window.setTimeout(() => setNote(""), 2600);
    return () => window.clearTimeout(id);
  }, [note]);

  const shot = async () => {
    try {
      const blob = await scene.current?.shot();
      if (blob && (await saveCapture(blob, "wardrobe-" + staging, "png", t("skins.vw.saveShot")))) setNote(t("skins.vw.saved"));
    } catch {
      setNote(t("skins.vw.saveFailed"));
    }
  };
  const recorder = useRef<MediaRecorder | null>(null);
  const stopFilm = useRef<(() => void) | null>(null);
  const film = () => {
    if (stopFilm.current) return stopFilm.current();
    const type = videoType();
    if (!type || !scene.current) return setNote(t("skins.vw.noRecord"));
    const moved = playing;
    setPlaying(true);
    setSelected(null);
    const { stream, done, stop } = scene.current.film(CLIP);
    const chunks: Blob[] = [];
    const r = new MediaRecorder(stream, { mimeType: type, videoBitsPerSecond: 12_000_000 });
    r.ondataavailable = (e) => e.data.size > 0 && chunks.push(e.data);
    r.onstop = () => {
      stream.getTracks().forEach((x) => x.stop());
      // the page was left while the clip was running
      if (recorder.current !== r) return;
      recorder.current = null;
      saveCapture(new Blob(chunks, { type: "video/webm" }), "wardrobe-" + staging, "webm", t("skins.vw.saveVideo")).then(
        (ok) => ok && setNote(t("skins.vw.saved")),
        () => setNote(t("skins.vw.saveFailed")),
      );
    };
    recorder.current = r;
    stopFilm.current = stop;
    setFilming(true);
    r.start();
    void done.then(() => {
      stopFilm.current = null;
      setFilming(false);
      setPlaying(moved);
      if (r.state !== "inactive") r.stop();
    });
  };
  useEffect(
    () => () => {
      recorder.current = null;
      stopFilm.current?.();
    },
    [],
  );

  const open = picked ? skinsOf(picked) : [];
  const owned = HEROES.filter((h) => skinsOf(h.name).length > 0).length;
  const skinCount = new Set([...byHero.values()].flat().map((s) => s.key)).size;

  return (
    <div className="wd">
      <section className="block wd-stage">
        <div className="wd-bar">
          <div className="seg" role="radiogroup" aria-label={t("wardrobe.staging")}>
            {STAGINGS.map((s) => (
              <button key={s.id} type="button" className="seg-btn" role="radio" aria-checked={staging === s.id} disabled={filming} onClick={() => stage.set(s.id)}>
                {t(`wardrobe.stagings.${s.id}`)}
              </button>
            ))}
          </div>
          <div className="wd-tools">
            <label className="check">
              <input type="checkbox" checked={labels} onChange={(e) => setLabels(e.target.checked)} />
              <span>{t("wardrobe.labels")}</span>
            </label>
            <button type="button" className="btn-icon" aria-label={t(playing ? "skins.vw.pause" : "skins.vw.play")} title={t(playing ? "skins.vw.pause" : "skins.vw.play")} disabled={filming} onClick={() => setPlaying(!playing)}>
              <Icon name={playing ? "pause" : "play"} size={16} />
            </button>
            <button type="button" className="btn-icon" aria-label={t("wardrobe.resetCamera")} title={t("wardrobe.resetCamera")} disabled={filming} onClick={() => scene.current?.reset()}>
              <Icon name="refresh" size={16} />
            </button>
            <button type="button" className="btn btn-sm" disabled={busy || filming || !members.length} onClick={shot}>
              <Icon name="camera" size={16} /> {t("skins.vw.saveShot")}
            </button>
            <button type="button" className="btn btn-sm" disabled={busy || !members.length} onClick={film}>
              <Icon name="video" size={16} /> {filming ? t("skins.vw.stop") : t("wardrobe.clip")}
            </button>
          </div>
        </div>
        <div className="wd-view">
          <TeamScene ref={scene} members={members} staging={staging} playing={playing} labels={labels} selected={picked} onSelect={setSelected} onOpen={onOpen} onBusy={setBusy} />
          {!members.length && <p className="wd-empty">{t("wardrobe.empty")}</p>}
          {note && <span className="wd-note" role="status">{note}</span>}
        </div>
        {picked ? (
          <div className="wd-pick">
            <b>{picked}</b>
            <div className="wd-chips" role="group" aria-label={t("wardrobe.wear")}>
              <button type="button" className="wd-chip" aria-pressed={!wornBy(open)} disabled={queue.length > 0} onClick={() => wear(picked, null)}>
                {t("skins.default")}
              </button>
              {open.map((s) => (
                <button key={s.key} type="button" className="wd-chip" aria-pressed={wornBy(open)?.key === s.key} disabled={queue.length > 0} onClick={() => wear(picked, s)}>
                  {s.thumb && <img src={s.thumb} alt="" loading="lazy" />}
                  <span>{s.title}</span>
                </button>
              ))}
            </div>
            <button type="button" className="btn btn-sm" onClick={() => onOpen(picked)}>
              {t("wardrobe.open")}
            </button>
            <button type="button" className="btn btn-sm" onClick={() => toggleSeat(picked)}>
              {t("wardrobe.remove")}
            </button>
          </div>
        ) : (
          <p className="note wd-hint">{t("wardrobe.hint")}</p>
        )}
      </section>

      <section className="wd-collection">
        <div className="wd-summary">
          <h2 className="block-title">{t("wardrobe.collection")}</h2>
          <p className="note">
            {t("wardrobe.summary", { owned, total: HEROES.length, skins: t("skins.count", { count: skinCount }) })} · {t("wardrobe.seats", { count: six.length, max: SIX })} · {t("wardrobe.mains", { count: mains.length, max: MAINS })}
          </p>
        </div>
        <ul className="wd-grid">
          {ranked.map((name) => {
            const skins = skinsOf(name);
            const worn = wornBy(skins);
            const seated = six.includes(name);
            const main = mains.includes(name);
            const pic = portrait(name);
            const full = !seated && six.length >= SIX;
            return (
              <li key={name} className={`wd-card ${seated ? "wd-card-on" : ""}`}>
                <button type="button" className="wd-card-open" onClick={() => onOpen(name)}>
                  {pic ? <img src={pic} alt="" loading="lazy" /> : <span className="wd-card-ph" aria-hidden="true">{name.slice(0, 1)}</span>}
                  <b>{name}</b>
                  <span>{worn ? worn.title : t("skins.default")}</span>
                  {skins.length > 0 && <span>{t("skins.count", { count: skins.length })}</span>}
                </button>
                <div className="wd-card-tools">
                  <button type="button" className={`btn-icon ${main ? "is-main" : ""}`} aria-pressed={main} disabled={!main && mains.length >= MAINS} aria-label={`${t("wardrobe.main")}: ${name}`} title={t(!main && mains.length >= MAINS ? "wardrobe.mainsFull" : "wardrobe.main")} onClick={() => toggleMain(name)}>
                    <Icon name="heart" size={16} />
                  </button>
                  <button type="button" className="btn-icon" aria-pressed={seated} disabled={full} aria-label={`${t("wardrobe.seat")}: ${name}`} title={t(full ? "wardrobe.seatsFull" : seated ? "wardrobe.remove" : "wardrobe.seat")} onClick={() => toggleSeat(name)}>
                    <Icon name={seated ? "check" : "plus"} size={16} />
                  </button>
                </div>
              </li>
            );
          })}
        </ul>
      </section>
    </div>
  );
}
