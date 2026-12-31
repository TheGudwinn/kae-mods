import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import { useGamePrefs } from "../../lib/prefs";
import { fromCode, toCode } from "../../lib/cfgcode";
import { stored } from "../../lib/stored";
import Icon from "../../components/Icons";

/** Commands offered for a click. Every name was read from the game's own saved variables (`machine_convars.vcfg`). */
const LIBRARY: { group: string; items: [name: string, value: string][] }[] = [
  { group: "picture", items: [["fps_max", "240"], ["fps_max_ui", "120"], ["r_fullscreen_gamma", "2.2"], ["cl_ragdoll_limit", "0"], ["r_drawtracers_firstperson", "0"], ["violence_hblood", "0"]] },
  { group: "numbers", items: [["cl_hud_telemetry_frametime_show", "2"], ["cl_hud_telemetry_ping_show", "2"], ["cl_hud_telemetry_net_misdelivery_show", "2"], ["citadel_always_show_active_hud_stats", "1"]] },
  { group: "sound", items: [["volume", "0.5"], ["snd_musicvolume", "0"], ["snd_gamevolume", "0.5"], ["snd_voipvolume", "1"], ["snd_mute_losefocus", "1"]] },
  { group: "mouse", items: [["zoom_sensitivity_ratio", "1"], ["cl_citadel_zoom_is_toggle", "1"], ["cl_cursor_scale", "1"]] },
  { group: "game", items: [["citadel_quickbuy_enable", "1"], ["citadel_english_hero_names", "1"], ["citadel_english_mod_names", "1"], ["citadel_allow_opponent_text", "0"], ["citadel_allow_ally_voice", "1"], ["citadel_show_all_purchase_toasts", "0"], ["gameinstructor_enable", "0"], ["deadlock_disable_post_match_survey", "1"], ["citadel_streaming_mode_enabled", "1"], ["hide_party_code", "1"]] },
];

/** The config as it was before the last save, to go back after trying someone else's. */
const before = stored<string | null>("kae.cfgBefore", null, (v): v is string | null => v === null || typeof v === "string");

/** Kept while the app is open, so leaving the page does not lose the text. */
let draft: { text: string; was: string } | null = null;

export default function Autoexec() {
  const { t } = useTranslation();
  const [was, setWas] = useState<string | null>(draft?.was ?? null);
  const [text, setText] = useState(draft?.text ?? "");
  const [error, setError] = useState<string | null>(null);
  const [note, setNote] = useState(false);
  const [busy, setBusy] = useState(false);
  const [query, setQuery] = useState("");
  const [code, setCode] = useState("");
  const [said, setSaid] = useState("");
  const old = before.use();
  const box = useRef<HTMLTextAreaElement>(null);
  const { prefs, save } = useGamePrefs();

  const load = useCallback(async () => {
    try {
      const now = await call<string>("autoexec_read");
      draft = null;
      setWas(now);
      setText(now);
      setError(null);
    } catch (e) {
      setError(humanizeError(t, e));
    }
  }, [t]);
  useEffect(() => {
    if (!draft) void load();
  }, [load]);

  const put = (next: string) => {
    if (was === null) return;
    draft = next === was ? null : { text: next, was };
    setText(next);
    setNote(false);
  };
  const write = async () => {
    if (was === null) return;
    setBusy(true);
    try {
      const now = await call<string>("autoexec_write", { text, was });
      before.set(was);
      draft = null;
      setWas(now);
      setText(now);
      setNote(true);
      setError(null);
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setBusy(false);
    }
  };
  /** Adds the command at the end, or selects its line when it is there already. */
  const insert = (name: string, value: string) => {
    const at = new RegExp(`^[ \\t]*${name}[ \\t].*$`, "m").exec(text);
    let next = text;
    let [from, to] = at ? [at.index, at.index + at[0].length] : [0, 0];
    if (!at) {
      const head = text && !text.endsWith("\n") ? `${text}\n` : text;
      next = `${head}${name} ${value}\n`;
      [from, to] = [head.length + name.length + 1, next.length - 1];
      put(next);
    }
    requestAnimationFrame(() => {
      box.current?.focus();
      box.current?.setSelectionRange(from, to);
    });
  };

  const q = query.trim().toLowerCase();
  const groups = LIBRARY.map((g) => ({ ...g, items: g.items.filter(([n]) => !q || n.includes(q) || t(`autoexec.cmd.${n}`).toLowerCase().includes(q)) })).filter((g) => g.items.length > 0);

  return (
    <>
      <section className="block">
        <h2 className="block-title">{t("autoexec.title")}</h2>
        <p className="note">{t("autoexec.text")}</p>
        {error && (
          <p className="form-error" role="alert">
            {error}{" "}
            <button type="button" className="link" onClick={() => void load()}>
              {t("autoexec.reload")}
            </button>
          </p>
        )}
        <textarea ref={box} className="field ax-text" spellCheck={false} disabled={was === null} value={text} aria-label="autoexec.cfg" placeholder={t("autoexec.empty")} onChange={(e) => put(e.target.value)} />
        <div className="row">
          <button type="button" className="btn btn-primary" disabled={busy || was === null || text === was} onClick={() => void write()}>
            {t("autoexec.save")}
          </button>
          {was !== null && text !== was && (
            <button type="button" className="btn" onClick={() => put(was)}>
              {t("autoexec.revert")}
            </button>
          )}
          {note && <span className="note" role="status">{t("autoexec.saved")}</span>}
          {old !== null && was !== null && old !== was && text === was && (
            <button type="button" className="btn btn-ghost" onClick={() => put(old)}>
              {t("autoexec.back")}
            </button>
          )}
        </div>
        <div className="row">
          <button type="button" className="btn btn-sm" disabled={!text?.trim()} onClick={() => void navigator.clipboard.writeText(toCode(text)).then(() => setSaid(t("autoexec.copied")), (e) => setSaid(String(e)))}>
<Icon name="copy" size={14} /> {t("autoexec.share")}
</button>
          <input className="field" value={code} placeholder={t("autoexec.paste")} aria-label={t("autoexec.paste")} onChange={(e) => setCode(e.target.value)} />
          <button
            type="button"
            className="btn btn-sm"
            disabled={!code.trim() || was === null}
            onClick={() => {
              const got = fromCode(code);
              if (got === null) return setSaid(t("autoexec.badCode"));
              put(got);
              setCode("");
              setSaid(t("autoexec.pasted"));
            }}
          >
            {t("autoexec.take")}
          </button>
          {said && <span className="note" role="status">{said}</span>}
        </div>
        {prefs && (
          <label className="check">
            <input type="checkbox" checked={!!prefs.exec_autoexec} onChange={(e) => void save({ ...prefs, exec_autoexec: e.target.checked }).catch((x) => setError(humanizeError(t, x)))} />
            <span>{t("autoexec.exec")}</span>
          </label>
        )}
        <p className="note">{t("autoexec.execHint")}</p>
      </section>
      <section className="block">
        <h2 className="block-title">{t("autoexec.library")}</h2>
        <input className="field" type="search" value={query} placeholder={t("autoexec.search")} aria-label={t("autoexec.search")} onChange={(e) => setQuery(e.target.value)} />
        {groups.length === 0 && <p className="note">{t("autoexec.nothing")}</p>}
        {groups.map((g) => (
          <div key={g.group}>
            <h3 className="ax-group">{t(`autoexec.group_${g.group}`)}</h3>
            <ul className="ax-list">
              {g.items.map(([n, v]) => (
                <li key={n}>
                  <button type="button" disabled={was === null} onClick={() => insert(n, v)}>
                    <b>{t(`autoexec.cmd.${n}`)}</b>
                    <code>
                      {n} {v}
                    </code>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </section>
    </>
  );
}
