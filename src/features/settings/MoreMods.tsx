import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";

/** Room for more than 99 switched-on files: a second mods folder the game is told about. */
export default function MoreMods() {
  const { t } = useTranslation();
  const [on, setOn] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  useEffect(() => {
    void call<boolean>("second_folder").then((v) => setOn(!!v), () => setOn(false));
  }, []);
  const change = async (next: boolean) => {
    setBusy(true);
    setError("");
    try {
      await call("set_second_folder", { on: next });
      setOn(next);
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
    }
  };
  if (on === null) return null;
  return (
    <section className="block">
      <h2 className="block-title">{t("moreMods.title")}</h2>
      <p className="note">{t("moreMods.hint")}</p>
      <label className="check">
        <input type="checkbox" checked={on} disabled={busy} onChange={(e) => void change(e.target.checked)} />
        <span>{t("moreMods.on")}</span>
      </label>
      {error && <p className="note note-warn" role="alert">{error}</p>}
    </section>
  );
}
