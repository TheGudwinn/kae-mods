import { HAS_MINECRAFT } from "../../lib/edition";
import { useEffect, useRef, useState } from "react";
import { useModal } from "../../lib/modal";
import { still } from "../../lib/motion";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import wall from "../../assets/welcome.webp";

const STEPS = ["find", "pick", "play"] as const;
const BIG = ["catalog", "library"] as const;
const ROUND = ["skins", "profiles", "fixes"] as const;

/** Pictures for the feature tiles: drop catalog / library / skins / profiles / fixes (.webp) into src/assets/welcome. */
const pics = import.meta.glob("../../assets/welcome/*.webp", { eager: true, query: "?url", import: "default" }) as Record<string, string>;
const pic = (id: string) => pics[`../../assets/welcome/${id}.webp`];

/** The first screen a new player sees: what Kae Mods is and what it can do. Shown once. "Start" leads to the first mod, "Skip" also hides the first-steps card. */
export default function Welcome({ onDone, onSkip }: { onDone: (view?: "catalog" | "library") => void; onSkip: () => void }) {
  const { t } = useTranslation();
  const box = useRef<HTMLElement>(null);
  useModal(box, onSkip);
  // the highlight walks through the steps by itself and follows the pointer when it is over them
  const [step, setStep] = useState(0);
  const [hold, setHold] = useState(false);
  useEffect(() => {
    if (hold || still()) return;
    const id = window.setInterval(() => setStep((x) => (x + 1) % STEPS.length), 3200);
    return () => window.clearInterval(id);
  }, [hold]);
  // the picture follows the pointer by a few pixels, with a soft delay
  const scene = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (still()) return;
    let raf = 0;
    const at = { x: 0, y: 0 };
    const to = { x: 0, y: 0 };
    const tick = () => {
      at.x += (to.x - at.x) * 0.08;
      at.y += (to.y - at.y) * 0.08;
      if (scene.current) scene.current.style.translate = `${at.x.toFixed(2)}px ${at.y.toFixed(2)}px`;
      raf = Math.abs(to.x - at.x) + Math.abs(to.y - at.y) > 0.05 ? requestAnimationFrame(tick) : 0;
    };
    const move = (e: PointerEvent) => {
      to.x = (0.5 - e.clientX / window.innerWidth) * 16;
      to.y = (0.5 - e.clientY / window.innerHeight) * 10;
      if (!raf) raf = requestAnimationFrame(tick);
    };
    window.addEventListener("pointermove", move);
    return () => {
      window.removeEventListener("pointermove", move);
      cancelAnimationFrame(raf);
    };
  }, []);
  return (
    <section ref={box} className="welcome" role="dialog" aria-modal="true" aria-label={t(HAS_MINECRAFT ? "welcome.title" : "welcome.titleDeadlock")}>
      <div className="wl-hero">
        <div ref={scene} className="wl-scene" style={{ backgroundImage: `url(${wall})` }} aria-hidden="true" />
        <div className="wl-top">
          <span />
          <button className="btn wl-skip" onClick={onSkip}>
            {t("welcome.skip")}
          </button>
        </div>
        <div className="wl-word" role="img" aria-label={t("app.name")}>
          {[..."KAE MODS"].map((c, n) => (
            <span key={n} aria-hidden="true" style={{ "--n": n } as React.CSSProperties}>
              {c === " " ? "\u00a0" : c}
            </span>
          ))}
        </div>
        <div className="wl-flow" onMouseLeave={() => setHold(false)}>
          <p key={step} className="wl-flow-note">
            {t(`welcome.stepsNote.${STEPS[step]}`)}
          </p>
          <ol className="wl-steps" style={{ "--i": step } as React.CSSProperties}>
            {STEPS.map((id, i) => (
              <li key={id}>
                <button
                  type="button"
                  className={i === step ? "is-on" : i < step ? "is-done" : ""}
                  onMouseEnter={() => {
                    setHold(true);
                    setStep(i);
                  }}
                  onFocus={() => setStep(i)}
                >
                  <b>{String(i + 1).padStart(2, "0")}</b>
                  <span>{t(`welcome.steps.${id}`)}</span>
                </button>
              </li>
            ))}
          </ol>
        </div>
      </div>

      <button className="wl-go" data-first onClick={() => onDone()} aria-label={t("welcome.start")}>
        <span>{t("welcome.start")}</span>
      </button>

      <div className="wl-bottom">
        <div className="wl-intro">
          <h1>{t(HAS_MINECRAFT ? "welcome.title" : "welcome.titleDeadlock")}</h1>
          <p>{t(HAS_MINECRAFT ? "welcome.text" : "welcome.textDeadlock")}</p>
        </div>

        <ul className="wl-round">
          {ROUND.map((id) => (
            <li key={id}>
              <span className="wl-dot">{pic(id) && <img src={pic(id)} alt="" />}</span>
              <b>{t(`welcome.features.${id}.title`)}</b>
              <small>{t(`welcome.features.${id}.text`)}</small>
            </li>
          ))}
        </ul>

        <ul className="wl-cards">
          {BIG.map((id) => (
            <li key={id}>
              {pic(id) && <img className="wl-art" src={pic(id)} alt="" />}
              <b>{t(`welcome.features.${id}.title`)}</b>
              <small>{t(`welcome.features.${id}.text`)}</small>
              <button type="button" className="wl-open" onClick={() => onDone(id)} aria-label={t(`welcome.features.${id}.title`)} title={t(`welcome.features.${id}.title`)}>
                <Icon name="right" size={18} />
              </button>
            </li>
          ))}
        </ul>
      </div>
    </section>
  );
}
