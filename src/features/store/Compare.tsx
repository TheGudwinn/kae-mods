// The tray with the picked mods and the window that puts them side by side.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Icon from "../../components/Icons";
import { call, type Mod, type ModDetails } from "../../lib/api";
import { catName, compact, formatBytes } from "../../lib/format";
import { cover } from "../../lib/nsfw";
import { compare, LIMIT } from "./compareList";
import "./compare.css";

type Props = { installed: Set<string>; busy: boolean; onInstall: (m: Mod) => void; onOpen: (m: Mod) => void };

export default function Compare({ installed, busy, onInstall, onOpen }: Props) {
  const { t, i18n } = useTranslation();
  const { list, marking, open } = compare.use();
  const [details, setDetails] = useState<Record<string, ModDetails>>({});
  const [only, setOnly] = useState(false);
  useEffect(() => {
    if (!open) return;
    for (const m of list) {
      if (!details[m.id]) call<ModDetails>("mod_details", { id: m.id }).then((d) => setDetails((x) => ({ ...x, [m.id]: d })), () => {});
    }
  }, [open, list, details]);

  const rows: [string, (m: Mod, d?: ModDetails) => string][] = [
    ["kind", (m) => (m.category ? catName(t, m.category) : "–")],
    ["author", (m) => m.author ?? "–"],
    ["size", (_, d) => (d?.files[0] ? formatBytes(d.files[0].size) : "…")],
    ["updated", (m) => (m.updated_at ? new Date(m.updated_at * 1000).toLocaleDateString(i18n.language) : "–")],
    ["likes", (m) => compact(m.likes)],
    ["downloads", (_, d) => (d ? (d.downloads != null ? compact(d.downloads) : "–") : "…")],
  ];
  const shown = rows.filter(([, get]) => !only || new Set(list.map((m) => get(m, details[m.id]))).size > 1);

  return (
    <>
      {(marking || list.length > 0) && (
        <div className="cmp-tray" role="status">
          <b>{list.length ? t("compare.count", { n: list.length, limit: LIMIT }) : t("compare.hint")}</b>
          {list.map((m) => (
            <button key={m.id} type="button" className="chip" onClick={() => compare.toggle(m)} aria-label={`${t("compare.remove")}: ${m.name}`}>
              <span>{m.name}</span>
              <Icon name="close" size={12} />
            </button>
          ))}
          <button type="button" className="btn btn-sm btn-primary" disabled={list.length < 2} onClick={() => compare.open(true)}>
            {t("compare.do")}
          </button>
          <button type="button" className="btn-icon" aria-label={t("compare.stop")} title={t("compare.stop")} onClick={() => compare.marking(false)}>
            <Icon name="close" size={14} />
          </button>
        </div>
      )}
      {open && list.length > 1 && (
        <>
          <div className="scrim" />
          <div className="modal-wrap" onClick={() => compare.open(false)}>
            <Dialog className="pick cmp" label={t("compare.title")} onClose={() => compare.open(false)}>
              <h2 className="pick-title">{t("compare.title")}</h2>
              <label className="check">
                <input type="checkbox" checked={only} onChange={(e) => setOnly(e.target.checked)} />
                <span>{t("compare.only")}</span>
              </label>
              <div className="cmp-scroll">
                <table>
                  <thead>
                    <tr>
                      <td />
                      {list.map((m) => (
                        <th key={m.id} scope="col">
                          <button type="button" onClick={() => (compare.open(false), onOpen(m))}>
                            {m.thumbnail ? <img className={cover(m)} src={m.thumbnail} alt="" /> : <span className="no-pic" aria-hidden>KAE<br />MODS</span>}
                            <b>{m.name}</b>
                          </button>
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {shown.map(([key, get]) => (
                      <tr key={key}>
                        <th scope="row">{t(`compare.${key}`)}</th>
                        {list.map((m) => <td key={m.id}>{get(m, details[m.id])}</td>)}
                      </tr>
                    ))}
                    <tr>
                      <td />
                      {list.map((m) => (
                        <td key={m.id}>
                          <button type="button" className="btn btn-sm" disabled={busy || installed.has(m.id)} onClick={() => onInstall(m)}>
                            {installed.has(m.id) ? t("catalog.installed") : t("drawer.install")}
                          </button>
                        </td>
                      ))}
                    </tr>
                  </tbody>
                </table>
              </div>
              <div className="confirm-actions">
                <button type="button" className="btn" data-first onClick={() => compare.open(false)}>
                  {t("conflict.close")}
                </button>
              </div>
            </Dialog>
          </div>
        </>
      )}
    </>
  );
}
