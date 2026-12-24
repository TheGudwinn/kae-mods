import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";

/** What one mod shares with another: who wins and for which files. */
export type ConflictWith = {
  /** Key of the other mod's row in the library. */
  key: string;
  title: string;
  /** This mod's files are the ones the game takes. */
  wins: boolean;
  count: number;
  files: string[];
};

type Props = {
  name: string;
  list: ConflictWith[];
  locked: boolean;
  /** Why the buttons are off. */
  lockedText?: string;
  /** Only our own mods can change places. */
  canPlace: (other: string) => boolean;
  /** Puts `winner` right above `loser`; `null` stands for the mod the window is about. */
  onPrefer: (winner: string | null, loser: string | null) => void;
  /** Switches a mod off; `null` stands for the mod the window is about. */
  onDisable: (key: string | null) => void;
  onClose: () => void;
};

export default function ConflictDialog({ name, list, locked, lockedText, canPlace, onPrefer, onDisable, onClose }: Props) {
  const { t } = useTranslation();
  return (
    <>
      <div className="scrim" />
      <div className="modal-wrap" onClick={onClose}>
        <Dialog className="pick clash" label={t("conflict.title", { name })} onClose={onClose}>
          <h2 className="pick-title">{t("conflict.title", { name })}</h2>
          <p className="note">{t("conflict.text")}</p>
          <ul className="clash-list">
            {list.map((c) => (
              <li key={`${c.key}-${c.wins}`}>
                <b>{t(c.wins ? "conflict.wins" : "conflict.loses", { name: c.title })}</b>
                <details>
                  <summary>{t("conflict.files", { count: c.count })}</summary>
                  <ul className="paths">
                    {c.files.map((f) => (
                      <li key={f} title={f}>
                        {f}
                      </li>
                    ))}
                    {c.count > c.files.length && <li className="paths-more">{t("library.peekMore", { count: c.count - c.files.length })}</li>}
                  </ul>
                </details>
                <div className="row">
                  {canPlace(c.key) && (
                    <button type="button" className="btn btn-sm" disabled={locked} title={locked ? lockedText : undefined} onClick={() => (c.wins ? onPrefer(c.key, null) : onPrefer(null, c.key))}>
                      {t(c.wins ? "conflict.preferOther" : "conflict.preferThis")}
                    </button>
                  )}
                  <button type="button" className="btn btn-sm btn-quiet" disabled={locked} title={locked ? lockedText : undefined} onClick={() => onDisable(c.key)}>
                    {t("conflict.disableOther")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
          <div className="confirm-actions">
            <button type="button" className="btn btn-quiet" disabled={locked} title={locked ? lockedText : undefined} onClick={() => onDisable(null)}>
              {t("conflict.disableThis")}
            </button>
            <button type="button" className="btn btn-primary" data-first onClick={onClose}>
              {t("conflict.close")}
            </button>
          </div>
        </Dialog>
      </div>
    </>
  );
}
