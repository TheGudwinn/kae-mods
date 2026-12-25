import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { background } from "../../lib/background";
import { humanizeError } from "../../lib/format";

/** What the launcher does after its window is closed. */
export default function Background() {
  const { t } = useTranslation();
  const b = background.use();
  const [start, setStart] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    void call<boolean>("autostart").then((v) => setStart(!!v), () => {});
  }, []);
  const autostart = async (on: boolean) => {
    setError("");
    try {
      await call("set_autostart", { on });
      setStart(on);
    } catch (e) {
      setError(humanizeError(t, e));
    }
  };
  const stay = (on: boolean) => {
    background.set((v) => ({ ...v, on }));
    if (!on && start) void autostart(false); // it would only open the window at every start of Windows
  };
  return (
    <fieldset className="block">
      <legend>{t("background.title")}</legend>
      <p className="note">{t("background.hint")}</p>
      <label className="check">
        <input type="checkbox" checked={b.on} onChange={(e) => stay(e.target.checked)} />
        <span>{t("background.on")}</span>
      </label>
      <label className="check">
        <input type="checkbox" checked={b.on && b.update} disabled={!b.on} onChange={(e) => background.set((v) => ({ ...v, update: e.target.checked }))} />
        <span>{t("background.update")}</span>
      </label>
      <label className="check">
        <input type="checkbox" checked={b.on && start} disabled={!b.on} onChange={(e) => void autostart(e.target.checked)} />
        <span>{t("background.start")}</span>
      </label>
      {error && <p className="note note-warn" role="alert">{error}</p>}
    </fieldset>
  );
}
