import { useTranslation } from "react-i18next";
import type { UpdateInfo } from "../lib/api";
import Icon from "./Icons";

type Props = {
  info: UpdateInfo;
  /** null = not downloading; otherwise percent (or -1 when the size is unknown). */
  progress: number | null;
  onInstall: () => void;
  onDismiss: () => void;
};

/** A new version of the app: a curtain that comes down over the page, seen whatever the side panel shows. */
export default function UpdateBanner({ info, progress, onInstall, onDismiss }: Props) {
  const { t } = useTranslation();
  const busy = progress !== null;
  return (
    <div className="curtain">
      <div className="curtain-in">
        <section className="update" role="status">
          <span className="update-ico" aria-hidden="true">
            <Icon name="downloads" size={20} />
          </span>
          <div className="update-text">
            <b>{t("update.available", { version: info.version })}</b>
            <span>{busy ? t("update.installing") : t("update.hint", { current: info.current })}</span>
          </div>
          <div className="update-actions">
            {!busy && (
              <button className="btn btn-quiet" onClick={onDismiss}>
                {t("update.later")}
              </button>
            )}
            <button className="btn" disabled={busy} onClick={onInstall}>
              {busy ? (progress >= 0 ? `${progress}%` : t("update.wait")) : t("update.install")}
            </button>
            {busy && (
              <button className="btn-icon" aria-label={t("activity.dismiss")} title={t("activity.dismiss")} onClick={onDismiss}>
                <Icon name="close" size={16} />
              </button>
            )}
          </div>
          {busy && (
            <div className={`bar ${progress < 0 ? "indeterminate" : ""}`} aria-hidden="true">
              <i style={progress < 0 ? undefined : { width: `${progress}%` }} />
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
