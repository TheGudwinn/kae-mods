import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Icon from "../../components/Icons";
import Range from "../../components/Range";
import Select from "../../components/Select";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import type { Hero } from "../../lib/heroes";
import { stopSound, toggleSound } from "../../lib/sound";
import HeroViewer, { type ViewerHandle } from "../skins/HeroViewer";
import { ACCENTS, BACKS, draw, FRAMES, H, MOTIONS, SIDES, titleFont, W, type Design, type Layers } from "./draw";
import { save, whenSettled, type Kept, type State } from "./store";
import "./entrance.css";

const still = () => window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const fresh = (hero: string): Design => ({ back: "band", frame: "lines", accent: ACCENTS[0], side: "left", size: 0.82, title: hero, subtitle: "" });

/** The button next to the hero's preview and the window it opens. */
export default function EntranceButton({ hero, addonTitles }: { hero: Hero; addonTitles?: Record<string, string> }) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" className="btn btn-sm entrance-open" onClick={() => setOpen(true)}>
        <Icon name="video" size={15} />
        {t("entrance.open")}
      </button>
      {open && <Entrance hero={hero} addonTitles={addonTitles} onClose={() => setOpen(false)} />}
    </>
  );
}

function Entrance({ hero, addonTitles = {}, onClose }: { hero: Hero; addonTitles?: Record<string, string>; onClose: () => void }) {
  const { t } = useTranslation();
  const code = hero.codes[0];
  const [state, setState] = useState<State | null>(null);
  const [design, setDesign] = useState<Design>(() => fresh(hero.name));
  const [motion, setMotion] = useState<(typeof MOTIONS)[number]>(still() ? "fade" : "slam");
  const [sound, setSound] = useState<string>("UI.RevealRank");
  const [seconds, setSeconds] = useState(2);
  const [handle, setHandle] = useState<ViewerHandle | null>(null);
  const [cutout, setCutout] = useState<HTMLCanvasElement | null>(null);
  const [shooting, setShooting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [note, setNote] = useState("");
  const [run, setRun] = useState(0);
  const pose = useRef<Kept["design"]["pose"] | undefined>(undefined);
  const heard = useRef(new Map<string, string>());
  const layers = useRef<Layers | null>(null);
  const screen = useRef<HTMLDivElement>(null);

  const fail = useCallback(
    (e: unknown) => {
      const raw = e instanceof Error ? e.message : String(e);
      setError(t(`entrance.err.${raw.split(":")[0]}`, { defaultValue: humanizeError(t, e) }));
    },
    [t],
  );

  const load = useCallback(
    () =>
      call<State>("entrance_state", { hero: code, codes: hero.codes }).then((s) => {
        setState(s);
        return s;
      }),
    [code, hero.codes],
  );

  useEffect(() => {
    let gone = false;
    load().then((s) => {
      if (gone || !s.kept) return;
      const { pose: kept, ...rest } = s.kept.design;
      pose.current = kept;
      setDesign((d) => ({ ...d, ...rest }));
      setMotion(s.kept.motion as (typeof MOTIONS)[number]);
      setSound(s.kept.sound ?? "");
      setSeconds(s.kept.seconds);
    }, fail);
    const made = heard.current;
    return () => {
      gone = true;
      stopSound();
      made.forEach((u) => URL.revokeObjectURL(u));
    };
  }, [load, fail]);

  const shoot = useCallback(
    async (h: ViewerHandle, restore: boolean) => {
      setShooting(true);
      try {
        const settled = await whenSettled(h, restore ? pose.current : undefined);
        if (!settled) return;
        const picture = h.cutout();
        if (!picture) return setError(t("entrance.err.no_picture"));
        pose.current = h.pose();
        setCutout(picture);
        setRun((n) => n + 1);
      } finally {
        setShooting(false);
      }
    },
    [t],
  );
  // the first picture is taken as soon as the model stands: with the kept pose, when there is one
  const taken = useRef(false);
  useEffect(() => {
    if (!handle || !state || state.banned || taken.current) return;
    taken.current = true;
    void shoot(handle, true);
  }, [handle, state, shoot]);

  // the layers are drawn onto the three canvases of the small screen
  useEffect(() => {
    let gone = false;
    const family = titleFont();
    void document.fonts
      .load(`800 100px ${family}`)
      .catch(() => [])
      .then(() => {
        if (gone) return;
        layers.current = draw(design, cutout, family);
        screen.current?.querySelectorAll("canvas").forEach((c) => {
          const g = c.getContext("2d");
          g?.clearRect(0, 0, W, H);
          g?.drawImage(layers.current![c.dataset.layer as keyof Layers], 0, 0);
        });
      });
    return () => {
      gone = true;
    };
  }, [design, cutout, run, motion]);

  const listen = async (event: string) => {
    try {
      let url = heard.current.get(event);
      if (!url) {
        const raw = await call<ArrayBuffer | number[]>("entrance_sound", { event });
        url = URL.createObjectURL(new Blob([raw instanceof ArrayBuffer ? raw : new Uint8Array(raw)], { type: "audio/mpeg" }));
        heard.current.set(event, url);
      }
      toggleSound(`entrance:${event}`, url);
    } catch (e) {
      fail(e);
    }
  };

  const keep = async () => {
    if (!state || !layers.current) return;
    setSaving(true);
    setError("");
    setNote("");
    try {
      await save({ hero: code, codes: hero.codes, sign: state.worn.sign, motion, sound: sound || null, seconds, design: { ...design, pose: pose.current } }, layers.current);
      await load();
      setNote(t("entrance.saved"));
    } catch (e) {
      fail(e);
    } finally {
      setSaving(false);
    }
  };

  const remove = async () => {
    setSaving(true);
    setError("");
    setNote("");
    try {
      await call("entrance_remove", { hero: code });
      await load();
      setNote(t("entrance.removed"));
    } catch (e) {
      fail(e);
    } finally {
      setSaving(false);
    }
  };

  const change = (patch: Partial<Design>) => {
    setNote("");
    setDesign((d) => ({ ...d, ...patch }));
  };
  const options = <T extends string>(list: readonly T[], group: string) => list.map((v) => ({ value: v, label: t("entrance." + group + "_" + v) }));
  const title = t("entrance.title", { hero: hero.name });
  const top = state?.others[0];
  const addon = state?.worn.addon ?? null;

  // over the whole window: the preview column it is opened from would clip it
  return createPortal(
    <>
      <div className="scrim scrim-top" />
      <div className="modal-wrap modal-wrap-top" onClick={onClose}>
        <Dialog className="pick entrance" label={title} onClose={onClose}>
          <header className="try-head">
            <h2 className="pick-title">{title}</h2>
            <button type="button" className="btn-icon" onClick={onClose} aria-label={t("drawer.close")} title={t("drawer.close")}>
              <Icon name="close" size={18} />
            </button>
          </header>
          <p className="note">{t("entrance.text")}</p>
          <div className="entrance-grid">
            <div className="entrance-pose">
              {state && <HeroViewer hero={code} codes={hero.codes} addon={addon} addonTitles={addonTitles} onHandle={setHandle} />}
              <button type="button" className="btn" disabled={!handle || !state || state.banned || shooting} onClick={() => handle && void shoot(handle, false)}>
                <Icon name="camera" size={16} />
                {shooting ? t("entrance.shooting") : t("entrance.shoot")}
              </button>
              <p className="note">{t("entrance.poseHint")}</p>
            </div>
            <div className="entrance-side">
              <div ref={screen} key={`${run}:${motion}`} className={`entrance-screen is-${motion}`}>
                {(["back", "figure", "title"] as const).map((layer) => (
                  <canvas key={layer} data-layer={layer} className={`entrance-${layer}`} width={W} height={H} aria-hidden="true" />
                ))}
              </div>
              <div className="entrance-row">
                <button type="button" className="btn btn-sm" onClick={() => setRun((n) => n + 1)}>
                  <Icon name="spin" size={14} />
                  {t("entrance.replay")}
                </button>
                {state && <span className="note">{addon ? t("entrance.skin", { name: addonTitles[addon] ?? addon }) : t("entrance.gameSkin")}</span>}
              </div>

              <label className="entrance-field">
                <span>{t("entrance.name")}</span>
                <input className="field" value={design.title} maxLength={24} onChange={(e) => change({ title: e.target.value })} />
              </label>
              <label className="entrance-field">
                <span>{t("entrance.subtitle")}</span>
                <input className="field" value={design.subtitle} maxLength={40} placeholder={t("entrance.subtitleHint")} onChange={(e) => change({ subtitle: e.target.value })} />
              </label>
              <div className="entrance-field">
                <span>{t("entrance.back")}</span>
                <Select label={t("entrance.back")} value={design.back} options={options(BACKS, "back")} onChange={(v) => change({ back: v as Design["back"] })} />
              </div>
              <div className="entrance-field">
                <span>{t("entrance.frame")}</span>
                <Select label={t("entrance.frame")} value={design.frame} options={options(FRAMES, "frame")} onChange={(v) => change({ frame: v as Design["frame"] })} />
              </div>
              <div className="entrance-field">
                <span>{t("entrance.accent")}</span>
                <div className="entrance-row" role="radiogroup" aria-label={t("entrance.accent")}>
                  {ACCENTS.map((c) => (
                    <button key={c} type="button" role="radio" aria-checked={design.accent === c} aria-label={c} className="vw-dot" style={{ background: c }} onClick={() => change({ accent: c })} />
                  ))}
                </div>
              </div>
              <div className="entrance-field">
                <span>{t("entrance.side")}</span>
                <Select label={t("entrance.side")} value={design.side} options={options(SIDES, "side")} onChange={(v) => change({ side: v as Design["side"] })} />
              </div>
              <label className="entrance-field">
                <span>{t("entrance.size")}</span>
                <Range min={0.5} max={1} step={0.02} value={design.size} onChange={(v) => change({ size: v })} />
              </label>
              <div className="entrance-field">
                <span>{t("entrance.motion")}</span>
                <Select label={t("entrance.motion")} value={motion} options={options(MOTIONS, "motion")} onChange={(v) => setMotion(v as (typeof MOTIONS)[number])} />
              </div>
              <label className="entrance-field">
                <span>{t("entrance.seconds", { n: seconds })}</span>
                <Range min={1} max={4} step={0.5} value={seconds} onChange={setSeconds} />
              </label>
              <div className="entrance-field">
                <span>{t("entrance.sound")}</span>
                <div className="entrance-row">
                  <Select
                    label={t("entrance.sound")}
                    value={sound}
                    options={[{ value: "", label: t("entrance.noSound") }, ...(state?.sounds ?? []).map((v, i) => ({ value: v, label: t("entrance.soundN", { n: i + 1 }) }))]}
                    onChange={setSound}
                  />
                  <button type="button" className="btn btn-sm" disabled={!sound} onClick={() => void listen(sound)}>
                    <Icon name="play" size={14} />
                    {t("sound.play")}
                  </button>
                </div>
              </div>
            </div>
          </div>

          {state?.banned && <p className="note" role="alert">{t("entrance.banned")}</p>}
          {state?.stale && !state.banned && <p className="note" role="status">{t("entrance.stale")}</p>}
          {top && <p className="note">{t(top.merged ? "entrance.merged" : "entrance.hides", { name: addonTitles[top.file] ?? top.file })}</p>}
          <p className="note">{t("entrance.unproven")}</p>
          {error && <p className="note entrance-error" role="alert">{error}</p>}
          {note && <p className="note" role="status">{note}</p>}
          <div className="confirm-actions">
            {state?.kept && (
              <button type="button" className="btn" disabled={saving} onClick={() => void remove()}>
                {t("entrance.remove")}
              </button>
            )}
            <button type="button" className="btn" onClick={onClose}>
              {t("drawer.close")}
            </button>
            <button type="button" className="btn btn-primary" disabled={!cutout || saving || !state || state.banned} onClick={() => void keep()}>
              {saving ? t("entrance.saving") : t("entrance.save")}
            </button>
          </div>
        </Dialog>
      </div>
    </>,
    document.body,
  );
}
