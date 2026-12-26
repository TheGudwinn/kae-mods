import { useTranslation } from "react-i18next";

/** Shown instead of the editor when the mod's author allows no changes; what was changed before can be taken back. */
export default function Banned({ changed, saving, error, onReset }: { changed: boolean; saving: boolean; error: string; onReset: () => void }) {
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
