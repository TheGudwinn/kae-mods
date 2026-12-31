import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { useSiteAccount } from "../account/account";
import { openExternal } from "../../lib/open";
import { parsePlayerInput, summarize, type Match, type Mode } from "./summary";
import { Head, Heroes, Matches, Overview } from "./Parts";
import EmptyState from "../../components/EmptyState";
import "./stats.css";
import Icon from "../../components/Icons";

const MODES: Mode[] = ["all", "ranked", "unranked", "street_brawl"];
type Found = { account_id: number; personaname: string; avatarfull?: string; avatar?: string };
type Tab = "overview" | "matches" | "heroes";
const TABS: Tab[] = ["overview", "matches", "heroes"];

export default function Stats({ onFind }: { onFind: (hero: string) => void }) {
  const { t, i18n } = useTranslation();
  const ru = i18n.language.startsWith("ru");
  const { me, code, signIn } = useSiteAccount((e) => {
    const s = String(e).replace(/^Error: /, "");
    setError(t(`community.errors.${s.startsWith("site:") ? s.slice(5).split(":")[0] : "server"}`, { defaultValue: t("community.errors.server") }));
  });
  const [id, setId] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const [matches, setMatches] = useState<Match[] | null>(null);
  const [state, setState] = useState<"idle" | "loading" | "error">("idle");
  const [error, setError] = useState<string | null>(null);
  const [mode, setMode] = useState<Mode>("all");
  const [found, setFound] = useState<Found[] | null>(null);
  const [searching, setSearching] = useState(false);

  const [tab, setTab] = useState<Tab>("overview");
  const [who, setWho] = useState<{ name: string; avatar?: string | null } | null>(null);

  const load = useCallback(async (account: number, person: { name: string; avatar?: string | null } | null = null) => {
    setId(account);
    setWho(person);
    setFound(null);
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
    if (me && id === null) void load(me.id, me);
  }, [me, id, load]);

  const sum = useMemo(() => (matches ? summarize(matches, mode) : null), [matches, mode]);
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const n = parsePlayerInput(query);
    if (n) return void load(n);
    // not an id and not a link: a Steam name
    setSearching(true);
    setError(null);
    call<Found[]>("player_search", { query })
      .then(setFound, (x) => {
        const code = String(x).replace(/^.*stats:/, "");
        setError(t(`stats.err_${["offline", "busy"].includes(code) ? code : "server"}`));
        setState("error");
      })
      .finally(() => setSearching(false));
  };
  // the head of the page speaks of all the matches, whatever mode is chosen below
  const whole = useMemo(() => (matches ? summarize(matches, "all") : null), [matches]);
  const person = who ?? (me && me.id === id ? me : null);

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
              <button className="btn btn-primary" type="submit" disabled={state === "loading" || searching || query.trim().length < 2} aria-label={t("stats.show")} title={t("stats.show")}><Icon name="search" size={16} /></button>
              {me && id !== me.id && <button className="btn btn-quiet" type="button" onClick={() => void load(me.id, me)}>{t("stats.mine")}</button>}
            </div>
          </form>
          {found && found.length === 0 && <p className="stats-note">{t("stats.nobody")}</p>}
          {found && found.length > 0 && (
            <ul className="stats-found">
              {found.map((p) => (
                <li key={p.account_id}>
                  <button type="button" onClick={() => void load(p.account_id, { name: p.personaname, avatar: p.avatarfull ?? p.avatar })}>
                    {p.avatarfull || p.avatar ? <img src={p.avatarfull || p.avatar} alt="" loading="lazy" /> : <span className="stats-ph">{p.personaname.slice(0, 1)}</span>}
                    <b>{p.personaname}</b>
                    <small>{p.account_id}</small>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
      </header>

      {error && <p className="form-error">{error}</p>}
      {!me && id === null && state !== "error" && (
        <EmptyState art="stats" title={t("stats.guestTitle")} text={t("stats.guestText")}>
          {code ? <p className="note" role="status">{t("stats.waiting", { code })}</p> : <button className="btn btn-primary" onClick={() => void signIn()}>{t("community.signIn")}</button>}
        </EmptyState>
      )}
      {state === "loading" && (
        <div className="st-wait" role="status">
          <span className="note">{t("stats.loading")}</span>
          {Array.from({ length: 6 }, (_, i) => <i key={i} className="skeleton" />)}
        </div>
      )}

      {sum && whole && id !== null && state !== "loading" && (
        <>
          <Head sum={whole} ru={ru} name={person?.name ?? t("stats.player", { id })} avatar={person?.avatar} id={id} onSite={() => void openExternal(`https://kaemods.cc/${ru ? "ru" : "en"}/stats/player/${id}/`)} />
          <div className="bar-row stats-bar-row">
            <div className="seg" role="radiogroup" aria-label={t("stats.tabs")}>
              {TABS.map((x) => (
                <button key={x} type="button" role="radio" aria-checked={tab === x} className={`seg-btn ${tab === x ? "seg-on" : ""}`} onClick={() => setTab(x)}>{t(`stats.tab_${x}`)}</button>
              ))}
            </div>
            <span className="spacer" />
            <div className="seg" role="radiogroup" aria-label={t("stats.mode")}>
              {MODES.map((m) => (
                <button key={m} type="button" role="radio" aria-checked={mode === m} className={`seg-btn ${mode === m ? "seg-on" : ""}`} onClick={() => setMode(m)}>{t(`stats.mode_${m}`)}</button>
              ))}
            </div>
          </div>
          {sum.recent.length === 0 ? <p className="empty">{t("stats.none")}</p> : tab === "overview" ? <Overview sum={sum} ru={ru} onFind={onFind} /> : tab === "heroes" ? <Heroes sum={sum} ru={ru} /> : <Matches key={mode} list={sum.recent} ru={ru} step={20} />}
        </>
      )}
    </section>
  );
}
