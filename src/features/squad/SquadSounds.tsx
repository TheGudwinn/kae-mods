/** Recordings of the squad: a member says something once, the others can hear it at that moment of a match. */
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import type { Member } from "./model";
import { squadError } from "./squad";

const SLOTS = ["death", "enemy", "ally"] as const;
const LARGEST = 500_000;
type Sound = { member: number; slot: string; at: number };

const base64 = (file: File) =>
  new Promise<string>((done, fail) => {
    const r = new FileReader();
    r.onload = () => done(String(r.result).split(",")[1] ?? "");
    r.onerror = () => fail(r.error);
    r.readAsDataURL(file);
  });

export default function SquadSounds({ squad, me, members }: { squad: string; me: number; members: Member[] }) {
  const { t } = useTranslation();
  const [list, setList] = useState<Sound[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState("");
  const ask = useCallback(<T,>(method: string, path: string, body?: unknown) => call<T>("squad_api", { method, path: `/api/squads/${squad}/sounds/${path}`, body: body ?? null }), [squad]);

  const run = async (work: () => Promise<string>) => {
    setBusy(true);
    setSaid("");
    try {
      setSaid(await work());
    } catch (e) {
      const raw = String(e);
      setSaid(raw.startsWith("site:") ? squadError(t, e) : humanizeError(t, raw));
    } finally {
      setBusy(false);
    }
  };
  useEffect(() => {
    let stale = false;
    ask<{ sounds: Sound[] }>("GET", "").then(
      (r) => !stale && setList(r.sounds),
      (e) => !stale && (setList([]), setSaid(squadError(t, e))),
    );
    return () => {
      stale = true;
    };
  }, [ask, t]);

  const share = (slot: string, data: string | null) =>
    run(async () => {
      setList((await ask<{ sounds: Sound[] }>("PUT", "", { slot, data })).sounds);
      return t(data ? "squad.sounds.shared" : "squad.sounds.removed");
    });
  const putOn = (s: Sound) =>
    run(async () => {
      const { data } = await ask<{ data: string }>("GET", `${s.member}/${s.slot}/`);
      await call("own_save", { kind: "sound", name: s.slot, data });
      return t("squad.sounds.on");
    });

  return (
    <section className="block sq-part">
      <p className="note">{t("squad.sounds.text")}</p>
      <ul className="finds">
        {SLOTS.map((slot) => {
          const here = (list ?? []).filter((s) => s.slot === slot);
          const mine = here.some((s) => s.member === me);
          return (
            <li key={slot} className="find find-info">
              <div className="find-main">
                <div className="find-title">{t(`city.own.slot_${slot}`)}</div>
                <div className="actions">
                  {here
                    .filter((s) => s.member !== me)
                    .map((s) => (
                      <button key={s.member} type="button" className="btn btn-sm" disabled={busy} onClick={() => void putOn(s)}>
                        <Icon name="play" size={14} /> {t("squad.sounds.take", { name: members.find((m) => m.id === s.member)?.name ?? "…" })}
                      </button>
                    ))}
                </div>
              </div>
              <div className="actions">
                <label className={`btn btn-sm ${busy ? "is-off" : ""}`}>
                  {t(mine ? "squad.sounds.again" : "squad.sounds.mine")}
                  <input
                    type="file"
                    accept=".mp3,audio/mpeg"
                    hidden
                    disabled={busy}
                    onChange={(e) => {
                      const f = e.target.files?.[0];
                      e.target.value = "";
                      if (!f) return;
                      if (f.size > LARGEST) return setSaid(t("squad.sounds.large"));
                      void base64(f).then((data) => share(slot, data));
                    }}
                  />
                </label>
                {mine && (
                  <button type="button" className="btn-icon" disabled={busy} onClick={() => void share(slot, null)} aria-label={t("squad.sounds.remove")} title={t("squad.sounds.remove")}>
                    <Icon name="trash" size={16} />
                  </button>
                )}
              </div>
            </li>
          );
        })}
      </ul>
      {said && (
        <p className="note" role="status">
          {said}
        </p>
      )}
    </section>
  );
}
