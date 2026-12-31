import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type Category, type Mod, type ModDetails, type Page, type Sort } from "../../lib/api";
import { catClass, catName, compact, humanizeError } from "../../lib/format";
import { SearchField } from "../../components/SearchField";
import { Fold } from "../../components/Leave";
import Select from "../../components/Select";
import CatTree from "./CatTree";
import { SoundPic, SoundVolume } from "./SoundPic";
import { isSound } from "../../lib/openmod";
import HeroIcon from "../../components/HeroIcon";
import Icon from "../../components/Icons";
import StateMark from "../../components/StateMark";
import { compare, LIMIT } from "./compareList";
import { autoTranslate } from "../../lib/translate";
import { favMods, toggleFavMod } from "../../lib/favs";
import { cover, nsfwMode } from "../../lib/nsfw";
import EmptyState from "../../components/EmptyState";
import i18n from "../../i18n";
import { dressesHero } from "../../lib/dresses";
import { brokenMods } from "../../lib/health";
import { isInstallable } from "../../lib/format";
import type { ModFile } from "../../lib/api";
import { lazy, Suspense } from "react";

const TryOn = lazy(() => import("./TryOn")); // brings the 3D engine

type Props = {
  installedIds: Set<string>;
  /** What the download queue is doing with a mod right now, by its catalog number. */
  queued: Map<string, { state: string; pct: number | null }>;
  /** The mods installed by this app, by catalog number: their card carries the on/off switch. */
  own: Map<string, { id: number; enabled: boolean }>;
  onToggle: (id: number, enabled: boolean) => void;
  busy: boolean;
  /** Installs right away when there is only one file to choose from, otherwise opens the mod. */
  onInstall: (m: Mod) => void;
  onOpen: (m: Mod) => void;
  /** Text typed in the top-bar search; `n` changes on every submit so the same text can be sent again. */
  search?: { text: string; n: number };
  /** Category (and hero) picked on the home page; `n` changes on every pick. */
  preset?: { category: number | null; sub: number | null; n: number };
  onGoSettings: () => void;
};

const SORTS: Exclude<Sort, "default">[] = ["newest", "most_liked", "latest_modified", "most_viewed"];

function Heart() {
  return (
    <svg width="12" height="12" viewBox="0 0 16 16" aria-hidden="true" fill="currentColor">
      <path d="M8 14.2 2.3 8.6a3.6 3.6 0 0 1 5.1-5.1L8 4.1l.6-.6a3.6 3.6 0 0 1 5.1 5.1L8 14.2Z" />
    </svg>
  );
}

/** Screenshots per mod, fetched once on the first hover and kept for the session. */
const reelCache = new Map<string, Promise<string[]>>();
const reelOf = (id: string) => {
  let p = reelCache.get(id);
  if (!p) {
    p = call<ModDetails>("mod_details", { id }).then((d) => d.images.slice(0, 6), () => []);
    reelCache.set(id, p);
  }
  return p;
};

/** Animated preview on a card: while the pointer is over the cover, the mod's screenshots cross-fade one after another. */
function TileReel({ id }: { id: string }) {
  const host = useRef<HTMLSpanElement>(null);
  const [shots, setShots] = useState<string[]>([]);
  const [on, setOn] = useState(false);
  const [i, setI] = useState(0);

  useEffect(() => {
    const el = host.current?.parentElement;
    if (!el) return;
    let wait = 0;
    const enter = () => {
      wait = window.setTimeout(() => {
        reelOf(id).then((s) => {
          if (s.length > 1) {
            setShots(s);
            setI(0);
            setOn(true);
          }
        });
      }, 350);
    };
    const leave = () => {
      window.clearTimeout(wait);
      setOn(false);
    };
    el.addEventListener("pointerenter", enter);
    el.addEventListener("pointerleave", leave);
    el.addEventListener("focus", enter);
    el.addEventListener("blur", leave);
    return () => {
      window.clearTimeout(wait);
      el.removeEventListener("pointerenter", enter);
      el.removeEventListener("pointerleave", leave);
      el.removeEventListener("focus", enter);
      el.removeEventListener("blur", leave);
    };
  }, [id]);

  useEffect(() => {
    if (!on || shots.length < 2 || window.matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const timer = window.setInterval(() => setI((n) => (n + 1) % shots.length), 1100);
    return () => window.clearInterval(timer);
  }, [on, shots]);

  return (
    <span ref={host} className={`tile-reel ${on ? "on" : ""}`} aria-hidden="true">
      {on && shots.map((s, n) => <img key={s} src={s} alt="" className={n === i ? "cur" : ""} decoding="async" />)}
      {on && (
        <span className="tile-reel-dots">
          {shots.map((s, n) => <i key={s} className={n === i ? "cur" : ""} />)}
        </span>
      )}
    </span>
  );
}

export default function Catalog({ installedIds, queued, own, onToggle, busy, onOpen, onInstall, search, preset, onGoSettings }: Props) {
  const { t } = useTranslation();
  const [text, setText] = useState(search?.text ?? "");
  // trying a skin on straight from its tile: the newest file that passed the virus check
  const [trying, setTrying] = useState<{ mod: Mod; file: ModFile } | null>(null);
  const [fetching, setFetching] = useState<string | null>(null);
  const broken = brokenMods.use();
  const tryOn = (m: Mod) => {
    setFetching(m.id);
    void call<ModDetails>("mod_details", { id: m.id })
      .then(
        (d) => {
          const file = d.files.find((f) => f.av_clean && isInstallable(f.name));
          if (file) setTrying({ mod: m, file });
          else onOpen(m);
        },
        () => onOpen(m),
      )
      .finally(() => setFetching(null));
  };
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState<number | null>(null);
  const [sort, setSort] = useState<Sort>("newest");
  const [page, setPage] = useState(1);
  const [cats, setCats] = useState<Category[] | null>(null);
  /** Sounds live apart from mods on GameBanana: another list with its own sections. */
  const [sounds, setSounds] = useState(false);
  const [data, setData] = useState<Page | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [reload, setReload] = useState(0);
  const [hideInstalled, setHideInstalled] = useState(false);
  const [onlyFavs, setOnlyFavs] = useState(false);
  const picks = compare.use();
  const [tune, setTune] = useState(false);
  const translating = autoTranslate.use();
  const favs = favMods.use();
  const favIds = new Set(favs.map((m) => m.id));
  const nsfw = nsfwMode.use();
  // second level of the category tree: for Skins these are the heroes
  const [sub, setSub] = useState<number | null>(null);
  // the list grows as the page is scrolled instead of switching pages
  const [acc, setAcc] = useState<Mod[]>([]);
  const root = useRef<HTMLElement>(null);
  const sentinel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    let stale = false;
    const got = (list: Category[]) => !stale && setCats(list);
    call<Category[]>("list_categories", { parent: null, sounds }).then((r) => got(r.filter((c) => c.item_count > 0)), () => got([]));
    return () => {
      stale = true;
    };
  }, [sounds]);

  /** Names of the sections by number, and of what lies inside the chosen one. */
  const [names, setNames] = useState<Record<number, string>>({});
  const [inside, setInside] = useState<Record<number, string[]>>({});
  const kinds = category !== null ? (inside[category] ?? []) : [];
  const onNames = useCallback((parent: number | null, list: Category[]) => {
    setNames((n) => ({ ...n, ...Object.fromEntries(list.map((c) => [c.id, c.name])) }));
    if (parent !== null) setInside((x) => ({ ...x, [parent]: list.map((c) => c.name) }));
  }, []);

  const switchKind = (next: boolean) => {
    if (next === sounds) return;
    setSounds(next);
    setCats(null);
    setCategory(null);
    setSub(null);
    setNames({});
    setInside({});
    setData(null);
    setAcc([]);
    setPage(1);
    root.current?.closest(".main")?.scrollTo({ top: 0 });
  };
  const choose = (c: number | null, s: number | null) => {
    setText("");
    setQuery("");
    setCategory(c);
    setSub(s);
    setPage(1);
    root.current?.closest(".main")?.scrollTo({ top: 0 });
  };
  useEffect(() => {
    if (!preset) return;
    switchKind(false); // the home page picks sections of mods
    choose(preset.category, preset.sub);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [preset?.n]);

  useEffect(() => {
    if (search) setText(search.text);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [search?.n]);

  // Debounce typing so every keystroke is not a request.
  useEffect(() => {
    const id = setTimeout(() => {
      setQuery(text.trim());
      setPage(1);
    }, 400);
    return () => clearTimeout(id);
  }, [text]);

  useEffect(() => {
    let stale = false;
    setLoading(true);
    setError(null);
    call<Page>("search_mods", { query: { text: query || null, category: sub ?? category, sort, page, per_page: 24, sounds } }).then(
      (res) => {
        if (stale) return;
        setData(res);
        setAcc((prev) => (page === 1 ? res.items : [...prev, ...res.items.filter((m) => !prev.some((x) => x.id === m.id))]));
        setLoading(false);
      },
      (e) => {
        if (stale) return;
        setError(humanizeError(t, e));
        setLoading(false);
      },
    );
    return () => {
      stale = true;
    };
  }, [query, category, sub, sort, page, reload, sounds, t]);

  const searching = query.length > 0;
  // the site searches the whole catalog, so the chosen section is applied to the answer here
  const section = sub !== null ? names[sub] : category !== null ? names[category] : undefined;
  const within = searching && section && data ? acc.filter((m) => m.category === section || (sub === null && kinds.includes(m.category ?? ""))) : acc;
  const inSection = (m: Mod) => !section || m.category === section || (sub === null && kinds.includes(m.category ?? ""));
  // the favourites are kept on this computer: they are searched here and need no answer from the site
  const base = onlyFavs ? favs.filter((m) => isSound(m.id) === sounds && m.name.toLowerCase().includes(text.trim().toLowerCase()) && inSection(m)) : within;
  const items = base.filter((m) => !(hideInstalled && installedIds.has(m.id)) && !(nsfw === "hide" && m.nsfw));
  const dirty = !!text || category !== null || sub !== null || sort !== "newest" || hideInstalled || onlyFavs;
  const reset = () => {
    setText("");
    setQuery("");
    setCategory(null);
    setSub(null);
    setSort("newest");
    setHideInstalled(false);
    setOnlyFavs(false);
    setPage(1);
  };

  // a narrow section can miss a whole page of answers: look a few pages further before saying there is nothing
  const thin = searching && !!section && within.length === 0 && !!data?.has_more && page < 5;
  useEffect(() => {
    if (thin && !loading) setPage((p) => p + 1);
  }, [thin, loading, page]);

  const more = !onlyFavs && !!data?.has_more && !loading;
  useEffect(() => {
    const el = sentinel.current;
    if (!el || !more) return;
    const io = new IntersectionObserver((entries) => entries[0]?.isIntersecting && setPage((p) => p + 1), { rootMargin: "400px" });
    io.observe(el);
    return () => io.disconnect();
  }, [more, acc.length]);

  return (
    <section className="view" ref={root}>
      <header className="view-head">
        <div className="view-title-row">
          <h1 className="view-title">{t("catalog.title")}</h1>
          {onlyFavs ? <span className="stat">{t("catalog.found", { count: items.length })}</span> : data && !(searching && section) && <span className="stat">{t("catalog.found", { count: data.total })}</span>}
        </div>
        <div className="toolbar bar-row cat-bar">
          <div className="seg" role="radiogroup" aria-label={t("catalog.title")}>
            {[false, true].map((s) => (
              <button key={String(s)} type="button" role="radio" aria-checked={sounds === s} className={`seg-btn ${sounds === s ? "seg-on" : ""}`} onClick={() => switchKind(s)}>
                {t(s ? "catalog.sounds" : "catalog.mods")}
              </button>
            ))}
          </div>
          <SearchField value={text} label={t("catalog.search")} onChange={setText} />
          <button type="button" className="btn btn-sm filters-btn" aria-expanded={tune} onClick={() => setTune(!tune)}>
            <Icon name="sliders" size={16} />
            {t("catalog.filters")}
            {(onlyFavs || hideInstalled) && <span className="seg-count">{Number(onlyFavs) + Number(hideInstalled)}</span>}
          </button>
          <button type="button" className="btn btn-sm filters-btn cmp-btn" aria-pressed={picks.marking} onClick={() => compare.marking(!picks.marking)}>
            <Icon name="layers" size={16} />
            {t("compare.start")}
          </button>
        </div>
        <Fold open={tune}>
          <div className="filters-row">
            <div className="filter-field">
              <small>{t("catalog.order")}</small>
              <Select
                label={t("catalog.order")}
                className="select-sort"
                disabled={searching || onlyFavs}
                value={sort}
                onChange={(v) => {
                  setSort(v as Sort);
                  setPage(1);
                }}
                options={SORTS.map((s) => ({ value: s, label: t(`catalog.sort.${s}`) }))}
              />
            </div>
            {([[onlyFavs, setOnlyFavs, "catalog.onlyFavs"], [hideInstalled, setHideInstalled, "catalog.hideInstalled"], [translating, autoTranslate.set, "translate.auto"]] as const).map(([on, set, key]) => (
              <button key={key} type="button" className="filter-pill" aria-pressed={on} title={key === "translate.auto" ? t("translate.hint") : undefined} onClick={() => set(!on)}>
                <Icon name="check" size={14} />
                {t(key)}
              </button>
            ))}
            <button type="button" className="btn-icon lib-reset" disabled={!dirty} aria-label={t("catalog.reset")} title={t("catalog.reset")} onClick={reset}>
              <Icon name="undo" size={16} />
            </button>
          </div>
        </Fold>
        {sounds && <SoundVolume />}
        {searching && section && (
          <button className="chip chip-off" onClick={() => (setCategory(null), setSub(null), setPage(1))} title={t("catalog.sectionOff")}>
            {t("catalog.inSection", { name: catName(t, section) })}
            <Icon name="close" size={12} />
          </button>
        )}
        {searching && !section && !onlyFavs && <p className="note">{t("catalog.searchNote")}</p>}
        {data?.cached_at && <p className="note note-warn">{t("catalog.offline", { date: new Date(data.cached_at * 1000).toLocaleString(i18n.language) })}</p>}
      </header>

      <div className="cat-layout">
      <CatTree key={String(sounds)} sounds={sounds} cats={cats} category={category} sub={sub} off={false} onChoose={choose} onNames={onNames} />
      <div className="cat-main">
      {error && !data && !onlyFavs && (
        <EmptyState tone="problem" title={t("catalog.errorTitle")} text={error}>
          <button className="btn btn-primary" onClick={() => setReload((n) => n + 1)}>
            {t("catalog.retry")}
          </button>
          <button className="btn" onClick={onGoSettings}>
            {t("catalog.checkNetwork")}
          </button>
        </EmptyState>
      )}
      {error && data && !onlyFavs && (
        <div className="banner" role="alert">
          <span>{error}</span>
          <button className="btn" onClick={() => setReload((n) => n + 1)}>
            {t("catalog.retry")}
          </button>
        </div>
      )}

      {loading && !data && !onlyFavs && (
        <ul className="tiles" aria-hidden="true">
          {Array.from({ length: 8 }, (_, i) => (
            <li key={i}>
              <div className="skeleton skeleton-tile" />
            </li>
          ))}
        </ul>
      )}

      {onlyFavs && items.length === 0 && (
        <EmptyState art="catalog" title={t("catalog.noFavs")} text={t(favs.some((m) => isSound(m.id) === sounds) ? "catalog.noFavsHere" : "catalog.noFavsText")}>
          <button className="btn btn-primary" onClick={reset}>
            {t("catalog.reset")}
          </button>
        </EmptyState>
      )}

      {!onlyFavs && data && items.length === 0 && !loading && !thin && (
        <EmptyState art="catalog" title={t("catalog.emptyTitle")} text={hideInstalled && acc.length > 0 ? t("catalog.allInstalled") : t("catalog.empty")}>
          {dirty && (
            <button className="btn btn-primary" onClick={reset}>
              {t("catalog.reset")}
            </button>
          )}
        </EmptyState>
      )}

      {(onlyFavs || data) && items.length > 0 && (
        <>
          <ul key={`${onlyFavs}${hideInstalled}`} className={`tiles catalog-tiles ${!onlyFavs && loading && page === 1 ? "grid-busy" : ""}`}>
            {items.map((m) => {
              const have = installedIds.has(m.id);
              const mine = own.get(m.id);
              const now = queued.get(m.id);
              return (
                <li key={m.id} className={`tile ${have ? "tile-have" : ""}`}>
                  {m.audio && <SoundPic mod={m} url={m.audio} className="tile-cover" />}
                  {!m.audio && <button className="tile-cover tile-cover-btn" onClick={() => onOpen(m)} aria-label={`${t("catalog.details")}: ${m.name}`}>
                    {m.thumbnail ? (
                      <>
                        <img className={cover(m, "tile-img")} src={m.thumbnail} alt="" loading="lazy" decoding="async" />
                        {!(m.nsfw && nsfw !== "show") && <TileReel id={m.id} />}
                      </>
                    ) : (
                      <span className="tile-img tile-img-empty" aria-hidden="true">
                        {m.category ? catName(t, m.category) : ""}
                      </span>
                    )}
                    <span className="tile-likes">
                      <Heart /> {compact(m.likes)}
                    </span>
                    {have && (
                      <span className="tile-have-badge" aria-hidden="true">
                        <Icon name="check" size={16} />
                      </span>
                    )}
                  </button>}
                  <button type="button" className={`fav-btn fav-tile ${favIds.has(m.id) ? "is-fav" : ""}`} aria-pressed={favIds.has(m.id)} aria-label={`${t(favIds.has(m.id) ? "catalog.unfav" : "catalog.fav")}: ${m.name}`} title={t(favIds.has(m.id) ? "catalog.unfav" : "catalog.fav")} onClick={() => toggleFavMod(m)}>
                    <Icon name="star" size={16} />
                  </button>
                  {!m.audio && (picks.marking || picks.list.length > 0) && (
                    <button type="button" className="tile-mark" aria-pressed={picks.list.some((x) => x.id === m.id)} aria-label={`${t("compare.start")}: ${m.name}`} title={t("compare.start")} disabled={picks.list.length >= LIMIT && !picks.list.some((x) => x.id === m.id)} onClick={() => compare.toggle(m)}>
                      <Icon name="check" size={16} />
                    </button>
                  )}
                  <div className="tile-body">
                    {broken.includes(m.id) && <span className="tile-broken">{t("catalog.broken")}</span>}
                    <div className="tile-title" title={m.name}>
                      {m.audio ? <button type="button" className="tile-name" onClick={() => onOpen(m)}>{m.name}</button> : m.name}
                    </div>
                    {m.category && (
                      <span className={`tile-cat ${catClass(m.category)}`}>
                        <HeroIcon name={m.category} className="tag-ico" />
                        {catName(t, m.category)}
                      </span>
                    )}
                  </div>
                  <div className="tile-actions">
                    {/* one place goes through the whole way: install, progress, on */}
                    {now ? (
                      <span className="tile-progress" role="status" style={{ ["--p" as string]: `${now.pct ?? 0}%` }}>
                        {now.state === "downloading" && now.pct != null ? t("catalog.getting", { pct: now.pct }) : now.state === "installing" ? t("catalog.placing") : now.state === "paused" ? t("catalog.paused") : t("drawer.queued")}
                      </span>
                    ) : mine ? (
                      <span className="tile-state">
                        <span>{mine.enabled ? t("catalog.on") : t("catalog.off")}</span>
                        <StateMark state={mine.enabled ? "on" : "off"} label={m.name} hint={mine.enabled ? t("home.disable") : t("home.enable")} disabled={busy} onClick={() => onToggle(mine.id, !mine.enabled)} />
                      </span>
                    ) : have ? (
                      <span className="tile-done">
                        <Icon name="check" size={16} />
                        {t("catalog.installed")}
                      </span>
                    ) : (
                      <>
                        {!m.audio && dressesHero(m.category) && (
                          <button type="button" className="btn btn-sm btn-ghost" title={t("tryOn.hint")} disabled={fetching === m.id} onClick={() => tryOn(m)}>
                            {fetching === m.id ? "…" : t("tryOn.open")}
                          </button>
                        )}
                        <button className="btn btn-sm" disabled={busy} onClick={() => onInstall(m)}>
                          {t("drawer.install")}
                        </button>
                      </>
                    )}
                  </div>
                </li>
              );
            })}
          </ul>
          {!onlyFavs && data && <div ref={sentinel} className="more" aria-live="polite">
            {loading ? (
              <span className="more-spin" aria-label={t("catalog.loadingMore")} />
            ) : data.has_more ? (
              <button className="btn" onClick={() => setPage((p) => p + 1)}>
                {t("catalog.showMore")}
              </button>
            ) : (
              <span className="stat">{t("catalog.end", { count: items.length })}</span>
            )}
          </div>}
        </>
      )}
      </div>
      </div>
      {trying && (
        <Suspense fallback={null}>
          <TryOn modId={trying.mod.id} name={trying.mod.name} file={trying.file} onClose={() => setTrying(null)} onInstall={() => (setTrying(null), onInstall(trying.mod))} />
        </Suspense>
      )}
    </section>
  );
}
