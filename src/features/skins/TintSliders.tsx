import { useTranslation } from "react-i18next";
import Range from "../../components/Range";
import { shiftColor, type Tint } from "./render/recolor";

const HUES = [0, 35, 60, 120, 180, 220, 280, 320];

/** Which colours change, and the hue, saturation and brightness of whatever is picked above them. */
export default function TintSliders({ now, onChange }: { now: Tint; onChange: (patch: Partial<Tint>) => void }) {
  const { t } = useTranslation();
  return (
    <>
      <div className="vw-only" role="radiogroup" aria-label={t("skins.color.only")}>
        <button type="button" role="radio" aria-checked={now.only == null} className="btn btn-sm" onClick={() => onChange({ only: null })}>
          {t("skins.color.anyColor")}
        </button>
        {HUES.map((h) => (
          <button key={h} type="button" role="radio" aria-checked={now.only === h} aria-label={t(`skins.color.hues.${h}`)} title={t(`skins.color.hues.${h}`)} className="vw-dot" style={{ background: `rgb(${shiftColor([230, 60, 60], { hue: h, saturation: 1, brightness: 1 }).join()})` }} onClick={() => onChange({ only: h })} />
        ))}
      </div>
      <label className="vw-row vw-slide vw-hue">
        <span>{t("skins.color.hue")}</span>
        <Range min={-180} max={180} step={1} value={now.hue} onChange={(hue) => onChange({ hue })} />
        <b>{Math.round(now.hue)}°</b>
      </label>
      <label className="vw-row vw-slide">
        <span>{t("skins.color.saturation")}</span>
        <Range min={0} max={2} step={0.01} value={now.saturation} onChange={(saturation) => onChange({ saturation })} />
        <b>{Math.round(now.saturation * 100)}%</b>
      </label>
      <label className="vw-row vw-slide">
        <span>{t("skins.color.brightness")}</span>
        <Range min={0} max={2} step={0.01} value={now.brightness} onChange={(brightness) => onChange({ brightness })} />
        <b>{Math.round(now.brightness * 100)}%</b>
      </label>
    </>
  );
}
