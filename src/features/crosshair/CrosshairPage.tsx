import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { call } from "../../lib/api";
import { PRESETS, RANGES, STANDARD, fromCode, same, saveCrosshairs, savedCrosshairs, toCode, type Crosshair, type NumKey } from "../../lib/crosshair";
import { humanizeError } from "../../lib/format";
import CrosshairView from "./CrosshairView";
import { fromHex, toHex } from "./color";

type State = { current: Crosshair | null; cloud: boolean; dmm_leftover: boolean };
/** Kept while the app is open, so leaving the page does not lose the work. */
let draft: Crosshair | null = null;

export default function CrosshairPage({ gameFound, gameRunning }: { gameFound: boolean; gameRunning: boolean }) {
  const { t } = useTranslation();
  const [c, setC] = useState<Crosshair>(draft ?? STANDARD);
  const [st, setSt] = useState<State | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [scale, setScale] = useState(4);
  const [name, setName] = useState("");
  const [code, setCode] = useState("");
  const saved = savedCrosshairs.use();

  const load = useCallback(async () => {
    try {
      const s = await call<State>("crosshair_state");
      setSt(s);
      setError(null);
      if (!draft && s.current) setC(s.current);
    } catch (e) {
      setError(humanizeError(t, e));
    }
  }, [t]);
  useEffect(() => {
    if (gameFound) void load();
  }, [load, gameFound]);

  const put = (next: Crosshair) => {
    draft = next;
    setC(next);
    setNote(null);
  };
  const apply = async () => {
    setBusy(true);
    setNote(null);
    try {
      await call("crosshair_apply", { crosshair: c });
      draft = null;
      await load();
      setNote([t(st?.cloud ? "crosshair.done" : "crosshair.doneNoCloud"), st?.dmm_leftover && t("crosshair.dmmRemoved")].filter(Boolean).join(" "));
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
    }
  };
  const paste = () => {
    const got = fromCode(code);
    if (!got) return setError(t("crosshair.badCode"));
    setError(null);
    setCode("");
    put(got);
  };

  const slider = (k: NumKey) => {
    const [min, max, step] = RANGES[k];
    return (
      <label key={k} className="ch-row">
        <span>{t(`crosshair.${k}`)}</span>
        <input type="range" min={min} max={max} step={step} value={c[k]} onChange={(e) => put({ ...c, [k]: Number(e.target.value) })} />
        <output>{step < 0.5 ? `${Math.round(c[k] * 100)}%` : c[k]}</output>
      </label>
    );
  };
  const color = (k: "color" | "outline_color") => (
    <label className="ch-row">
      <span>{t(`crosshair.${k}`)}</span>
      <input type="color" value={toHex(c[k])} onChange={(e) => put({ ...c, [k]: fromHex(e.target.value) })} />
      <output>{toHex(c[k])}</output>
    </label>
  );
  const card = (x: Crosshair, title: string, remove?: () => void) => (
    <li key={title + toCode(x)} className="ch-card">
      <button type="button" aria-pressed={same(x, c)} onClick={() => put(x)}>
        <CrosshairView c={x} size={76} scale={1.4} />
        <b>{title}</b>
      </button>
      {remove && (
        <button type="button" className="btn-icon ch-del" aria-label={`${t("crosshair.remove")}: ${title}`} title={t("crosshair.remove")} onClick={remove}>
          <Icon name="trash" size={14} />
        </button>
      )}
    </li>
  );
  const unchanged = !!st?.current && same(st.current, c);

  return (
    <section className="view">
      <header className="view-head">
        <h1 className="view-title">{t("crosshair.title")}</h1>
        <p className="view-sub">{t("crosshair.subtitle")}</p>
      </header>
      {error && <p className="form-error" role="alert">{error}</p>}
      <div className="ch-layout">
        <div className="ch-side">
          <div className="ch-stage">
            <CrosshairView c={c} size={260} scale={scale} />
          </div>
          <label className="ch-row">
            <span>{t("crosshair.zoom")}</span>
            <input type="range" min={1} max={8} step={1} value={scale} onChange={(e) => setScale(Number(e.target.value))} />
            <output>×{scale}</output>
          </label>
          <p className="note">{t("crosshair.about")}</p>
          <div className="row">
            <button type="button" className="btn btn-primary" disabled={busy || !gameFound || gameRunning || (unchanged && !st?.dmm_leftover)} onClick={() => void apply()}>
              {unchanged && !st?.dmm_leftover ? t("crosshair.inGame") : t("crosshair.apply")}
            </button>
            {st?.current && !unchanged && (
              <button type="button" className="btn" onClick={() => put(st.current!)}>
                {t("crosshair.asInGame")}
              </button>
            )}
          </div>
          {st?.dmm_leftover && <p className="note">{t("crosshair.dmmLeftover")}</p>}
          {gameRunning && <p className="note note-warn">{t("crosshair.running")}</p>}
          {!gameFound && <p className="note note-warn">{t("errors.game_not_found")}</p>}
          {note && <p className="note" role="status">{note}</p>}
        </div>

        <div className="ch-main">
          <section className="block">
            <h2 className="block-title">{t("crosshair.presets")}</h2>
            <ul className="ch-cards">{PRESETS.map((p) => card(p.c, t(`crosshair.preset_${p.id}`)))}</ul>
            {saved.length > 0 && (
              <>
                <h2 className="block-title">{t("crosshair.saved")}</h2>
                <ul className="ch-cards">{saved.map((s) => card(s.c, s.name, () => savedCrosshairs.set((l) => l.filter((x) => x.id !== s.id))))}</ul>
              </>
            )}
            <form
              className="row"
              onSubmit={(e) => {
                e.preventDefault();
                const n = saveCrosshairs([{ name: name.trim() || t("crosshair.unnamed", { n: saved.length + 1 }), c }]);
                setName("");
                setNote(n ? t("crosshair.savedNote") : t("crosshair.savedAlready"));
              }}
            >
              <input className="field" maxLength={40} value={name} placeholder={t("crosshair.name")} aria-label={t("crosshair.name")} onChange={(e) => setName(e.target.value)} />
              <button type="submit" className="btn">
                {t("crosshair.save")}
              </button>
            </form>
          </section>

          <section className="block">
            <h2 className="block-title">{t("crosshair.lines")}</h2>
            {(["width", "height", "gap", "opacity"] as const).map(slider)}
            {color("color")}
            <label className="check">
              <input type="checkbox" checked={c.gap_static} onChange={(e) => put({ ...c, gap_static: e.target.checked })} />
              <span>{t("crosshair.gap_static")}</span>
            </label>
          </section>
          <section className="block">
            <h2 className="block-title">{t("crosshair.dot")}</h2>
            {(["dot_size", "dot_opacity"] as const).map(slider)}
          </section>
          <section className="block">
            <h2 className="block-title">{t("crosshair.outlines")}</h2>
            {(["outline", "outline_gap", "outline_opacity", "dot_outline", "dot_outline_gap", "dot_outline_opacity"] as const).map(slider)}
            {color("outline_color")}
          </section>
          <section className="block">
            <h2 className="block-title">{t("crosshair.share")}</h2>
            <p className="note">{t("crosshair.shareText")}</p>
            <div className="row">
              <button type="button" className="btn" onClick={() => void navigator.clipboard.writeText(toCode(c)).then(() => setNote(t("crosshair.copied")), () => setError(t("crosshair.copyFailed")))}>
                {t("crosshair.copy")}
              </button>
              <input className="field" value={code} placeholder="kaex1:…" aria-label={t("crosshair.code")} onChange={(e) => setCode(e.target.value)} />
              <button type="button" className="btn" disabled={!code.trim()} onClick={paste}>
                {t("crosshair.paste")}
              </button>
            </div>
          </section>
        </div>
      </div>
    </section>
  );
}
