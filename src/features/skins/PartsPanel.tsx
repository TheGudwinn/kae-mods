import { useTranslation } from "react-i18next";
import { partLabels } from "./render/recolor";

export type HeroPart = { material: string; hidden: boolean; writable: boolean };

type Props = {
  parts: HeroPart[];
  hidden: Set<string>;
  kept: Set<string>;
  onChange: (hidden: Set<string>) => void;
  saving: boolean;
  error: string;
  onSave: () => void;
};

/** Parts of the hero shown in the viewer: a pressed one is drawn, the others are left out. */
export default function PartsPanel({ parts, hidden, kept, onChange, saving, error, onSave }: Props) {
  const { t } = useTranslation();
  const labels = partLabels(parts.map((p) => p.material.replace(/\.vmat$/, "")));
  const dirty = hidden.size !== kept.size || [...hidden].some((m) => !kept.has(m));
  const flip = (m: string) => {
    const next = new Set(hidden);
    if (!next.delete(m)) next.add(m);
    onChange(next);
  };

  if (!parts.some((p) => p.writable)) return <p className="note vw-hint">{t("skins.color.noParts")}</p>;
  return (
    <>
      <div className="fx-list hp-list" role="group" aria-label={t("skins.color.parts")}>
        {parts.map((p) => {
          const label = labels[p.material.replace(/\.vmat$/, "")];
          return (
            <button key={p.material} type="button" className="fx-item" aria-pressed={!hidden.has(p.material)} disabled={!p.writable} title={label} onClick={() => flip(p.material)}>
              <span className="fx-name">{label}</span>
            </button>
          );
        })}
      </div>
      <p className="note vw-hint">{t("skins.color.hintParts")}</p>
      {error && (
        <p className="note vw-hint" role="alert">
          {error}
        </p>
      )}
      <div className="vw-color-foot">
        <button className="btn btn-sm" disabled={hidden.size === 0 || saving} onClick={() => onChange(new Set())}>
          {t("skins.color.showAll")}
        </button>
        <button className="btn btn-sm btn-primary" disabled={!dirty || saving} onClick={onSave}>
          {t(saving ? "skins.color.saving" : "skins.color.save")}
        </button>
      </div>
    </>
  );
}

/** Shown instead of the editor when the mod's author allows no changes; what was changed before can be taken back. */
export function Banned({ changed, saving, error, onReset }: { changed: boolean; saving: boolean; error: string; onReset: () => void }) {
  const { t } = useTranslation();
  return (
    <>
      <p className="note vw-hint" role="status">{t("skins.color.banned")}</p>
      {error && (
        <p className="note vw-hint" role="alert">
          {error}
        </p>
      )}
      {changed && (
        <div className="vw-color-foot">
          <button className="btn btn-sm" disabled={saving} onClick={onReset}>
            {t(saving ? "skins.color.saving" : "skins.color.asAuthor")}
          </button>
        </div>
      )}
    </>
  );
}
