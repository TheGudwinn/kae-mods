import { useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";

/** Puts a mod on a given place of the load order: the way to do it without dragging. */
export default function PositionDialog({ name, now, count, onClose, onMove }: { name: string; now: number; count: number; onClose: () => void; onMove: (place: number) => void }) {
  const { t } = useTranslation();
  const [value, setValue] = useState(String(now));
  const n = Number(value);
  const ok = Number.isInteger(n) && n >= 1 && n <= count;
  return (
    <>
      <div className="scrim" />
      <div className="modal-wrap" onClick={onClose}>
        <Dialog className="pick" label={t("library.placeTitle", { name })} onClose={onClose}>
          <form
            className="place-form"
            onSubmit={(e) => {
              e.preventDefault();
              if (!ok) return;
              onMove(n);
              onClose();
            }}
          >
            <h2 className="pick-title">{t("library.placeTitle", { name })}</h2>
            <p className="note">{t("library.placeText")}</p>
            <label className="field-row">
              <span>{t("library.placeLabel", { count })}</span>
              <input className="field" type="number" min={1} max={count} value={value} data-first aria-invalid={!ok} onChange={(e) => setValue(e.target.value)} />
            </label>
            <div className="confirm-actions">
              <button type="button" className="btn btn-quiet" onClick={onClose}>
                {t("library.cancel")}
              </button>
              <button type="submit" className="btn btn-primary" disabled={!ok || n === now}>
                {t("library.placeMove")}
              </button>
            </div>
          </form>
        </Dialog>
      </div>
    </>
  );
}
