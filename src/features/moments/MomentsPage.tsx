import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import Confirm, { type ConfirmState } from "../../components/Confirm";
import Icon from "../../components/Icons";
import { call, isTauri } from "../../lib/api";
import { formatBytes, humanizeError } from "../../lib/format";

type Config = { on: boolean; kills: boolean; deaths: boolean; assists: boolean; light?: boolean; folder: string | null };
type Status = { recording: boolean; hardware: boolean; sound: boolean; waiting: number; no_log: boolean; error: string | null };
type State = Config & { status: Status; mod_ready: boolean; mod_old: boolean };
type Clip = { name: string; date: string; kills: number; deaths: number; assists: number; size: number };

export default function MomentsPage({ gameFound, gameRunning, onModInstalled }: { gameFound: boolean; gameRunning: boolean; onModInstalled: () => void }) {
  const { t, i18n } = useTranslation();
  const [st, setSt] = useState<State | null>(null);
  const [clips, setClips] = useState<Clip[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);

  const load = useCallback(async () => {
    try {
      const [s, c] = await Promise.all([call<State>("moments_state"), call<Clip[]>("moments_clips")]);
      setSt(s);
      setClips(c);
    } catch (e) {
      setError(humanizeError(t, e));
    }
  }, [t]);
  useEffect(() => {
    void load();
    if (!isTauri) return;
    const off = listen("moments-changed", () => void load());
    return () => void off.then((f) => f());
  }, [load, gameRunning]);

  const run = async (job: () => Promise<unknown>) => {
    setBusy(true);
    setError(null);
    try {
      await job();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
      void load();
    }
  };
  const pickFolder = async (): Promise<string | null> => {
    if (!isTauri) return "D:\\Clips";
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ directory: true, multiple: false, defaultPath: st?.folder ?? undefined });
    return typeof picked === "string" ? picked : null;
  };
  const save = (patch: Partial<Config>) => {
    if (!st) return;
    const { on, kills, deaths, assists, light, folder } = { ...st, ...patch };
    return call("moments_save", { config: { on, kills, deaths, assists, light: !!light, folder } });
  };
  const toggle = () =>
    void run(async () => {
      if (!st) return;
      // the first time the player says where the videos go
      const folder = st.folder ?? (await pickFolder());
      if (folder) await save({ on: !st.on, folder });
    });
  const changeFolder = () =>
    void run(async () => {
      const folder = await pickFolder();
      if (folder) await save({ folder });
    });
  const installMod = () =>
    void run(async () => {
      await call("moments_install_mod");
      onModInstalled();
    });
  const remove = (c: Clip) =>
    setConfirm({ title: t("moments.deleteTitle"), text: t("moments.deleteText"), confirm: t("moments.delete"), danger: true, onConfirm: () => (setConfirm(null), void run(() => call("moments_delete", { name: c.name }))) });

  const s = st?.status;
  const what = (c: Clip) => [c.kills > 0 && t("moments.nKills", { count: c.kills }), c.deaths > 0 && t("moments.nDeaths", { count: c.deaths }), c.assists > 0 && t("moments.nAssists", { count: c.assists })].filter(Boolean).join(", ");
  const when = (c: Clip) => {
    const d = new Date(c.date.replace(" ", "T"));
    return Number.isNaN(d.getTime()) ? c.date : d.toLocaleString(i18n.language, { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
  };
  const now = !st?.on ? t("moments.stateOff") : s?.recording ? (s.waiting > 0 ? t("moments.stateWaiting", { count: s.waiting }) : t("moments.stateOn")) : t("moments.stateIdle");

  return (
    <section className="view">
      <header className="view-head">
        <h1 className="view-title">{t("moments.title")}</h1>
        <p className="view-sub">{t("moments.subtitle")}</p>
      </header>
      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="ch-layout">
        <div className="ch-side">
          <p className={`mo-state ${s?.recording ? "mo-live" : ""}`} role="status">
            <span className="mo-dot" aria-hidden="true" />
            {now}
          </p>
          <button type="button" className={`btn ${st?.on ? "" : "btn-primary"}`} disabled={busy || !st} onClick={toggle}>
            {t(st?.on ? "moments.turnOff" : "moments.turnOn")}
          </button>
          {st && !st.mod_ready && (
            <>
              <p className="note note-warn">{t(st.mod_old ? "moments.oldMod" : "moments.needMod")}</p>
              <button type="button" className="btn" disabled={busy || !gameFound || gameRunning} onClick={installMod}>
                {t(st.mod_old ? "moments.updateMod" : "moments.installMod")}
              </button>
              {gameRunning && <p className="note">{t("moments.closeGame")}</p>}
            </>
          )}
          {s?.no_log && <p className="note note-warn">{t("moments.noLog")}</p>}
          {s?.recording && !s.hardware && <p className="note note-warn">{t("moments.noHardware")}</p>}
          {s?.recording && !s.sound && <p className="note note-warn">{t("moments.noSound")}</p>}
          {s?.error && <p className="note note-warn">{s.error === "moments_memory" ? t("moments.noMemory") : t("moments.failed", { message: s.error })}</p>}
          <p className="note">{t("moments.about")}</p>
        </div>

        <div className="ch-main">
          <section className="block">
            <h2 className="block-title">{t("moments.what")}</h2>
            {(["kills", "deaths", "assists"] as const).map((k) => (
              <label key={k} className="check">
                <input type="checkbox" disabled={busy || !st} checked={!!st?.[k]} onChange={(e) => void run(async () => save({ [k]: e.target.checked }))} />
                <span>{t(`moments.${k}`)}</span>
              </label>
            ))}
            <label className="check" title={t("moments.lightHint")}>
              <input type="checkbox" disabled={busy || !st} checked={!!st?.light} onChange={(e) => void run(async () => save({ light: e.target.checked }))} />
              <span>{t("moments.light")}</span>
            </label>
            <h2 className="block-title">{t("moments.folder")}</h2>
            <div className="row">
              <span className="mo-path" title={st?.folder ?? undefined}>{st?.folder ?? t("moments.noFolder")}</span>
              <button type="button" className="btn" disabled={busy || !st} onClick={changeFolder}>
<Icon name="library" size={16} /> {t("moments.change")}
</button>
              {st?.folder && (
                <button type="button" className="btn" onClick={() => void run(() => call("moments_open_folder"))}>
<Icon name="library" size={16} /> {t("moments.openFolder")}
</button>
              )}
            </div>
          </section>
          <section className="block">
            <h2 className="block-title">{t("moments.clips")}</h2>
            {clips.length === 0 ? (
              <p className="note">{t("moments.empty")}</p>
            ) : (
              <ul className="mo-list">
                {clips.map((c) => (
                  <li key={c.name}>
                    <button type="button" className="mo-clip" onClick={() => void run(() => call("moments_open", { name: c.name }))}>
                      <Icon name="video" size={18} />
                      <b>{what(c) || t("moments.clip")}</b>
                      <span>{when(c)}</span>
                      <span>{formatBytes(c.size)}</span>
                    </button>
                    <button type="button" className="btn-icon" aria-label={`${t("moments.delete")}: ${when(c)}`} title={t("moments.delete")} onClick={() => remove(c)}>
                      <Icon name="trash" size={14} />
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </section>
        </div>
      </div>
      {confirm && <Confirm state={confirm} onCancel={() => setConfirm(null)} />}
    </section>
  );
}
