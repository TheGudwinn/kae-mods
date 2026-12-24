import { useTranslation } from "react-i18next";
import Range from "../../components/Range";
import Select from "../../components/Select";
import { NO_TINT, partLabels, sameTint, type Tint } from "./render/recolor";

export type ColorPart = { texture: string; writable: boolean };

type Props = {
  parts: ColorPart[];
  tints: Record<string, Tint>;
  /** The part being changed; empty = all of them. */
  part: string;
  onPart: (texture: string) => void;
  onChange: (tints: Record<string, Tint>) => void;
  dirty: boolean;
  saving: boolean;
  error: string;
  onSave: () => void;
};

/** Colours of the hero shown in the viewer: pick a part, move the sliders, keep the result for the game. */
export default function ColorPanel({ parts, tints, part, onPart, onChange, dirty, saving, error, onSave }: Props) {
  const { t } = useTranslation();
  const usable = parts.filter((p) => p.writable).map((p) => p.texture);
  const labels = partLabels(parts.map((p) => p.texture));
  const targets = part ? [part] : usable;
  const now = tints[targets[0]] ?? NO_TINT;
  const mixed = targets.some((x) => !sameTint(tints[x] ?? NO_TINT, now));
  const patch = (p: Partial<Tint>) => onChange({ ...tints, ...Object.fromEntries(targets.map((x) => [x, { ...(tints[x] ?? NO_TINT), ...p }])) });
  const changed = targets.some((x) => !sameTint(tints[x] ?? NO_TINT, NO_TINT));

  if (usable.length === 0) return <p className="note">{t("skins.color.none")}</p>;
  return (
    <>
      <Select
        className="vw-part"
        label={t("skins.color.part")}
        value={part}
        onChange={onPart}
        options={[{ value: "", label: t("skins.color.all") }, ...usable.map((x) => ({ value: x, label: labels[x], note: sameTint(tints[x] ?? NO_TINT, NO_TINT) ? undefined : t("skins.color.changed") }))]}
      />
      <p className="note vw-hint">{t(mixed ? "skins.color.mixed" : "skins.color.hint")}</p>
      <label className="vw-row vw-slide vw-hue">
        <span>{t("skins.color.hue")}</span>
        <Range min={-180} max={180} step={1} value={now.hue} onChange={(hue) => patch({ hue })} />
        <b>{Math.round(now.hue)}°</b>
      </label>
      <label className="vw-row vw-slide">
        <span>{t("skins.color.saturation")}</span>
        <Range min={0} max={2} step={0.01} value={now.saturation} onChange={(saturation) => patch({ saturation })} />
        <b>{Math.round(now.saturation * 100)}%</b>
      </label>
      <label className="vw-row vw-slide">
        <span>{t("skins.color.brightness")}</span>
        <Range min={0} max={2} step={0.01} value={now.brightness} onChange={(brightness) => patch({ brightness })} />
        <b>{Math.round(now.brightness * 100)}%</b>
      </label>
      {parts.length > usable.length && <p className="note vw-hint">{t("skins.color.locked", { count: parts.length - usable.length })}</p>}
      {error && (
        <p className="note vw-hint" role="alert">
          {error}
        </p>
      )}
      <div className="vw-color-foot">
        <button className="btn btn-sm" disabled={!changed || saving} onClick={() => patch(NO_TINT)}>
          {t("skins.color.reset")}
        </button>
        <button className="btn btn-sm btn-primary" disabled={!dirty || saving} onClick={onSave}>
          {t(saving ? "skins.color.saving" : "skins.color.save")}
        </button>
      </div>
    </>
  );
}
