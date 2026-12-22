// "To the launcher" on kaemods.cc opens kaemods://install?ids=…&name=…: show what it asks for,
// and install only after the player agrees.
import Leave from "../../components/Leave";
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import { call, isTauri, type ModDetails } from "../../lib/api";
import { parseLink, type LinkRequest } from "./link";
import "./community.css";

interface Installed { profile: string; queued: number; already: number; failed: string[] }
type Item = { id: string; name: string; thumbnail: string | null };

export default function LinkInstall({ onInstalled }: { onInstalled: () => void }) {
  const { t } = useTranslation();
  const [request, setRequest] = useState<LinkRequest | null>(null);
  const [items, setItems] = useState<Item[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ bad?: boolean; text: string } | null>(null);

  useEffect(() => {
    const take = () =>
      call<string | null>("take_link").then(
        (url) => {
          const next = url ? parseLink(url) : null;
          if (next) setRequest(next);
        },
        () => {},
      );
    void take();
    if (!isTauri) return;
    const off = listen("deep-link", () => void take());
    return () => void off.then((stop) => stop());
  }, []);

  // names and pictures come from GameBanana itself, never from the link
  useEffect(() => {
    if (!request) return;
    let stale = false;
    setItems(null);
    setNote(null);
    void Promise.all(
      request.ids.map((id) =>
        call<ModDetails>("mod_details", { id }).then(
          (d): Item => ({ id, name: d.summary.name, thumbnail: d.images[0] ?? null }),
          () => null,
        ),
      ),
    ).then((list) => {
      if (stale) return;
      const found = list.filter((x): x is Item => !!x);
      setItems(found);
      if (found.length < request.ids.length) setNote({ bad: true, text: t("link.missing", { count: request.ids.length - found.length }) });
    });
    return () => {
      stale = true;
    };
  }, [request, t]);

  if (!request) return <Leave>{null}</Leave>;

  const install = async () => {
    setBusy(true);
    try {
      const r = await call<Installed>("pack_install", { name: request.name || t("link.defaultName"), mods: items!.map((m) => ({ id: m.id, fileId: null, name: m.name, version: null })) });
      setNote({ bad: r.failed.length > 0, text: [t("community.installed", { name: r.profile, queued: r.queued, already: r.already }), r.failed.length ? t("community.failed", { list: r.failed.join(", ") }) : ""].join(" ") });
      setItems([]);
      onInstalled();
    } catch (e) {
      setNote({ bad: true, text: String(e) });
    }
    setBusy(false);
  };

  return (
    <Leave>
      <div className="scrim scrim-top" />
      <div className="modal-wrap modal-wrap-top">
      <Dialog className="cm-link" label={t("link.title")} onClose={() => !busy && setRequest(null)}>
        <h2>{t("link.title")}</h2>
        {items === null && <p className="note">{t("community.loading")}</p>}
        {!!items?.length && (
          <ul>
            {items.map((m) => (
              <li key={m.id}>
                {m.thumbnail ? <img src={m.thumbnail} alt="" /> : <span />}
                <span>{m.name}</span>
              </li>
            ))}
          </ul>
        )}
        {note && <p className={note.bad ? "note note-warn" : "note"}>{note.text}</p>}
        <div className="cm-actions">
          {!!items?.length && (
            <button className="btn btn-primary" disabled={busy} onClick={() => void install()}>
              {t("community.install")} ({items.length})
            </button>
          )}
          <button className="btn" disabled={busy} onClick={() => setRequest(null)}>
            {items && !items.length ? t("link.done") : t("link.cancel")}
          </button>
        </div>
      </Dialog>
      </div>
    </Leave>
  );
}
