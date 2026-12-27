// The blocks of the statistics page, laid out like the player's page of the site.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { HEROES } from "../../lib/heroData";
import { heroPicture } from "../../lib/portraits";
import { RANKS } from "./ranks";
import { heroName, isAbandon, isWin, kda, modeOf, rankName, ROMAN, type Match, type Summary } from "./summary";

const rankFiles = import.meta.glob<string>("../../assets/ranks/*.webp", { eager: true, query: "?url", import: "default" });
const rankPicture = (tier: number) => rankFiles[`../../assets/ranks/${tier}.webp`];
const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0);
const tone = (n: number) => (n >= 50 ? "good" : "bad");

function Portrait({ id, className }: { id: number; className: string }) {
  const src = heroPicture(id);
  return (
    <span className={`st-hero ${className}`} style={{ backgroundColor: HEROES[id]?.color }} aria-hidden="true">
      {src && <img src={src} alt="" loading="lazy" />}
    </span>
  );
}

export function Head({ sum, ru, name, avatar, id, onSite }: { sum: Summary; ru: boolean; name: string; avatar?: string | null; id: number; onSite: () => void }) {
  const { t } = useTranslation();
  const wr = pct(sum.wins, sum.games);
  const last = sum.recent.slice(0, 10);
  const color = HEROES[sum.heroes[0]?.id]?.color;
  return (
    <section className="block st-head" style={{ ["--hero" as string]: color ?? "transparent" }}>
      {avatar ? <img className="st-ava" src={avatar} alt="" /> : sum.heroes[0] ? <Portrait id={sum.heroes[0].id} className="st-ava" /> : null}
      <div className="st-who">
        <h2>{name}</h2>
        <p>
          ID {id}
          <button type="button" className="btn btn-sm st-site" onClick={onSite}>
            {t("stats.onSite")} <Icon name="external" size={12} />
          </button>
        </p>
        <ol className="st-last" aria-label={t("stats.formAria", { w: last.filter((m) => !isAbandon(m) && isWin(m)).length, n: last.length })}>
          {last.map((m) => {
            const k = isAbandon(m) ? "left" : isWin(m) ? "won" : "lost";
            const word = t(k === "left" ? "stats.abandon" : k === "won" ? "stats.win" : "stats.loss");
            return <li key={m.match_id} className={k} title={`${word} · ${heroName(m.hero_id, ru)}`}>{k === "left" ? "–" : t(k === "won" ? "stats.winShort" : "stats.lossShort")}</li>;
          })}
        </ol>
      </div>
      <dl className="st-nums">
        <div><dd>{sum.games}</dd><dt>{t("stats.games")}</dt></div>
        <div><dd className={tone(wr)}>{wr}%</dd><dt>{t("stats.winrate")}</dt></div>
        <div><dd>{sum.kda.toFixed(2)}</dd><dt>KDA</dt></div>
      </dl>
      {sum.badge && (
        <div className="st-rank">
          <img src={rankPicture(sum.badge.tier)} alt="" />
          <div>
            <b>{rankName(sum.badge.tier, ru)} {ROMAN[sum.badge.sub]}</b>
            <span aria-hidden="true">{[1, 2, 3, 4, 5, 6].map((i) => <i key={i} className={i <= sum.badge!.sub ? "on" : ""} />)}</span>
          </div>
        </div>
      )}
    </section>
  );
}

export function Overview({ sum, ru, onFind }: { sum: Summary; ru: boolean; onFind?: (hero: string) => void }) {
  const { t } = useTranslation();
  const wr = pct(sum.wins, sum.games);
  return (
    <>
      <Matches list={sum.recent.slice(0, 6)} ru={ru} step={6} title={t("stats.recent")} />
      <div className="st-top">
        <section className="block st-wr">
          <h3>{t("stats.winrate")}</h3>
          <div className="st-ring">
            <svg viewBox="0 0 120 120" aria-hidden="true">
              <circle cx="60" cy="60" r="52" />
              <circle cx="60" cy="60" r="52" className={tone(wr)} pathLength="100" strokeDasharray={`${wr} 100`} transform="rotate(-90 60 60)" />
            </svg>
            <b className={tone(wr)}>{wr}%</b>
          </div>
          <div className="st-form">
            <p><b className="good">{sum.wins}</b> {t("stats.wins")} · <b className="bad">{sum.games - sum.wins}</b> {t("stats.losses")}</p>
            <ul>
              {sum.form.map((f) => (
                <li key={f.key}>
                  <span>{t(`stats.${f.key}`)}</span>
                  <b className={f.games ? tone(pct(f.wins, f.games)) : ""}>{f.games ? `${pct(f.wins, f.games)}%` : "–"}</b>
                </li>
              ))}
            </ul>
          </div>
        </section>
        <section className="block st-cells">
          <div><h3>{t("stats.perMin")}</h3><b>{Math.round(sum.perMin)}</b></div>
          {sum.abandons > 0 && <div><h3>{t("stats.abandon")}</h3><b>{sum.abandons}</b></div>}
          <div><h3>{t("stats.avgMin")}</h3><b>{sum.avgMinutes.toFixed(1)} <small>{t("stats.min")}</small></b></div>
        </section>
      </div>
      <div className="st-cols">
        <section className="block">
          <h3>{t("stats.top")}</h3>
          <ul className="st-bento">
            {sum.heroes.slice(0, 5).map((h, i) => (
              <li key={h.id} style={{ ["--hero" as string]: HEROES[h.id]?.color ?? "var(--ink-3)" }}>
                {heroPicture(h.id) && <img src={heroPicture(h.id)} alt="" loading="lazy" />}
                <span>{heroName(h.id, ru)}</span>
                <b className={tone(pct(h.wins, h.games))}>{pct(h.wins, h.games)}%</b>
                <small>{t("stats.gamesN", { n: h.games })}</small>
                {onFind && i < 3 && (
                  <button type="button" className="btn btn-sm st-find" onClick={() => onFind(heroName(h.id, false))}>{t("stats.findSkin")}</button>
                )}
              </li>
            ))}
          </ul>
        </section>
        <div className="st-stack">
          <Hours data={sum.hours} />
          {sum.badge && <Ladder badge={sum.badge} peak={sum.peak} ru={ru} />}
        </div>
      </div>
    </>
  );
}

function Hours({ data }: { data: number[] }) {
  const { t } = useTranslation();
  const max = Math.max(1, ...data);
  const peak = data.indexOf(Math.max(...data));
  return (
    <section className="block">
      <h3>{t("stats.hours")}</h3>
      <div className="st-hours" role="img" aria-label={t("stats.hoursAria", { h: peak })}>
        {data.map((n, h) => <i key={h} className={h === peak ? "on" : ""} style={{ height: `${Math.max(4, (n / max) * 100)}%` }} title={`${h}:00 · ${n}`} />)}
      </div>
      <div className="st-axis" aria-hidden="true">{[0, 6, 12, 18, 23].map((h) => <span key={h}>{h}:00</span>)}</div>
    </section>
  );
}

function Ladder({ badge, peak, ru }: { badge: { tier: number; sub: number }; peak: number; ru: boolean }) {
  const { t } = useTranslation();
  return (
    <section className="block">
      <h3>{t("stats.rank")}</h3>
      <ol className="st-ladder">
        {RANKS.filter((r) => r.tier > 0).map((r) => (
          <li key={r.tier} className={r.tier === badge.tier ? "now" : r.tier < badge.tier || r.tier <= peak ? "past" : ""} aria-current={r.tier === badge.tier || undefined}>
            <img src={rankPicture(r.tier)} alt="" loading="lazy" />
            <span>{ru ? r.ru : r.en}{r.tier === badge.tier && ` ${ROMAN[badge.sub]}`}</span>
          </li>
        ))}
      </ol>
    </section>
  );
}

export function Heroes({ sum, ru }: { sum: Summary; ru: boolean }) {
  const { t } = useTranslation();
  return (
    <section className="block">
      <table className="stats-table">
        <thead>
          <tr><th>{t("stats.hero")}</th><th>{t("stats.games")}</th><th>{t("stats.winrate")}</th><th>K / D / A</th></tr>
        </thead>
        <tbody>
          {sum.heroes.map((h) => {
            const wr = pct(h.wins, h.games);
            return (
              <tr key={h.id}>
                <td><span className="st-cell"><Portrait id={h.id} className="st-mini" />{heroName(h.id, ru)}</span></td>
                <td>{h.games}</td>
                <td><span className="stats-bar" style={{ ["--w" as string]: `${wr}%` }}><u className={tone(wr)} /></span><b className={tone(wr)}>{wr}%</b></td>
                <td>{h.k.toFixed(1)} / {h.d.toFixed(1)} / {h.a.toFixed(1)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </section>
  );
}

export function Matches({ list, ru, step, title }: { list: Match[]; ru: boolean; step: number; title?: string }) {
  const { t } = useTranslation();
  const [shown, setShown] = useState(step);
  return (
    <section className="block">
      {title && <h3>{title}</h3>}
      <ul className="st-matches">
        {list.slice(0, shown).map((m) => {
          const k = isAbandon(m) ? "left" : isWin(m) ? "won" : "lost";
          return (
            <li key={m.match_id} className={k}>
              <Portrait id={m.hero_id} className="st-mini" />
              <div><b>{heroName(m.hero_id, ru)}</b><small>{t(`stats.mode_${modeOf(m)}`)} · {Math.round(m.match_duration_s / 60)} {t("stats.min")}</small></div>
              <div><b className={k}>{t(k === "left" ? "stats.abandon" : k === "won" ? "stats.win" : "stats.loss")}</b><small>{new Date(m.start_time * 1000).toLocaleDateString(ru ? "ru-RU" : "en-US")}</small></div>
              <div><b>{m.player_kills} / {m.player_deaths} / {m.player_assists}</b><small>KDA {kda(m).toFixed(1)} · {(m.net_worth / 1000).toFixed(1)}k</small></div>
            </li>
          );
        })}
      </ul>
      {shown < list.length && <button className="btn" onClick={() => setShown((n) => n + step)}>{t("stats.more")}</button>}
    </section>
  );
}
