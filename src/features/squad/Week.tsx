/** The theme of the week: everybody hands a look in unseen, on the last day the squad votes without knowing whose is whose. */
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useModInfo } from "../../lib/thumbs";
import { skinId, type Week as WeekData } from "./model";
import { LookCard, Over, PickLook, useTry, type PartProps } from "./parts";
import { squads } from "./squad";

export default function Week({ squad, week, onSquad, byHero, locked, busy, error, run, onNote }: PartProps & { week: WeekData }) {
  const { t, i18n } = useTranslation();
  const [ask, setAsk] = useState(false);
  const [tryOn, tryView] = useTry(run);
  const looks = [...(week.mine ? [week.mine] : []), ...week.entries.map((e) => e.look), ...week.past.flatMap((p) => p.winners.map((w) => w.look))];
  const info = useModInfo([...new Set(looks.flatMap((l) => skinId(l) ?? []))]);
  const day = (s: number) => new Date(s * 1000).toLocaleString(i18n.language, { weekday: "long", day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });
  const theme = (id: string) => t(`squad.week.themes.${id}`, { defaultValue: t("squad.week.free") });
  const threeD = (id: string | null) =>
    id && (
      <button type="button" className="btn btn-sm" disabled={locked} onClick={() => tryOn(id)}>
        3D
      </button>
    );

  return (
    <section className="sq-part">
      <div className="block sq-theme">
        <div>
          <span className="note">{t("squad.week.title")}</span>
          <h2>{theme(week.theme)}</h2>
          <p className="note">{week.open ? t("squad.week.voting", { when: day(week.ends) }) : t("squad.week.waiting", { when: day(week.opens) })}</p>
        </div>
        {!week.open && (
          <button type="button" className="btn btn-primary" disabled={locked} onClick={() => setAsk(true)}>
            {t(week.mine ? "squad.week.change" : "squad.week.hand")}
          </button>
        )}
      </div>

      <ul className="sq-handed" aria-label={t("squad.week.who")}>
        {squad.members.map((m) => (
          <li key={m.id} className={week.sent.includes(m.id) ? "is-in" : ""}>
            {m.name} <span className="note">{t(week.sent.includes(m.id) ? "squad.week.in" : week.open ? "squad.week.missed" : "squad.week.notIn")}</span>
          </li>
        ))}
      </ul>

      {!week.open && week.mine && (
        <div className="sq-cards">
          <LookCard look={week.mine} info={info} sub={t("squad.week.mine")}>
            {threeD(skinId(week.mine))}
            <button type="button" className="btn btn-sm" disabled={locked} onClick={() => void run(async () => onSquad(await squads.week(squad.id, null)))}>
              {t("squad.week.withdraw")}
            </button>
          </LookCard>
        </div>
      )}

      {week.open &&
        (week.entries.length ? (
          <div className="sq-cards">
            {week.entries.map((e) => (
              <LookCard key={e.id} look={e.look} info={info} className={`sq-reveal ${week.vote === e.id ? "is-on" : ""}`} sub={e.mine ? t("squad.week.mine") : undefined}>
                {!e.mine && (
                  <button type="button" className={`btn btn-sm ${week.vote === e.id ? "" : "btn-primary"}`} aria-pressed={week.vote === e.id} disabled={locked || week.vote === e.id} onClick={() => void run(async () => onSquad(await squads.vote(squad.id, e.id)))}>
                    {t(week.vote === e.id ? "squad.week.voted" : "squad.week.vote")}
                  </button>
                )}
                {threeD(skinId(e.look))}
              </LookCard>
            ))}
          </div>
        ) : (
          <p className="note">{t("squad.week.nobody")}</p>
        ))}

      {week.past.length > 0 && (
        <>
          <h2 className="block-title">{t("squad.week.past")}</h2>
          <div className="sq-cards">
            {week.past.flatMap((p) => p.winners.map((w, i) => <LookCard key={`${p.ends}:${i}`} look={w.look} info={info} title={w.name} sub={theme(p.theme)} />))}
          </div>
        </>
      )}

      <Over onClose={() => setAsk(false)}>
        {ask && (
          <PickLook
            title={theme(week.theme)}
            text={t("squad.week.askText")}
            ok={t("squad.week.hand")}
            byHero={byHero}
            busy={busy}
            error={error}
            onClose={() => setAsk(false)}
            onDone={(make) =>
              void run(async () => {
                onSquad(await squads.week(squad.id, await make()));
                setAsk(false);
                onNote(t("squad.week.done"));
              })
            }
          />
        )}
      </Over>
      {tryView}
    </section>
  );
}
