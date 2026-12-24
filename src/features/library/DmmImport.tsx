import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import { call } from "../../lib/api";
import type { Crosshair } from "../../lib/crosshair";
import { humanizeError } from "../../lib/format";

export type DmmFate = "on" | "off" | "already" | "no_files" | "variants" | "unusable" | "no_slot" | "other_folder";
export type DmmPreview = {
  mods: { id: string; name: string; fate: DmmFate }[];
  builds: { name: string; count: number }[];
  favorites: string[];
  randomizer: string[];
  crosshairs: Crosshair[];
  dmm_running: boolean;
  game_running: boolean;
};
export type DmmChoice = { mods: boolean; builds: boolean; favorites: boolean; crosshairs: boolean; randomizer: boolean };

const SKIPPED: DmmFate[] = ["no_slot", "variants", "unusable", "other_folder", "no_files"];

/** Shows what Deadlock Mod Manager has and lets the player choose what to take over. Nothing changes before the button. */
export default function DmmImport({ onClose, onImport }: { onClose: () => void; onImport: (p: DmmPreview, choice: DmmChoice) => void }) {
  const { t } = useTranslation();
  const [p, setP] = useState<DmmPreview | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [choice, setChoice] = useState<DmmChoice>({ mods: true, builds: true, favorites: true, crosshairs: true, randomizer: true });

  useEffect(() => {
    let stale = false;
    setError(null);
    call<DmmPreview | null>("dmm_preview").then(
      (r) => !stale && setP(r ?? null),
      (e) => !stale && setError(humanizeError(t, e)),
    );
    return () => {
      stale = true;
    };
  }, [t, attempt]);

  const count = (f: DmmFate) => p?.mods.filter((m) => m.fate === f).length ?? 0;
  const on = count("on");
  const off = count("off");
  const rows: { key: keyof DmmChoice; n: number; text: string }[] = p
    ? [
        { key: "mods", n: on + off, text: t("dmm.mods", { on, off }) },
        { key: "builds", n: p.builds.length, text: t("dmm.builds", { list: p.builds.map((b) => `${b.name} (${b.count})`).join(", ") }) },
        { key: "favorites", n: p.favorites.length, text: t("dmm.favorites", { n: p.favorites.length }) },
        { key: "crosshairs", n: p.crosshairs.length, text: t("dmm.crosshairs", { n: p.crosshairs.length }) },
        { key: "randomizer", n: p.randomizer.length, text: t("dmm.randomizer", { n: p.randomizer.length }) },
      ]
    : [];
  const wait = p?.dmm_running ? t("dmm.closeDmm") : p?.game_running ? t("dmm.closeGame") : null;
  const any = rows.some((r) => r.n > 0 && choice[r.key]);

  return (
    <>
      <div className="scrim" />
      <div className="modal-wrap" onClick={onClose}>
        <Dialog className="pick dmm" label={t("dmm.title")} onClose={onClose}>
          <h2 className="pick-title">{t("dmm.title")}</h2>
          {error && <p className="form-error">{error}</p>}
          {p === undefined && !error && <p className="note" role="status">{t("dmm.reading")}</p>}
          {p === null && <p className="note">{t("dmm.notFound")}</p>}
          {p && (
            <>
              <p className="note">{t("dmm.text")}</p>
              <div className="dmm-rows">
                {rows.map((r) => (
                  <label key={r.key} className="check">
                    <input type="checkbox" disabled={r.n === 0} checked={r.n > 0 && choice[r.key]} onChange={(e) => setChoice({ ...choice, [r.key]: e.target.checked })} />
                    <span>{r.n > 0 ? r.text : t(`dmm.none_${r.key}`)}</span>
                  </label>
                ))}
              </div>
              {count("already") > 0 && <p className="note">{t("dmm.already", { n: count("already") })}</p>}
              {SKIPPED.filter((f) => count(f) > 0).map((f) => (
                <details key={f} className="dmm-skipped">
                  <summary>{t(`dmm.skip_${f}`, { n: count(f) })}</summary>
                  <ul>
                    {p.mods.filter((m) => m.fate === f).map((m) => (
                      <li key={m.id}>{m.name}</li>
                    ))}
                  </ul>
                </details>
              ))}
              <p className="note note-warn">{t("dmm.after")}</p>
              {wait && <p className="form-error" role="alert">{wait}</p>}
            </>
          )}
          <div className="confirm-actions">
            <button type="button" className="btn btn-quiet" onClick={onClose}>
              {t(p ? "library.cancel" : "drawer.close")}
            </button>
            {(wait || error) && (
              <button type="button" className="btn btn-primary" onClick={() => setAttempt((n) => n + 1)}>
                {t("dmm.again")}
              </button>
            )}
            {p && !wait && (
              <button type="button" className="btn btn-primary" disabled={!any} onClick={() => (onImport(p, choice), onClose())}>
                {t("dmm.go")}
              </button>
            )}
          </div>
        </Dialog>
      </div>
    </>
  );
}
