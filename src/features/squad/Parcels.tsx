/** Parcels: a friend picks a look for the player, and what is inside is seen only after unpacking. */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { formatBytes } from "../../lib/format";
import type { Inspect } from "../../lib/looks";
import { useModInfo } from "../../lib/thumbs";
import { heroByCode, toDownload, wornBy } from "../party/apply";
import { skinId, type Parcel } from "./model";
import { LookCard, Over, PickLook, useTry, type PartProps } from "./parts";
import { endSurprise, surprise } from "./roulette";
import { inspect, keepParcel, putOn, returnParcel, squads, wornParcel } from "./squad";

export default function Parcels({ squad, onSquad, byHero, locked, busy, error, run, onNote, onChanged }: PartProps) {
  const { t } = useTranslation();
  const worn = wornBy.use();
  const marks = wornParcel.use();
  const [to, setTo] = useState<number | null>(null);
  const [states, setStates] = useState<Record<string, Inspect>>({});
  const [just, setJust] = useState<string | null>(null);
  const [tryOn, tryView] = useTry(run);
  const all = [...(squad.parcels ?? [])].sort((a, b) => b.at - a.at);
  const sealed = all.filter((p) => p.to === squad.me && p.state === "sealed" && !p.secret);
  const secrets = all.filter((p) => p.to === squad.me && p.state === "sealed" && p.secret);
  const playing = surprise.use();
  const opened = all.filter((p) => p.to === squad.me && (p.state === "opened" || p.state === "kept"));
  const sent = all.filter((p) => p.from === squad.me);
  // the picture of a sealed parcel is not even asked for
  const info = useModInfo([...opened, ...sent].flatMap((p) => skinId(p.look) ?? []));
  const name = (id: number) => squad.members.find((m) => m.id === id)?.name ?? "?";
  const friends = squad.members.filter((m) => m.id !== squad.me);

  const waiting = sealed.map((p) => p.id).join();
  useEffect(() => {
    let stale = false;
    void (async () => {
      for (const p of sealed) {
        const s = await inspect(p.look).catch(() => null);
        if (stale) return;
        if (s) setStates((x) => ({ ...x, [p.id]: s }));
      }
    })();
    return () => {
      stale = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the parcels themselves do not change
  }, [waiting]);

  const answer = async (p: Parcel, state: "opened" | "kept" | "returned") => onSquad(await squads.answer(squad.id, p.id, state));
  const wear = (p: Parcel) => putOn([{ look: p.look, who: name(p.from), parcel: p.id }], t, onChanged);
  const unpack = (p: Parcel) =>
    void run(async () => {
      await answer(p, "opened");
      setJust(p.id);
      await wear(p);
    });
  const keep = (p: Parcel) =>
    void run(async () => {
      await keepParcel(p.look, name(p.from));
      await answer(p, "kept");
      onNote(t("squad.parcels.kept"));
    });
  /** One of the surprises at random goes on, unseen, until the match is over. */
  const spin = () =>
    void run(async () => {
      const able: Parcel[] = [];
      for (const p of secrets) {
        const s = await inspect(p.look).catch(() => null);
        if (s && !s.mods.some((m) => m.forbidden)) able.push(p);
      }
      const p = able[Math.floor(Math.random() * able.length)];
      if (!p) return onNote(t("squad.roulette.none"));
      if (!(await wear(p))?.good) return;
      surprise.set({ squad: squad.id, parcel: p.id, from: name(p.from), look: p.look, ran: false });
      onNote(t("squad.roulette.ready"));
    });
  const stop = () =>
    void run(async () => {
      const said = await endSurprise(t);
      onChanged();
      if (said) onNote(said);
      onSquad(await squads.get(squad.id));
    });
  const giveBack = (p: Parcel) =>
    void run(async () => {
      if (marks[p.look.hero] === p.id) {
        await returnParcel(p.look);
        onChanged();
      }
      await answer(p, "returned");
    });

  return (
    <section className="sq-part">
      <div className="pt-actions">
        {friends.map((m) => (
          <button key={m.id} type="button" className="btn" disabled={locked} onClick={() => setTo(m.id)}>
            {t("squad.parcels.to", { name: m.name })}
          </button>
        ))}
      </div>
      {!friends.length && <p className="note">{t("squad.parcels.alone")}</p>}

      {(secrets.length > 0 || playing?.squad === squad.id) && (
        <div className="block sq-roulette">
          <Icon name="dice" size={28} />
          <div>
            <b>{t("squad.roulette.title", { count: secrets.length })}</b>
            <span className="note">{t(playing ? "squad.roulette.on" : "squad.roulette.text")}</span>
          </div>
          {playing ? (
            <button type="button" className="btn" disabled={locked} onClick={stop}>
              {t("squad.roulette.stop")}
            </button>
          ) : (
            <button type="button" className="btn btn-primary" disabled={locked} onClick={spin}>
              {t("squad.roulette.spin")}
            </button>
          )}
        </div>
      )}

      {(sealed.length > 0 || opened.length > 0) && (
        <div className="sq-cards">
          {sealed.map((p) => {
            const s = states[p.id];
            const missing = toDownload(s?.mods ?? []);
            const banned = s?.mods.some((m) => m.forbidden);
            return (
              <article key={p.id} className="block sq-card sq-sealed">
                <div className="sq-pic">
                  <Icon name="dice" size={44} />
                </div>
                <b>{t("squad.parcels.from", { name: name(p.from) })}</b>
                <span className="note">
                  {[heroByCode(p.look.hero)!.name, !s ? t("looks.checking") : missing.length ? formatBytes(missing.reduce((n, m) => n + (m.size ?? 0), 0)) : t("party.allHere"), s?.mods.some((m) => m.nsfw) && "18+"].filter(Boolean).join(" · ")}
                </span>
                {p.text && <p className="sq-words">{p.text}</p>}
                {banned && <span className="note pt-warn">{t("looks.parcelForbidden")}</span>}
                <div className="sq-card-actions">
                  <button type="button" className="btn btn-sm btn-primary" disabled={locked || !s || banned} onClick={() => unpack(p)}>
                    {t("squad.parcels.open")}
                  </button>
                  <button type="button" className="btn btn-sm" disabled={locked} onClick={() => giveBack(p)}>
                    {t("squad.parcels.refuse")}
                  </button>
                </div>
              </article>
            );
          })}
          {opened.map((p) => {
            const on = marks[p.look.hero] === p.id && worn.includes(p.look.hero);
            const id = skinId(p.look);
            return (
              <LookCard key={p.id} look={p.look} info={info} className={just === p.id ? "sq-reveal" : ""} sub={t("squad.parcels.from", { name: name(p.from) })}>
                {p.state === "opened" && (
                  <>
                    {on ? (
                      <button type="button" className="btn btn-sm btn-primary" disabled={locked} onClick={() => keep(p)}>
                        {t("looks.keep")}
                      </button>
                    ) : (
                      <button type="button" className="btn btn-sm btn-primary" disabled={locked} onClick={() => void run(async () => void (await wear(p)))}>
                        {t("looks.wear")}
                      </button>
                    )}
                    <button type="button" className="btn btn-sm" disabled={locked} onClick={() => giveBack(p)}>
                      {t(on ? "looks.back" : "squad.parcels.refuse")}
                    </button>
                  </>
                )}
                {friends.some((m) => m.id === p.from) && (
                  <button type="button" className="btn btn-sm" disabled={locked} onClick={() => setTo(p.from)}>
                    {t("squad.parcels.reply")}
                  </button>
                )}
                {id && (
                  <button type="button" className="btn btn-sm" disabled={locked} onClick={() => tryOn(id)}>
                    3D
                  </button>
                )}
              </LookCard>
            );
          })}
        </div>
      )}

      {sent.length > 0 && (
        <>
          <h2 className="block-title">{t("squad.parcels.sent")}</h2>
          <ul className="sq-sent">
            {sent.map((p) => (
              <li key={p.id}>
                <b>{name(p.to)}</b>
                <span>
                  {heroByCode(p.look.hero)!.name} · {p.look.name}
                </span>
                <span className="note">{t(`squad.parcels.state.${p.state}`)}</span>
              </li>
            ))}
          </ul>
        </>
      )}

      <Over onClose={() => setTo(null)}>
        {to !== null && (
          <PickLook
            title={t("squad.parcels.ask", { name: name(to) })}
            text={t("squad.parcels.askText")}
            ok={t("squad.parcels.send")}
            withText={t("squad.parcels.words")}
            withSecret={t("squad.roulette.tick")}
            byHero={byHero}
            busy={busy}
            error={error}
            onClose={() => setTo(null)}
            onDone={(make, words, secret) =>
              void run(async () => {
                onSquad(await squads.send(squad.id, to, await make(), words, secret));
                setTo(null);
                onNote(t("squad.parcels.gone"));
              })
            }
          />
        )}
      </Over>
      {tryView}
    </section>
  );
}
