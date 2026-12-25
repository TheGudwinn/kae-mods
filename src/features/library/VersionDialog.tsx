import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import { call, type ModVersion, type ModVersions } from "../../lib/api";
import { formatBytes, humanizeError } from "../../lib/format";

type Props = {
  mod: { id: number; name: string };
  /** The game is running, so files cannot be replaced. */
  locked: boolean;
  onPick: (v: ModVersion, newest: string | null) => void;
  onClose: () => void;
};

/** Every version a mod can be switched to: files of its page and the copies kept on this computer. */
export default function VersionDialog({ mod, locked, onPick, onClose }: Props) {
  const { t, i18n } = useTranslation();
  const [data, setData] = useState<ModVersions | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let gone = false;
    call<ModVersions>("mod_versions", { id: mod.id })
      .then((d) => !gone && setData(d))
      .catch((e) => !gone && setError(String(e)));
    return () => {
      gone = true;
    };
  }, [mod.id]);

  const title = t("versions.title", { name: mod.name });
  const day = (at: number) => new Date(at * 1000).toLocaleDateString(i18n.language, { day: "numeric", month: "short", year: "numeric" });
  const others = data?.list.some((v) => !v.current);
  return (
    <>
      <div className="scrim" />
      <div className="modal-wrap" onClick={onClose}>
        <Dialog className="pick" label={title} onClose={onClose}>
          <h2 className="pick-title">{title}</h2>
          <p className="note">{t("versions.text")}</p>
          {!data && !error && <p className="note" role="status">{t("versions.loading")}</p>}
          {error && <p className="note" role="alert">{humanizeError(t, error)}</p>}
          {data?.offline && <p className="note">{t("versions.offline")}</p>}
          {data && !others && !data.offline && <p className="note">{t("versions.none")}</p>}
          {data && data.list.length > 0 && (
            <ul className="pick-list versions">
              {data.list.map((v) => (
                <li key={v.copy ?? v.file?.id}>
                  <button className="btn" disabled={v.current || locked} title={locked ? t("versions.locked") : undefined} onClick={() => onPick(v, data.newest_file_id)}>
                    <span className="version-main">
                      <span className="pick-name">{v.file?.name ?? t("versions.copyName", { version: v.version ?? "?" })}</span>
                      <small>
                        {[
                          v.current && t("versions.current"),
                          v.file && v.version && `v${v.version.replace(/^v/i, "")}`,
                          v.at > 0 && (v.file ? day(v.at) : t("versions.replaced", { date: day(v.at) })),
                          v.archived && t("versions.archived"),
                          v.copy && t("versions.copy"),
                        ]
                          .filter(Boolean)
                          .join(" · ")}
                        {v.file && !v.file.av_clean && !v.copy && <span className="av-warn"> · {t("drawer.av")}</span>}
                      </small>
                    </span>
                    <span className="pick-size">{formatBytes(v.size)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
          <button className="btn btn-quiet" onClick={onClose}>
            {t("library.cancel")}
          </button>
        </Dialog>
      </div>
    </>
  );
}
