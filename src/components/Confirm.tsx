import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { useModal } from "../lib/modal";

export type ConfirmState = {
  title: string;
  text?: string;
  /** Extra lines under the text, e.g. what exactly will change. */
  details?: string[];
  confirm: string;
  danger?: boolean;
  /** A second way to go on, next to the main one. */
  alt?: { label: string; onClick: () => void };
  onConfirm: () => void;
};

/** A small dialog that asks before something that is hard to take back. Escape and the backdrop cancel. */
export default function Confirm({ state, onCancel }: { state: ConfirmState; onCancel: () => void }) {
  const { t } = useTranslation();
  const box = useRef<HTMLElement>(null);
  const [closing, setClosing] = useState(false);
  const shut = useRef(() => {});
  shut.current = () => {
    if (closing) return;
    setClosing(true);
    window.setTimeout(onCancel, 170);
  };

  useModal(box, () => shut.current());

  return (
    <>
      <div className={`scrim scrim-top ${closing ? "is-closing" : ""}`} onClick={() => shut.current()} />
      <div className={`modal-wrap modal-wrap-top ${closing ? "is-closing" : ""}`} onClick={() => shut.current()}>
        <section ref={box} className="confirm" role="alertdialog" aria-modal="true" aria-labelledby="confirm-title" onClick={(e) => e.stopPropagation()}>
          <h2 id="confirm-title">{state.title}</h2>
          {state.text && <p>{state.text}</p>}
          {state.details && state.details.length > 0 && (
            <ul className="confirm-list">
              {state.details.map((d) => (
                <li key={d}>{d}</li>
              ))}
            </ul>
          )}
          <div className="confirm-actions">
            {/* Enter must not delete anything by itself */}
            <button data-first={state.danger || undefined} className="btn btn-quiet" onClick={() => shut.current()}>
              {t("confirm.cancel")}
            </button>
            {state.alt && (
              <button
                className="btn"
                onClick={() => {
                  state.alt?.onClick();
                  shut.current();
                }}
              >
                {state.alt.label}
              </button>
            )}
            <button
              data-first={!state.danger || undefined}
              className={`btn ${state.danger ? "btn-danger-solid" : "btn-primary"}`}
              onClick={() => {
                state.onConfirm();
                shut.current();
              }}
            >
              {state.confirm}
            </button>
          </div>
        </section>
      </div>
    </>
  );
}
