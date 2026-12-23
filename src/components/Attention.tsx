import { useTranslation } from "react-i18next";
import Icon from "./Icons";

export type AttentionInfo = {
  /** How many different mods need something. */
  count: number;
  /** Names of the mods that have an update. */
  updates: string[];
  /** Mods installed on an older build of the game. */
  stale: number;
  /** Those of them a patch is likely to have broken. */
  risky: number;
  /** Mods switched off after a patch that now have a newer file. */
  returning: number;
  returningNeedsUpdate: boolean;
  onReturn: () => void;
  /** Mods whose hero cameras need the repair. */
  cameras: number;
  /** The camera repair can be started (also when only its package was put out of play). */
  canRepair: boolean;
  repairing: boolean;
  busy: boolean;
  gameRunning: boolean;
  onUpdate: () => void;
  onRepair: () => void;
  onReview: () => void;
  onDisableRisky: () => void;
  onDismiss: () => void;
};

/** Everything the mods need, in one line above the page. */
export default function Attention({ info, calm = false }: { info: AttentionInfo | null; /** The page has a more important button already. */ calm?: boolean }) {
  const { t } = useTranslation();
  if (!info) return null;
  const { updates, stale, cameras, canRepair } = info;
  const parts = [
    updates.length === 1 ? t("attention.update", { name: updates[0] }) : updates.length > 1 ? t("attention.updates", { count: updates.length }) : null,
    stale > 0 ? t("attention.stale", { count: stale }) : null,
    info.returning > 0 ? t("attention.returning", { count: info.returning }) : null,
    canRepair ? (cameras > 0 ? t("attention.cameras", { count: cameras }) : t("fixes.compat.package_inactive")) : null,
  ].filter(Boolean);
  return (
    <div className="notice update-notice attention" role="status">
      <b>
        {info.count > 0 ? t("attention.title", { count: info.count }) : t("attention.titlePlain")}
        <span>{parts.join(" · ")}</span>
      </b>
      <div className="row">
        {updates.length > 0 && (
          <button className={`btn ${calm ? "" : "btn-primary"}`} disabled={info.busy || info.gameRunning} title={info.gameRunning ? t("library.runningTitle") : undefined} onClick={info.onUpdate}>
            {updates.length > 1 ? t("attention.updateMods") : t("attention.updateMod")}
          </button>
        )}
        {canRepair && (
          <button className={`btn ${updates.length === 0 && !calm ? "btn-primary" : ""}`} disabled={info.busy || info.repairing} title={cameras > 0 ? t("library.camNeedsText") : t("fixes.compat.package_inactive_text")} onClick={info.onRepair}>
            {info.repairing ? "…" : t("fixes.compat.repair")}
          </button>
        )}
        {info.returning > 0 && (
          <button className="btn" disabled={info.busy || info.gameRunning} title={info.gameRunning ? t("library.runningTitle") : undefined} onClick={info.onReturn}>
            {t(info.returningNeedsUpdate ? "attention.updateReturn" : "attention.return", { count: info.returning })}
          </button>
        )}
        {info.risky > 0 && (
          <button className="btn" disabled={info.busy || info.gameRunning} title={info.gameRunning ? t("library.runningTitle") : undefined} onClick={info.onDisableRisky}>
            {t("attention.disableRisky", { count: info.risky })}
          </button>
        )}
        {stale > 0 && (
          <button className="btn" onClick={info.onReview}>
            {t("library.patchOpen")}
          </button>
        )}
      </div>
      {(updates.length > 0 || stale > 0 || info.returning > 0) && (
        <button type="button" className="notice-close" aria-label={t("library.dismiss")} title={t("library.dismiss")} onClick={info.onDismiss}>
          <Icon name="close" size={14} />
        </button>
      )}
    </div>
  );
}
