import { useState } from "react";
import { useTranslation } from "react-i18next";
import type { Profile } from "../../lib/api";
import type { CachedMod } from "../../lib/modcache";
import { catClass, catName, isKindCategory } from "../../lib/format";
import { smallThumb } from "../../lib/modcache";
import HeroIcon from "../../components/HeroIcon";
import Icon from "../../components/Icons";
import Dialog from "../../components/Dialog";

type BuildMod = Profile["mods"][number];
type Props = {
  build: Profile;
  info: Record<string, CachedMod>;
  busy: boolean;
  onClose: () => void;
  onOpen: (m: BuildMod, c?: CachedMod) => void;
  onInstallMissing: () => void;
};

/** Everything a build holds. The card shows only the first mods, so that fifty of them do not stretch the page. */
export default function BuildMods({ build, info, busy, onClose, onOpen, onInstallMissing }: Props) {
  const { t } = useTranslation();
  const [q, setQ] = useState("");
  const missing = build.mods.filter((m) => !m.installed).length;
  const mods = build.mods.filter((m) => `${m.name} ${info[m.remote_id]?.category ?? ""}`.toLowerCase().includes(q.trim().toLowerCase()));

  return (
    <>
      <div className="scrim" />
      <div className="modal-wrap" onClick={onClose}>
        <Dialog className="pick build-mods" label={build.name} onClose={onClose}>
          <header>
            <h2 className="pick-title">{build.name}</h2>
            <button className="btn-icon" autoFocus aria-label={t("profiles.close")} title={t("profiles.close")} onClick={onClose}>
              <Icon name="close" size={16} />
            </button>
          </header>
          {build.mods.length > 8 && <input className="field" type="search" value={q} placeholder={t("profiles.findMod")} aria-label={t("profiles.findMod")} onChange={(e) => setQ(e.target.value)} />}
          <ul>
            {mods.map((m) => {
              const c = info[m.remote_id];
              return (
                <li key={`${m.source}:${m.remote_id}`}>
                  <button className={m.enabled ? "" : "is-off"} onClick={() => onOpen(m, c)}>
                    <span className="build-pic">{c?.thumbnail ? <img src={smallThumb(c.thumbnail)} alt="" loading="lazy" /> : <span className="no-pic" aria-hidden>KAE<br />MODS</span>}</span>
                    <b>{m.name}</b>
                    {c?.category && (
                      <span className={`tag ${isKindCategory(c.category) ? catClass(c.category) : "tag-hero"}`}>
                        {!isKindCategory(c.category) && <HeroIcon name={c.category} className="tag-ico" />}
                        {catName(t, c.category)}
                      </span>
                    )}
                    <small className={m.installed ? (m.enabled ? "is-ok" : "") : "is-missing"}>{m.installed ? (m.enabled ? t("profiles.on") : t("profiles.off")) : t("profiles.notInstalled")}</small>
                  </button>
                </li>
              );
            })}
            {mods.length === 0 && <li className="note">{t("profiles.nothingFound")}</li>}
          </ul>
          {missing > 0 && (
            <button className="btn btn-primary" disabled={busy} onClick={onInstallMissing}>
              {t("profiles.installMissing", { count: missing })}
            </button>
          )}
        </Dialog>
      </div>
    </>
  );
}
