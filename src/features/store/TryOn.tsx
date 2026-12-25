import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import Dialog from "../../components/Dialog";
import Icon from "../../components/Icons";
import Select from "../../components/Select";
import { call, isTauri, type ModFile, type TrySkin } from "../../lib/api";
import { formatBytes, humanizeError } from "../../lib/format";
import { heroOfCode } from "../../lib/heroes";
import HeroViewer from "../skins/HeroViewer";

type Props = {
  modId: string;
  name: string;
  file: ModFile;
  /** Missing when the mod is installed or already on its way. */
  onInstall?: () => void;
  onClose: () => void;
};

/** A skin on its hero before it is installed: the file goes to a folder of the launcher, not to the game. */
export default function TryOn({ modId, name, file, onInstall, onClose }: Props) {
  const { t } = useTranslation();
  const [skins, setSkins] = useState<TrySkin[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ downloaded: number; total: number | null } | null>(null);
  const [picked, setPicked] = useState(0);
  const [attempt, setAttempt] = useState(0);
  const keep = useRef(false);

  useEffect(() => {
    let gone = false;
    const run = Date.now() * 100 + Math.floor(Math.random() * 100);
    setSkins(null);
    setError(null);
    setProgress(null);
    const unlisten = isTauri
      ? listen<{ run: number; downloaded: number; total: number | null }>("try-progress", (ev) => {
          if (!gone && ev.payload.run === run) setProgress(ev.payload);
        })
      : null;
    call<TrySkin[]>("try_skin", { run, modId, fileId: file.id }).then(
      (r) => !gone && setSkins(r ?? []),
      (e) => !gone && setError(String(e)),
    );
    return () => {
      gone = true;
      void unlisten?.then((off) => off());
      void call("end_try_skin", { run, keep: keep.current }).catch(() => {});
    };
  }, [modId, file.id, attempt]);

  // one choice per hero and file; folders that are not a hero of the game cannot be drawn
  const choices = (skins ?? []).flatMap((s) => {
    const seen = new Set<string>();
    return s.heroes.flatMap((h) => {
      const hero = heroOfCode(h.code);
      if (!hero || seen.has(hero.name)) return [];
      seen.add(hero.name);
      return [{ addon: s.addon, file: s.file, hero, code: h.code }];
    });
  });
  const shown = choices[picked] ?? choices[0];
  const manyFiles = new Set(choices.map((c) => c.file)).size > 1;
  const total = progress?.total ?? file.size;
  const pct = progress && total ? Math.min(100, Math.round((progress.downloaded / total) * 100)) : null;
  const title = t("tryOn.title", { name });

  return (
    <>
      <div className="scrim scrim-top" />
      <div className="modal-wrap modal-wrap-top" onClick={onClose}>
        <Dialog className="pick try-on" label={title} onClose={onClose}>
          <header className="try-head">
            <h2 className="pick-title">{title}</h2>
            <button type="button" className="btn-icon" onClick={onClose} aria-label={t("drawer.close")} title={t("drawer.close")}>
              <Icon name="close" size={18} />
            </button>
          </header>
          <p className="note">{t("tryOn.text")}</p>
          {choices.length > 1 && (
            <Select
              value={String(choices.indexOf(shown))}
              label={t("tryOn.choose")}
              options={choices.map((c, i) => ({ value: String(i), label: manyFiles ? `${c.hero.name} · ${c.file}` : c.hero.name }))}
              onChange={(v) => setPicked(Number(v))}
            />
          )}
          {shown ? (
            <HeroViewer key={shown.addon} hero={shown.hero.codes[0]} codes={[shown.code, ...shown.hero.codes]} addon={shown.addon} trial />
          ) : (
            <div className="try-wait">
              {error ? (
                <p role="alert">{humanizeError(t, error)}</p>
              ) : skins ? (
                <p role="status">{t("tryOn.none")}</p>
              ) : (
                <>
                  <p role="status">{pct === 100 ? t("tryOn.reading") : t("tryOn.loading", { size: formatBytes(file.size) })}</p>
                  <div className="try-bar" role="progressbar" aria-label={t("tryOn.loading", { size: formatBytes(file.size) })} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? 0}>
                    <i style={{ transform: `scaleX(${(pct ?? 0) / 100})` }} />
                  </div>
                </>
              )}
            </div>
          )}
          <div className="confirm-actions">
            {error && (
              <button type="button" className="btn" onClick={() => setAttempt((n) => n + 1)}>
                {t("drawer.retry")}
              </button>
            )}
            <button type="button" className="btn" onClick={onClose}>
              {t("drawer.close")}
            </button>
            {onInstall && (
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => {
                  keep.current = true;
                  onInstall();
                }}
              >
                {t("drawer.install")}
              </button>
            )}
          </div>
        </Dialog>
      </div>
    </>
  );
}
