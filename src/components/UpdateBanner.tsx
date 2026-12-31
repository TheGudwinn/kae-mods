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
            {busy && <span>{t("update.installing")}</span>}
          </div>
          <div className="update-actions">
            <button className="btn btn-sm btn-primary" disabled={busy} onClick={onInstall}>
              {busy ? (progress >= 0 ? `${progress}%` : t("update.wait")) : t("update.install")}
            </button>
            <button className="btn-icon" aria-label={busy ? t("activity.dismiss") : t("update.later")} title={busy ? t("activity.dismiss") : t("update.later")} onClick={onDismiss}>
              <Icon name="close" size={16} />
            </button>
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
