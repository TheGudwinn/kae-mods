import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";

type State = { sounds: [string, boolean][]; backgrounds: [string, string | null][] };

const base64 = (file: File) =>
  new Promise<string>((done, fail) => {
    const r = new FileReader();
    r.onload = () => done(String(r.result).split(",")[1] ?? "");
    r.onerror = () => fail(r.error);
    r.readAsDataURL(file);
  });

/** Own recordings for moments of a match and own pictures behind the heroes in the menu. */
export default function OwnFiles() {
  const { t } = useTranslation();
  const [state, setState] = useState<State | null>(null);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState("");

  const load = () => call<State>("own_files").then(setState, (e) => setSaid(humanizeError(t, String(e))));
  useEffect(() => {
    void load();
  }, []);

  const save = async (kind: "sound" | "background", slot: string, file: File | null) => {
    setBusy(true);
    setSaid("");
    try {
      await call("own_save", { kind, name: slot, data: file ? await base64(file) : null });
      setSaid(t(file ? "city.own.done" : "city.own.removed"));
      await load();
    } catch (e) {
      setSaid(humanizeError(t, String(e)));
    } finally {
      setBusy(false);
    }
  };
  const pick = (kind: "sound" | "background", slot: string, accept: string, label: string) => (
    <label className={`btn btn-sm ${busy ? "is-off" : ""}`}>
      {label}
      <input
        type="file"
        accept={accept}
        disabled={busy}
        hidden
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) void save(kind, slot, f);
        }}
      />
    </label>
  );
  if (!state) return said ? <p className="form-error" role="alert">{said}</p> : null;
  const chosen = name || state.backgrounds[0]?.[0] || "";
  const mine = state.backgrounds.find((b) => b[0] === chosen)?.[1];

  return (
    <section className="view">
      <section className="block">
        <h2 className="block-title">{t("city.own.sounds")}</h2>
        <p className="note">{t("city.own.soundsText")}</p>
        <ul className="finds">
          {state.sounds.map(([slot, has]) => (
            <li key={slot} className="find find-info">
              <div className="find-main">
                <div className="find-title">{t(`city.own.slot_${slot}`)}</div>
                <p className="find-text">{t(has ? "city.own.mine" : "city.own.games")}</p>
              </div>
              <div className="actions">
                {pick("sound", slot, ".mp3,audio/mpeg", t("city.own.chooseSound"))}
                {has && (
                  <button type="button" className="btn btn-sm btn-ghost" disabled={busy} onClick={() => void save("sound", slot, null)}>
                    {t("city.own.back")}
                  </button>
                )}
              </div>
            </li>
          ))}
        </ul>
      </section>
      <section className="block">
        <h2 className="block-title">{t("city.own.pictures")}</h2>
        <p className="note">{t("city.own.picturesText")}</p>
        <div className="actions">
          <select className="field" value={chosen} aria-label={t("city.own.hero")} onChange={(e) => setName(e.target.value)}>
            {state.backgrounds.map(([n, has]) => (
              <option key={n} value={n}>
                {n.replace(/_/g, " ")}
                {has ? " ✓" : ""}
              </option>
            ))}
          </select>
          {pick("background", chosen, "image/*", t("city.own.choosePicture"))}
          {mine && (
            <button type="button" className="btn btn-sm btn-ghost" disabled={busy} onClick={() => void save("background", chosen, null)}>
              {t("city.own.back")}
            </button>
          )}
        </div>
        {mine && <img className="own-preview" src={mine} alt="" />}
      </section>
      {said && <p className="note" role="status">{said}</p>}
    </section>
  );
}
