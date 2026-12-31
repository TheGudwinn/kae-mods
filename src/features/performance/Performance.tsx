import Confirm from "../../components/Confirm";
import { Fold } from "../../components/Leave";
import Select from "../../components/Select";
import { useState } from "react";
import Autoexec from "./Autoexec";
import { useTranslation } from "react-i18next";
import { useGamePrefs } from "../../lib/prefs";
import { humanizeError } from "../../lib/format";
import { call, type GamePrefs } from "../../lib/api";
import { useEffect, useCallback } from "react";
import Icon from "../../components/Icons";

type Preset = { id: string; patch: Partial<GamePrefs> };

/** Ready-made sets of options; they only fill in the form, nothing is written until "Apply". */
const PRESETS: Preset[] = [
  { id: "default", patch: { fps_max: 0, vsync: "default", show_fps: false, no_focus_sleep: false, high_priority: false, api: "default" } },
  { id: "smooth", patch: { fps_max: 144, vsync: "off", no_focus_sleep: true, high_priority: true, api: "default" } },
  { id: "weak", patch: { fps_max: 60, vsync: "on", no_focus_sleep: false, high_priority: false, api: "dx11" } },
];

function OwnSettings() {
  const { t } = useTranslation();
  const { prefs, setPrefs, save, dirty } = useGamePrefs();
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!prefs) return null;

  const put = (patch: Partial<GamePrefs>) => {
    setNote(false);
    setPrefs({ ...prefs, ...patch });
  };
  const fpsBad = prefs.fps_max !== 0 && (prefs.fps_max < 30 || prefs.fps_max > 1000);

  const apply = async () => {
    setBusy(true);
    try {
      await save(prefs);
      setError(null);
      setNote(true);
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <>
      <section className="block">
        <h2 className="block-title">{t("performance.presets")}</h2>
        <div className="row">
          {PRESETS.map((p) => (
            <button key={p.id} className="btn" onClick={() => put(p.patch)} title={t(`performance.preset_${p.id}_hint`)}>
              {t(`performance.preset_${p.id}`)}
            </button>
          ))}
        </div>
      </section>

      <section className="block">
        <h2 className="block-title">{t("performance.fps")}</h2>
        <label className="field-row">
          <span>{t("performance.fpsMax")}</span>
          <input
            className="field"
            type="number"
            min={0}
            max={1000}
            value={prefs.fps_max || ""}
            placeholder={t("performance.off")}
            aria-invalid={fpsBad}
            onChange={(e) => put({ fps_max: e.target.value === "" ? 0 : Math.round(Number(e.target.value)) })}
          />
        </label>
        {fpsBad && <p className="form-error">{t("performance.fpsRange")}</p>}
        <label className="field-row">
          <span>{t("performance.vsync")}</span>
          <Select
            label={t("performance.vsync")}
            value={prefs.vsync}
            onChange={(v) => put({ vsync: v as GamePrefs["vsync"] })}
            options={[
              { value: "default", label: t("performance.byGame") },
              { value: "on", label: t("performance.on") },
              { value: "off", label: t("performance.offVsync") },
            ]}
          />
        </label>
        <label className="check">
          <input type="checkbox" checked={prefs.show_fps} onChange={(e) => put({ show_fps: e.target.checked })} />
          <span>{t("performance.showFps")}</span>
        </label>
        <label className="check">
          <input type="checkbox" checked={prefs.no_focus_sleep} onChange={(e) => put({ no_focus_sleep: e.target.checked })} />
          <span>{t("performance.noFocusSleep")}</span>
        </label>
        <p className="note">{t("performance.autoexecNote")}</p>
      </section>

      <section className="block">
        <h2 className="block-title">{t("performance.launch")}</h2>
        <label className="field-row">
          <span>{t("performance.api")}</span>
          <Select
            label={t("performance.api")}
            value={prefs.api}
            onChange={(v) => put({ api: v as GamePrefs["api"] })}
            options={[
              { value: "default", label: t("performance.byGame") },
              { value: "dx11", label: "DirectX 11" },
              { value: "vulkan", label: "Vulkan" },
            ]}
          />
        </label>
        <label className="check">
          <input type="checkbox" checked={prefs.high_priority} onChange={(e) => put({ high_priority: e.target.checked })} />
          <span>{t("performance.high")}</span>
        </label>
        <p className="note">{t("performance.launchNote")}</p>
      </section>

      {error && <p className="form-error">{error}</p>}
      <div className="row">
        <button className="btn btn-primary" disabled={!dirty || busy || fpsBad} onClick={() => void apply()}>
          {t("performance.apply")}
        </button>
        {note && <span className="note">{t("performance.applied")}</span>}
      </div>
    </>
  );
}

type PerfPreset = { id: string; name: string; settings: number; skipped: number };
type PerfStatus = { applied: string | null; name: string | null; settings: number; foreign: boolean };
type PerfState = { ready: PerfPreset[]; presets: PerfPreset[]; status: PerfStatus };

/** What is wrong, and the ready set that answers it. */
const TROUBLES = [["frames", "kae-frames"], ["fights", "kae-fights"], ["memory", "kae-memory"], ["weak", "kae-weak"], ["pretty", "kae-picture"]] as const;

function Configs() {
  const { t } = useTranslation();
  const [st, setSt] = useState<PerfState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [open, setOpen] = useState<string | null>(null);
  const [details, setDetails] = useState<[string, string][] | null>(null);
  const [name, setName] = useState("");
  const [text, setText] = useState("");
  const [added, setAdded] = useState<PerfPreset | null>(null);
  const [asking, setAsking] = useState<PerfPreset | null>(null);
  const [askFix, setAskFix] = useState(false);

  const load = useCallback(async () => {
    try {
      setSt(await call<PerfState>("perf_state"));
      setError(null);
    } catch (e) {
      setError(humanizeError(t, e));
    }
  }, [t]);
  useEffect(() => {
    void load();
  }, [load]);

  const [pick, setPick] = useState<string>(TROUBLES[0][1]);

  const run = async (id: string | null) => {
    setBusy(true);
    setAdded(null);
    try {
      await call("perf_apply", { id });
      await load();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
    }
  };

  // Takes the other manager's block out of gameinfo.gi (backed up, so the library's undo works too).
  const fix = async () => {
    setBusy(true);
    try {
      await call("perf_fix_foreign");
      setAskFix(false);
      await load();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
    }
  };

  const add = async (cmd: "perf_add" | "perf_keep_applied", args?: Record<string, unknown>) => {
    setBusy(true);
    setAdded(null);
    try {
      const p = await call<PerfPreset>(cmd, args);
      await load();
      setAdded(p);
      if (cmd === "perf_add") {
        setName("");
        setText("");
      }
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
    }
  };
  const addFile = async () => {
    try {
      const { open: pick } = await import("@tauri-apps/plugin-dialog");
      const path = await pick({ multiple: false, title: t("performance.addFile"), filters: [{ name: t("performance.files"), extensions: ["gi", "cfg", "txt"] }] });
      if (typeof path === "string") await add("perf_add", { name, path });
    } catch (e) {
      setError(humanizeError(t, e));
    }
  };
  const drop = async (id: string) => {
    setAdded(null);
    try {
      await call("perf_delete", { id });
      await load();
    } catch (e) {
      setError(humanizeError(t, e));
    }
  };

  const show = async (id: string) => {
    if (open === id) return setOpen(null);
    setOpen(id);
    setDetails(null);
    try {
      setDetails(await call<[string, string][]>("perf_details", { id }));
    } catch {
      setDetails([]);
    }
  };

  if (!st) return error ? <p className="form-error">{error}</p> : <p className="note">…</p>;
  const current = [...st.ready, ...st.presets].find((p) => p.id === st.status.applied);
  const title = (p: PerfPreset) => (st.ready.some((r) => r.id === p.id) ? t(`performance.ready.${p.id}.name`) : p.name);
  const card = (p: PerfPreset, ready: boolean) => {
    const applied = st.status.applied === p.id;
    return (
      <li key={p.id} className={`perf-card ${applied ? "perf-applied" : ""}`}>
        <div className="perf-name">{title(p)}</div>
        {ready && <p className="perf-text">{t(`performance.ready.${p.id}.text`)}</p>}
        <div className="slot-meta">
          {t("performance.settingsCount", { count: p.settings })}
          {p.skipped > 0 && ` · ${t("performance.skipped", { count: p.skipped })}`}
        </div>
        <div className="perf-actions">
          {!ready && (
            <button className="btn-icon" disabled={busy} onClick={() => setAsking(p)} aria-label={t("performance.delete")} title={t("performance.delete")}><Icon name="trash" size={16} /></button>
          )}
          <button className="btn btn-quiet" onClick={() => void show(p.id)} aria-expanded={open === p.id}>
            {t("performance.details")}
          </button>
          <button className="btn" disabled={busy || applied || st.status.foreign} onClick={() => void run(p.id)}>
            {applied ? t("performance.applied") : t("performance.apply")}
          </button>
        </div>
        <Fold open={open === p.id}>
          <div className="perf-details">
            {!details ? (
              "…"
            ) : (
              <ul className="paths">
                {details.map(([k, v]) => (
                  <li key={k}>
                    {k} = {v}
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Fold>
      </li>
    );
  };
  return (
    <>
      {error && <p className="form-error">{error}</p>}
      {st.status.foreign && (
        <div className="notice" role="note">
          <b>{t("performance.foreignTitle")}</b>
          <span>{t("performance.foreignText")}</span>
          {askFix ? (
            <div className="notice-fix">
              <span>{t("performance.fixAsk")}</span>
              <div className="row">
                <button className="btn btn-primary" disabled={busy} onClick={() => void fix()}>
                  {t("performance.fixDo")}
                </button>
                <button className="btn btn-quiet" disabled={busy} onClick={() => setAskFix(false)}>
                  {t("performance.fixCancel")}
                </button>
              </div>
            </div>
          ) : (
            <div className="row">
              <button className="btn btn-primary" disabled={busy} onClick={() => setAskFix(true)}>
                {t("performance.fix")}
              </button>
            </div>
          )}
        </div>
      )}
      <div className="perf-current">
        <div>
          <small>{t("performance.current")}</small>
          <div className="perf-current-name">{st.status.applied === null ? t("performance.none") : ((current && title(current)) ?? st.status.name ?? t("performance.unknownConfig"))}</div>
          {st.status.applied && <div className="slot-meta">{t("performance.settingsApplied", { count: st.status.settings })}</div>}
        </div>
        {st.status.applied !== null && (
          <div className="row">
            {!current && (
              <button className="btn" disabled={busy} onClick={() => void add("perf_keep_applied")}>
                {t("performance.keep")}
              </button>
            )}
            <button className="btn" disabled={busy || st.status.foreign} onClick={() => void run(null)}>
              {t("performance.turnOff")}
            </button>
          </div>
        )}
      </div>
      <p className="note">{t("performance.gameClosed")}</p>

      <h2 className="block-title perf-head">{t("performance.readyTitle")}</h2>
      <p className="note">{t("performance.readyNote")}</p>
      {/* the player names the trouble, one set answers it; the others stay as a short list */}
      <div className="perf-ask">
        <b>{t("performance.ask")}</b>
        <div className="seg" role="radiogroup" aria-label={t("performance.ask")}>
          {TROUBLES.map(([key, id]) => (
            <button key={key} type="button" role="radio" aria-checked={pick === id} className={`seg-btn ${pick === id ? "seg-on" : ""}`} onClick={() => setPick(id)}>
              {t(`performance.trouble_${key}`)}
            </button>
          ))}
        </div>
      </div>
      <ul className="perf-grid perf-one">{st.ready.filter((p) => p.id === pick).map((p) => card(p, true))}</ul>
      <ul className="perf-rest">
        {st.ready.filter((p) => p.id !== pick).map((p) => (
          <li key={p.id}>
            <div>
              <b>{title(p)}</b>
              <small>{t(`performance.ready.${p.id}.text`)}</small>
            </div>
            <button type="button" className="btn btn-sm" disabled={busy || st.status.applied === p.id || st.status.foreign} onClick={() => void run(p.id)}>
              {st.status.applied === p.id ? t("performance.applied") : t("performance.apply")}
            </button>
          </li>
        ))}
      </ul>
      {st.presets.length > 0 && (
        <>
          <h2 className="block-title perf-head">{t("performance.mineTitle")}</h2>
          <ul className="perf-grid">{st.presets.map((p) => card(p, false))}</ul>
        </>
      )}

      <section className="block">
        <h2 className="block-title">{t("performance.addTitle")}</h2>
        <p className="note">{t("performance.addText")}</p>
        <input className="field" maxLength={60} value={name} placeholder={t("performance.addName")} aria-label={t("performance.addName")} onChange={(e) => setName(e.target.value)} />
        <textarea className="field ax-text perf-paste" spellCheck={false} value={text} placeholder={t("performance.addPaste")} aria-label={t("performance.addPaste")} onChange={(e) => setText(e.target.value)} />
        <div className="row">
          <button type="button" className="btn btn-primary" disabled={busy || !text.trim() || !name.trim()} onClick={() => void add("perf_add", { name, text })}>
            {t("performance.add")}
          </button>
          <button type="button" className="btn" disabled={busy} onClick={() => void addFile()}>
            {t("performance.addFile")}
          </button>
          {added && <span className="note" role="status">{t("performance.added", { name: added.name })}</span>}
        </div>
      </section>
      {asking && (
        <Confirm
          state={{ title: t("performance.deleteAsk", { name: asking.name }), text: st.status.applied === asking.id ? t("performance.deleteApplied") : undefined, confirm: t("performance.delete"), danger: true, onConfirm: () => void drop(asking.id) }}
          onCancel={() => setAsking(null)}
        />
      )}
    </>
  );
}

export default function Performance() {
  const { t } = useTranslation();
  const [tab, setTab] = useState<"configs" | "own" | "autoexec">("configs");
  return (
    <section className="view">
      <header className="view-head">
        <h1 className="view-title">{t("performance.title")}</h1>
        <p className="view-sub">{t("performance.subtitle")}</p>
      </header>
      <div className="tabs sub-tabs" role="tablist" aria-label={t("performance.title")}>
        {(["configs", "own", "autoexec"] as const).map((x) => (
          <button key={x} type="button" role="tab" aria-selected={tab === x} className={`tab ${tab === x ? "tab-on" : ""}`} onClick={() => setTab(x)}>
            {t(`performance.tab_${x}`)}
          </button>
        ))}
      </div>
      {tab === "configs" ? <Configs /> : tab === "own" ? <OwnSettings /> : <Autoexec />}
    </section>
  );
}
