// "To the launcher" on kaemods.cc opens kaemods://install?ids=…&name=…: show what it asks for,
// and install only after the player agrees. A 1-click link of GameBanana asks for one file of one mod.
import Leave from "../../components/Leave";
import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import { call, isTauri, type Mod, type ModDetails, type ModFile } from "../../lib/api";
import { isSound } from "../../lib/openmod";
import { parseLink, squadLink, type LinkRequest } from "./link";
import "./community.css";

interface Installed { profile: string; queued: number; already: number; failed: string[] }
type Item = { id: string; name: string; thumbnail: string | null; mod: Mod; file: ModFile | null; old: boolean };

export default function LinkInstall({ onInstalled, onSquad, onFile }: { onInstalled: () => void; onSquad: (id: string) => void; onFile: (mod: Mod, fileId: string, flagged: boolean) => void }) {
  const { t } = useTranslation();
  const [request, setRequest] = useState<LinkRequest | null>(null);
  const [items, setItems] = useState<Item[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ bad?: boolean; text: string } | null>(null);

  const toSquad = useRef(onSquad);
  toSquad.current = onSquad;
  useEffect(() => {
    const take = () =>
      call<string | null>("take_link").then(
        (url) => {
          const squad = url && squadLink(url);
          if (squad) return toSquad.current(squad);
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
          (d): Item => {
            const file = d.files.find((f) => f.id === request.fileId);
            const old = d.old_files?.find((f) => f.id === request.fileId);
            return { id, name: d.summary.name, thumbnail: d.images[0] ?? null, mod: d.summary, file: file ?? old ?? null, old: !file && !!old };
          },
          () => null,
        ),
      ),
    ).then((list) => {
      if (stale) return;
      const found = list.filter((x): x is Item => !!x);
      if (request.fileId && found[0] && !found[0].file) {
        setItems([]);
        setNote({ bad: true, text: t("link.fileGone", { name: found[0].name }) });
        return;
      }
      setItems(found);
      if (found.length < request.ids.length) setNote({ bad: true, text: t("link.missing", { count: request.ids.length - found.length }) });
    });
    return () => {
      stale = true;
    };
  }, [request, t]);

  if (!request) return <Leave>{null}</Leave>;

  const install = async () => {
    const one = items?.[0];
    if (request.fileId && one?.file) {
      setRequest(null);
      onFile(one.mod, one.file.id, !one.file.av_clean);
      return;
    }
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

  const title = t(!request.fileId ? (request.ids.every(isSound) ? "link.titleSounds" : "link.title") : isSound(request.ids[0]) ? "link.titleSound" : "link.titleFile");
  return (
    <Leave>
      <div className="scrim scrim-top" />
      <div className="modal-wrap modal-wrap-top">
      <Dialog className="cm-link" label={title} onClose={() => !busy && setRequest(null)}>
        <h2>{title}</h2>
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
        {!!items?.[0]?.file && <p className="note">{t("link.file", { name: items[0].file.name })}</p>}
        {!!items?.[0]?.old && <p className="note note-warn">{t("link.oldFile")}</p>}
        {note && <p className={note.bad ? "note note-warn" : "note"}>{note.text}</p>}
        <div className="cm-actions">
          {!!items?.length && (
            <button className="btn btn-primary" disabled={busy} onClick={() => void install()}>
              {t("community.install")}
              {!request.fileId && ` (${items.length})`}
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
