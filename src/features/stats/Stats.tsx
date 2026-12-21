import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { useSiteAccount } from "../account/account";
import { heroName, parsePlayerInput, rankName, summarize, type Match, type Mode } from "./summary";
import EmptyState from "../../components/EmptyState";
import "./stats.css";

const MODES: Mode[] = ["all", "ranked", "unranked", "street_brawl"];
const pct = (a: number, b: number) => (b ? Math.round((a / b) * 100) : 0);

export default function Stats({ onGoSettings }: { onGoSettings: () => void }) {
  const { t, i18n } = useTranslation();
  const ru = i18n.language.startsWith("ru");
  const { me } = useSiteAccount(() => {});
  const [id, setId] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<Match[] | null>(null);
  const [state, setState] = useState<"idle" | "loading" | "error">("idle");
  const [error, setError] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("all");

  const load = useCallback(async (account: number) => {
    setId(account);
    setState("loading");
    setError(null);
    try {
      setMatches(await call<Match[]>("player_matches", { accountId: account }));
      setState("idle");
    } catch (e) {
      const code = String(e).replace(/^.*stats:/, "");
      setError(t(`stats.err_${["offline", "busy", "bad_id"].includes(code) ? code : "server"}`));
      setMatches(null);
      setState("error");
    }
  }, [t]);

  // the signed-in player's own stats open by themselves
  useEffect(() => {
    if (me && id === null) void load(me.id);
  }, [me, id, load]);

  const sum = useMemo(() => (matches ? summarize(matches, mode) : null), [matches, mode]);
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const n = parsePlayerInput(query);
    if (n) void load(n);
    else {
      setError(t("stats.err_bad_id"));
      setState("error");
    }
  };
  const rank = sum ? rankName(sum.badge, ru) : null;

  return (
    <section className="view stats">
      <header className="view-head">
        <h1 className="view-title">{t("stats.title")}</h1>
        <p className="view-sub">{t("stats.subtitle")}</p>
        <section className="block stats-search">
          <form className="bs-field" onSubmit={submit}>
            <label htmlFor="stats-find">{t("stats.findLabel")}</label>
            <div className="bs-input">
              <input id="stats-find" className="field" value={query} onChange={(e) => setQuery(e.target.value)} placeholder={t("stats.find")} spellCheck={false} />
              <button className="btn btn-primary" type="submit" disabled={state === "loading" || !query.trim()}>{t("stats.show")}</button>
              {me && id !== me.id && <button className="btn btn-quiet" type="button" onClick={() => void load(me.id)}>{t("stats.mine")}</button>}
            </div>
            <small>{t("stats.findHint")}</small>
          </form>
        </section>
      </header>

      {error && <p className="form-error">{error}</p>}
      {!me && id === null && state !== "error" && (
        <EmptyState art="stats" title={t("stats.guestTitle")} text={t("stats.guestText")}>
          <button className="btn btn-primary" onClick={onGoSettings}>{t("stats.toSettings")}</button>
        </EmptyState>
      )}
      {state === "loading" && <p className="empty">{t("stats.loading")}</p>}

      {sum && state !== "loading" && (
        <>
          <div className="stats-modes" role="tablist" aria-label={t("stats.mode")}>
            {MODES.map((m) => (
              <button key={m} type="button" role="tab" aria-selected={mode === m} className={`tab ${mode === m ? "tab-on" : ""}`} onClick={() => setMode(m)}>{t(`stats.mode_${m}`)}</button>
            ))}
          </div>

          {sum.games === 0 ? (
            <p className="empty">{t("stats.none")}</p>
          ) : (
            <>
              <div className="stats-tiles">
                <div className="stats-tile"><span>{t("stats.games")}</span><b>{sum.games}</b></div>
                <div className="stats-tile"><span>{t("stats.winrate")}</span><b>{pct(sum.wins, sum.games)}%</b><i>{sum.wins} / {sum.games - sum.wins}</i></div>
                <div className="stats-tile"><span>KDA</span><b>{sum.kda.toFixed(2)}</b></div>
                <div className="stats-tile"><span>{t("stats.perMin")}</span><b>{Math.round(sum.perMin)}</b><i>{t("stats.avgLen", { n: Math.round(sum.avgMinutes) })}</i></div>
                {rank && (mode === "all" || mode === "ranked") && (
                  <div className="stats-tile"><span>{t("stats.rank")}</span><b>{rank}</b>{sum.delta !== 0 && <i>{sum.delta > 0 ? "+" : ""}{sum.delta}</i>}</div>
                )}
              </div>

              <section className="block">
                <h2 className="block-title">{t("stats.form")}</h2>
                <div className="stats-form" role="img" aria-label={t("stats.formAria", { w: sum.form.filter(Boolean).length, n: sum.form.length })}>
                  {sum.form.map((w, i) => <span key={i} className={w ? "w" : "l"} />)}
                </div>
                {sum.streak && sum.streak.n > 1 && <p className="stats-note">{t(sum.streak.win ? "stats.winStreak" : "stats.lossStreak", { n: sum.streak.n })}</p>}
                {sum.abandons > 0 && <p className="stats-note">{t("stats.abandons", { n: sum.abandons })}</p>}
              </section>

              <section className="block">
                <h2 className="block-title">{t("stats.heroes")}</h2>
                <table className="stats-table">
                  <thead>
                    <tr><th>{t("stats.hero")}</th><th>{t("stats.games")}</th><th>{t("stats.winrate")}</th><th>KDA</th></tr>
                  </thead>
                  <tbody>
                    {sum.heroes.map((h) => (
                      <tr key={h.id}>
                        <td>{heroName(h.id, ru)}</td>
                        <td>{h.games}</td>
                        <td><span className="stats-bar" style={{ ["--w" as string]: `${pct(h.wins, h.games)}%` }}><u /></span>{pct(h.wins, h.games)}%</td>
                        <td>{((h.kills + h.assists) / (h.deaths || 1)).toFixed(2)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </section>
            </>
          )}
        </>
      )}
    </section>
  );
}
