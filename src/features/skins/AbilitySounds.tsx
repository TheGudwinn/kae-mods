import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Select from "../../components/Select";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import { stopSound, toggleSound, useSound } from "../../lib/sound";
import { SoundVolume } from "../store/SoundPic";

type Row = { class: string; count: number; addons: string[]; pick: string | null };
type Names = { class: string; name: string; icon: string | null }[];
const AUTO = "auto";
const plain = (f: string) => f.replace(/\.disabled$/i, "");

// choices that are not saved yet outlive a closed panel
let draft: { hero: string; picks: Record<string, string> } | null = null;

/** Whose sounds each ability has: the mods that are on, the game's own, or none at all. */
export default function AbilitySounds({ hero, names, titles, onSaved }: { hero: string; names: Names; titles: Record<string, string>; onSaved: () => void }) {
  const { t } = useTranslation();
  const [rows, setRows] = useState<Row[] | null>(null);
  const [picks, setPicks] = useState<Record<string, string>>(draft?.hero === hero ? draft.picks : {});
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const heard = useRef(new Map<string, string>());
  const s = useSound();

  useEffect(() => {
    let stale = false;
    call<Row[]>("ability_sounds", { hero }).then(
      (list) => !stale && setRows(list ?? []),
      (e) => {
        if (stale) return;
        setRows([]);
        setError(humanizeError(t, e));
      },
    );
    return () => {
      stale = true;
    };
  }, [hero, t]);
  useEffect(() => {
    const made = heard.current;
    return () => {
      stopSound();
      made.forEach((u) => URL.revokeObjectURL(u));
    };
  }, []);

  if (!rows) return <p className="note vw-hint" role="status">{t("skins.color.readingSounds")}</p>;
  if (!rows.some((r) => r.count > 0)) return <p className="note vw-hint" role={error ? "alert" : undefined}>{error || t("skins.color.noSounds")}</p>;

  const of = (r: Row) => {
    const want = picks[r.class];
    // a mod chosen before it was switched off is no choice any more
    return want && (!want.endsWith(".vpk") || r.addons.includes(want)) ? want : (r.pick ?? AUTO);
  };
  const changed = rows.filter((r) => of(r) !== (r.pick ?? AUTO));
  const choose = (r: Row, v: string) => {
    const next = { ...picks, [r.class]: v };
    draft = { hero, picks: next };
    setPicks(next);
  };
  const listen = async (r: Row) => {
    const from = of(r);
    const id = `ability:${r.class}:${from}`;
    try {
      let url = heard.current.get(id);
      if (!url) {
        const mp3 = await call<ArrayBuffer>("ability_sound_sample", { hero, class: r.class, from: from === AUTO ? null : from });
        url = URL.createObjectURL(new Blob([mp3], { type: "audio/mpeg" }));
        heard.current.set(id, url);
      }
      toggleSound(id, url);
    } catch (e) {
      setError(humanizeError(t, e));
    }
  };
  const save = async () => {
    setSaving(true);
    setError("");
    try {
      const sent = Object.fromEntries(changed.map((r) => [r.class, of(r) === AUTO ? null : of(r)]));
      const done = await call<{ skipped: [string, string][] }>("ability_sounds_save", { hero, picks: sent });
      setRows(rows.map((r) => (r.class in sent ? { ...r, pick: sent[r.class] } : r)));
      setPicks({});
      draft = null;
      if (done.skipped.some(([f]) => f.endsWith(".vsnd_c"))) setError(t("skins.color.skippedSounds"));
      onSaved();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <>
      <div className="fx-sounds">
        {rows.map((r, i) => {
          const known = names.find((n) => n.class === r.class);
          const name = known?.name ?? t("skins.color.abilityN", { n: i + 1 });
          const id = `ability:${r.class}:${of(r)}`;
          const on = s.id === id && (s.playing || s.loading);
          const top = r.addons[0] ? (titles[plain(r.addons[0])] ?? plain(r.addons[0])) : t("skins.color.fromGame");
          return (
            <div key={r.class} className="fx-sound">
              {known?.icon && <img src={known.icon} alt="" width={24} height={24} />}
              <span className="fx-name" title={name}>{name}</span>
              {r.count === 0 ? (
                <span className="note">{t("skins.color.noOwnSounds")}</span>
              ) : (
                <>
                  <Select
                    label={t("skins.color.soundsOf", { name })}
                    value={of(r)}
                    options={[
                      { value: AUTO, label: t("skins.color.soundAuto", { name: top }), short: t("skins.color.soundAutoShort") },
                      ...r.addons.map((a) => ({ value: a, label: titles[plain(a)] ?? plain(a) })),
                      { value: "game", label: t("skins.color.fromGame") },
                      { value: "silence", label: t("skins.color.silence") },
                    ]}
                    onChange={(v) => choose(r, v)}
                  />
                  <button type="button" className="btn-icon" disabled={of(r) === "silence"} aria-label={`${t(on ? "sound.pause" : "sound.play")}: ${name}`} title={t(on ? "sound.pause" : "sound.play")} onClick={() => void listen(r)}>
                    <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true">
                      <path d={on ? "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z" : "M8 4.6v14.8c0 .8.9 1.3 1.6.8l11-7.4a1 1 0 0 0 0-1.6l-11-7.4c-.7-.5-1.6 0-1.6.8z"} />
                    </svg>
                  </button>
                </>
              )}
            </div>
          );
        })}
      </div>
      <p className="note vw-hint">{t("skins.color.hintSounds")}</p>
      {error && (
        <p className="note vw-hint" role="alert">
          {error}
        </p>
      )}
      <div className="vw-color-foot">
        <SoundVolume />
        <button className="btn btn-sm btn-primary" disabled={changed.length === 0 || saving} onClick={() => void save()}>
          {t(saving ? "skins.color.saving" : "skins.color.save")}
        </button>
      </div>
    </>
  );
}
