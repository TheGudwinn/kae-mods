import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { Fold } from "../../components/Leave";
import { useModal } from "../../lib/modal";

type Props = {
  mode: "new" | "import";
  busy: boolean;
  onClose: () => void;
  /** Saves the current mods as a build, with the current launch settings when asked. */
  onCreate: (name: string, withLaunch: boolean) => Promise<boolean>;
  onImportCode: (code: string) => Promise<boolean>;
  onImportFile: () => void;
};

/** Makes a build out of the current mods, or adds one from a code or a file. */
export default function BuildDialog({ mode, busy, onClose, onCreate, onImportCode, onImportFile }: Props) {
  const { t } = useTranslation();
  const [value, setValue] = useState("");
  const [help, setHelp] = useState(false);
  const [withLaunch, setWithLaunch] = useState(false);
  const box = useRef<HTMLFormElement>(null);
  useModal(box, onClose);
  const title = mode === "new" ? t("profiles.newBlock") : t("profiles.importTitle");

  return (
    <>
      <div className="scrim" />
      <div className="modal-wrap" onClick={onClose}>
        <form
          ref={box}
          className="pick build-dialog"
          role="dialog"
          aria-modal="true"
          aria-label={title}
          onClick={(e) => e.stopPropagation()}
          onSubmit={async (e) => {
            e.preventDefault();
            if (mode === "new" ? await onCreate(value, withLaunch) : await onImportCode(value)) onClose();
          }}
        >
          <h2 className="pick-title">{title}</h2>
          {mode === "new" ? (
            <>
              <div className="bs-field">
                <label htmlFor="bs-name">{t("profiles.nameLabel")}</label>
                <input id="bs-name" className="field" autoFocus value={value} maxLength={100} placeholder={t("profiles.newName")} onChange={(e) => setValue(e.target.value)} />
                <small>{t("profiles.nameHint")}</small>
              </div>
              <label className="check">
                <input type="checkbox" checked={withLaunch} onChange={(e) => setWithLaunch(e.target.checked)} />
                <span>{t("launch.withBuild")}</span>
              </label>
            </>
          ) : (
            <div className="bs-field">
              <div className="bs-label">
                <label htmlFor="bs-code">{t("profiles.codeLabel")}</label>
                <button type="button" className="btn-icon bs-info" aria-expanded={help} aria-controls="bs-help" aria-label={t("profiles.codeHelp")} title={t("profiles.codeHelp")} onClick={() => setHelp((v) => !v)}>
                  <Icon name="info" size={18} />
                </button>
              </div>
              <div id="bs-help">
                <Fold open={help}>
                  <dl className="bs-help">
                    <dt>{t("profiles.codeWhat")}</dt>
                    <dd>{t("profiles.codeWhatText")}</dd>
                    <dt>{t("profiles.codeWhere")}</dt>
                    <dd>{t("profiles.codeWhereText")}</dd>
                  </dl>
                </Fold>
              </div>
              <input id="bs-code" className="field" autoFocus value={value} placeholder={t("profiles.codePlaceholder")} spellCheck={false} onChange={(e) => setValue(e.target.value)} />
            </div>
          )}
          <div className="confirm-actions">
            {mode === "import" && (
              <button
                className="btn build-file"
                type="button"
                disabled={busy}
                onClick={() => {
                  onClose();
                  onImportFile();
                }}
              >
                {t("profiles.import")}
              </button>
            )}
            <button className="btn btn-quiet" type="button" onClick={onClose}>
              {t("profiles.cancel")}
            </button>
            <button className="btn btn-primary" type="submit" disabled={busy || !value.trim()}>
              {mode === "new" ? t("profiles.create") : t("profiles.codeImport")}
            </button>
          </div>
        </form>
      </div>
    </>
  );
}
