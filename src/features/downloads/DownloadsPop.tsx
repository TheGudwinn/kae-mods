// Top bar: what is downloading right now, over the page; the whole history stays on its own page.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import type { QueueRow } from "../../lib/api";

type Props = { rows: QueueRow[]; pct: number | null; on: boolean; onPause: (id: number) => void; onResume: (id: number) => void; onCancel: (id: number) => void; onAll: () => void };

export default function DownloadsPop({ rows, pct, on, onPause, onResume, onCancel, onAll }: Props) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);
  const label = rows.length ? `${t("downloads.title")}: ${rows.length}${pct != null ? ` · ${pct}%` : ""}` : t("downloads.title");
  return (
    <div className="bell" ref={box}>
      <button type="button" className="btn-icon top-dl" title={label} aria-label={label} aria-expanded={open} aria-current={on ? "page" : undefined} style={{ ["--p" as string]: pct ?? 0 }} onClick={() => setOpen((x) => !x)}>
        <Icon name="downloads" size={18} />
        {pct != null && <span className="top-pct" aria-hidden="true">{pct}%</span>}
        {rows.length > 0 && <span className="top-badge" aria-hidden="true">{rows.length}</span>}
      </button>
      {open && (
        <div className="bell-pop dl-pop" role="dialog" aria-label={t("downloads.title")}>
          <div className="bell-head">
            <b>{t("downloads.title")}</b>
          </div>
          {rows.length === 0 ? (
            <p className="note">{t("downloads.nothing")}</p>
          ) : (
            <ul className="dl-pop-list">
              {rows.map((r) => (
                <li key={r.id}>
                  <b title={r.name}>{r.name}</b>
                  <small>
                    {t(`downloads.state.${r.state}`)}
                    {r.total && r.state !== "queued" ? ` · ${Math.min(100, Math.round((r.downloaded / r.total) * 100))}%` : ""}
                  </small>
                  {r.state !== "installing" && (
                    <span>
                      <button type="button" className="btn-icon" onClick={() => (r.state === "paused" ? onResume(r.id) : onPause(r.id))} aria-label={t(r.state === "paused" ? "downloads.resume" : "downloads.pause")} title={t(r.state === "paused" ? "downloads.resume" : "downloads.pause")}><Icon name={r.state === "paused" ? "play" : "pause"} size={14} /></button>
                      <button type="button" className="btn-icon" aria-label={`${t("downloads.cancel")}: ${r.name}`} title={t("downloads.cancel")} onClick={() => onCancel(r.id)}>
                        <Icon name="close" size={14} />
                      </button>
                    </span>
                  )}
                  <i className="dl-pop-bar" style={{ ["--p" as string]: `${r.total ? Math.min(100, Math.round((r.downloaded / r.total) * 100)) : 0}%` }} />
                </li>
              ))}
            </ul>
          )}
          <button type="button" className="btn btn-sm" onClick={() => (setOpen(false), onAll())}>
            {t("downloads.all")}
          </button>
        </div>
      )}
    </div>
  );
}
