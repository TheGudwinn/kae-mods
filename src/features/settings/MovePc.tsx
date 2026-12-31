import { useState } from "react";
import { useTranslation } from "react-i18next";
import { call, isTauri } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import { pack, readMove, unpack } from "../../lib/move";

/** Everything of one's own in one file, to be opened on another computer. */
export default function MovePc() {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState("");
  const run = async (f: () => Promise<string>) => {
    setBusy(true);
    setSaid("");
    try {
      setSaid(await f());
    } catch (e) {
      setSaid(humanizeError(t, String(e instanceof Error ? e.message : e)));
    } finally {
      setBusy(false);
    }
  };
  const filters = [{ name: "Kae Mods", extensions: ["kaemove"] }];
  const save = () =>
    run(async () => {
      const path = isTauri ? await (await import("@tauri-apps/plugin-dialog")).save({ defaultPath: "kae-mods.kaemove", filters }) : "kae-mods.kaemove";
      if (!path) return "";
      const file = await pack(`${t("settings.move.now")} ${new Date().toISOString().slice(0, 16).replace("T", " ")}`);
      await call("move_save", { path, text: JSON.stringify(file) });
      return t("settings.move.saved", { count: file.builds.length });
    });
  const open = () =>
    run(async () => {
      const path = isTauri ? await (await import("@tauri-apps/plugin-dialog")).open({ filters }) : "kae-mods.kaemove";
      if (typeof path !== "string") return "";
      const r = await unpack(readMove(await call<string>("move_read", { path })));
      // the lists read their storage at start
      window.setTimeout(() => location.reload(), 2500);
      return t(r.autoexec ? "settings.move.done" : "settings.move.doneNoCfg", { count: r.builds });
    });

  return (
    <section className="block">
      <h2 className="block-title">{t("settings.move.title")}</h2>
      <p className="note">{t("settings.move.text")}</p>
      <div className="actions">
        <button type="button" className="btn" disabled={busy} onClick={() => void save()}>
          {t("settings.move.save")}
        </button>
        <button type="button" className="btn" disabled={busy} onClick={() => void open()}>
          {t("settings.move.open")}
        </button>
      </div>
      {said && <p className="note" role="status">{said}</p>}
    </section>
  );
}
