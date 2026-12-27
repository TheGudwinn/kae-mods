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
  /** The cover of a side; `null` stands for the mod the window is about. */
  picture: (key: string | null) => React.ReactNode;
  /** Only our own mods can change places. */
  canPlace: (other: string) => boolean;
  /** Puts `winner` right above `loser`; `null` stands for the mod the window is about. */
  onPrefer: (winner: string | null, loser: string | null) => void;
  /** Switches a mod off; `null` stands for the mod the window is about. */
  onDisable: (key: string | null) => void;
  onClose: () => void;
};

export default function ConflictDialog({ name, list, locked, lockedText, picture, canPlace, onPrefer, onDisable, onClose }: Props) {
  const { t } = useTranslation();
  return (
    <>
      <div className="scrim" />
      <div className="modal-wrap" onClick={onClose}>
        <Dialog className="pick clash" label={t("conflict.title", { name })} onClose={onClose}>
          <h2 className="pick-title">{t("conflict.title", { name })}</h2>
          <p className="note">{t("conflict.text")}</p>
          <ul className="clash-list">
            {list.map((c) => {
              // the two mods side by side, the one the game takes first
              const sides: { key: string | null; title: string }[] = [{ key: null, title: name }, { key: c.key, title: c.title }];
              if (!c.wins) sides.reverse();
              const [top, under] = sides;
              return (
                <li key={`${c.key}-${c.wins}`}>
                  <div className="clash-pair">
                    {sides.map((side) => (
                      <div key={side.key ?? "this"} className="clash-side" data-top={side === top}>
                        <span className="clash-pic">{picture(side.key)}</span>
                        <b title={side.title}>{side.title}</b>
                        <small>{side === top ? t("conflict.inGame") : t("conflict.hidden", { count: c.count })}</small>
                        {side === under && canPlace(c.key) && (
                          <button type="button" className="btn btn-sm btn-primary" disabled={locked} title={locked ? lockedText : undefined} onClick={() => (side.key === null ? onPrefer(null, c.key) : onPrefer(c.key, null))}>
                            {t("conflict.showThis")}
                          </button>
                        )}
                        <button type="button" className="btn btn-sm btn-quiet" disabled={locked} title={locked ? lockedText : undefined} onClick={() => onDisable(side.key)}>
                          {t("conflict.disable")}
                        </button>
                      </div>
                    ))}
                  </div>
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
                </li>
              );
            })}
          </ul>
          <div className="confirm-actions">
            <button type="button" className="btn" data-first onClick={onClose}>
              {t("conflict.close")}
            </button>
          </div>
        </Dialog>
      </div>
    </>
  );
}
