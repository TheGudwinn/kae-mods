import { cover } from "../../lib/nsfw";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type Category, type GameInstall, type InstalledMod, type Mod, type Page, type UpdateReport } from "../../lib/api";
import { catClass, catName, compact, formatBytes } from "../../lib/format";
import Attention, { type AttentionInfo } from "../../components/Attention";
import { useHeroPortraits } from "../../lib/portraits";
import Icon from "../../components/Icons";
import Carousel from "../../components/Carousel";
import Onboarding from "../../components/Onboarding";
import StateMark from "../../components/StateMark";
import { groupState, groupTitle, type ForeignGroup } from "../../lib/foreign";
import { smallThumb, type CachedMod } from "../../lib/modcache";
import { useAppearance } from "../../lib/appearance";
import { openExternal } from "../../lib/open";
import { parseNews, useRemote } from "../../lib/remote";
import PartnerCard from "./PartnerCard";
import sleepnews from "../../assets/partner/sleepnews.png";
import { PARTNER_URL } from "../../lib/partner";
import ForYou from "./ForYou";
import type { AddonContent } from "../../lib/api";

type Props = {
  installed: InstalledMod[] | null;
  /** Mods installed by other managers (one entry per mod) and what the catalog knows about them. */
  groups: ForeignGroup[];
  known: Record<string, CachedMod | null>;
  report: UpdateReport | null;
  busy: boolean;
  /** Every list has been read at least once, so "nothing installed" can be believed. */
  loaded: boolean;
  attention: AttentionInfo | null;
  queuedIds: Set<string>;
  /** Installs right away when there is only one file to choose from, otherwise opens the mod. */
  onInstall: (m: Mod) => void;
  onOpen: (m: Mod) => void;
  onToggle: (id: number, enabled: boolean) => void;
  onToggleForeign: (g: ForeignGroup, enabled: boolean) => void;
  onUpdate: (id: number) => void;
  onGo: (view: "catalog" | "library" | "settings") => void;
  game: GameInstall | null | undefined;
  filesMissing: boolean;
  launched: boolean;
  showOnboarding: boolean;
  onHideOnboarding: () => void;
  onPlay: () => void;
  /** Bring mods over from another manager. */
  onImportOwn: () => void;
  /** A squad link or a build code a friend sent. */
  onInvite: (text: string) => void;
  /** The build in use, and how the mods in the game differ from it. */
  build: { name: string; changed: boolean; added: number; removed: number; onSave: () => void } | null;
  friends: React.ReactNode;
  contents: AddonContent[];
  /** Open the catalog on a category, and on a hero inside it. */
  onBrowse: (category: number | null, sub: number | null) => void;
};

/** GameBanana serves a 530 px thumbnail by default; an 800 px version of the same file exists and is sharp enough for the hero. */
const larger = (url: string) => url.replace("/530-90_", "/800-90_");

export default function Home({ installed, groups, known, report, busy, loaded, attention, queuedIds, onInstall, onOpen, onToggle, onToggleForeign, onUpdate, onGo, game, filesMissing, launched, showOnboarding, onHideOnboarding, onPlay, onBrowse, build, friends, onImportOwn, onInvite, contents }: Props) {
  const [invite, setInvite] = useState("");
  const { t, i18n } = useTranslation();
  const lang = i18n.language.startsWith("en") ? "en" : "ru";
  const news = useRemote("news", parseNews, lang);
  // the partner writes in Russian only
  const posts = useRemote("partner", parseNews, "ru");
  const partnerFeed = lang === "ru" ? (posts ?? []).slice(0, 4) : [];
  const { home: show } = useAppearance();
  const [popular, setPopular] = useState<Mod[] | null>(null);
  const [offline, setOffline] = useState(false);

  useEffect(() => {
    let stale = false;
    call<Page>("search_mods", { query: { text: null, category: null, sort: "most_liked", page: 1, per_page: 13 } }).then(
      (p) => {
        if (stale) return;
        setPopular(p.items);
        setOffline(p.cached_at != null);
      },
      () => !stale && setPopular([]),
    );
    return () => {
      stale = true;
    };
  }, []);

  // Heroes: the second level of Skins.
  const [skins, setSkins] = useState<Category | null>(null);
  const [heroes, setHeroes] = useState<Category[]>([]);
  const [fresh, setFresh] = useState<Mod[]>([]);
  useEffect(() => {
    let stale = false;
    call<Page>("search_mods", { query: { text: null, category: null, sort: "newest", page: 1, per_page: 12 } }).then(
      (p) => !stale && setFresh(p.items),
      () => {},
    );
    return () => {
      stale = true;
    };
  }, []);
  useEffect(() => {
    let stale = false;
    (async () => {
      const top = await call<Category[]>("list_categories", { parent: null });
      const sk = top.find((c) => c.name.toLowerCase() === "skins") ?? null;
      if (stale) return;
      setSkins(sk);
      if (sk) call<Category[]>("list_categories", { parent: sk.id }).then((r) => !stale && setHeroes(r), () => {});
    })().catch(() => {});
    return () => {
      stale = true;
    };
  }, []);

  // The GameBanana icon (40 px) is only used for a hero without a portrait.
  const heroPic = useHeroPortraits();
  const portrait = (c: Category) => heroPic(c.name) ?? c.icon;

  const mods = installed ?? [];
  // the banner offers something new: a mod that is already here has nothing to say in the largest place of the page
  const have = new Set([...mods.map((m) => m.remote_id), ...groups.map((g) => g.id)]);
  const hero = loaded ? popular?.find((m) => !have.has(m.id) && !m.nsfw) : undefined;
  // Everything in the game folder counts, not only what this manager installed.
  const total = mods.length + groups.length;
  const enabled = mods.filter((m) => m.enabled).length + groups.filter((g) => g.enabled > 0).length;
  const SHOWN = 4;
  // Enabled mods first in this short list (the library keeps a fixed order).
  const foreignShown = [...groups].sort((a, b) => Number(b.enabled > 0) - Number(a.enabled > 0)).slice(0, Math.max(0, SHOWN - mods.length));
  // nothing is installed yet: the page is about the first mod only
  const first = loaded && installed !== null && total === 0;
  const steps = showOnboarding && !(!!game && total > 0 && launched) && game !== undefined;
  const updateOf = (id: number) => report?.updates.find((u) => u.mod_id === id);
  const disk = mods.reduce((s, m) => s + m.files.reduce((a, f) => a + f.size, 0), 0) + groups.reduce((s, g) => s + g.size, 0);

  const card = (m: Mod) => (
    <li key={m.id}>
      <button className="tcard" onClick={() => onOpen(m)}>
        {m.thumbnail ? <img className={cover(m)} src={m.thumbnail} alt="" loading="lazy" decoding="async" /> : <span className="tcard-ph">{m.name.slice(0, 1)}</span>}
        <span className="tcard-go" aria-hidden="true">
          <Icon name="downloads" size={16} />
        </span>
        <span className="tcard-body">
          <b title={m.name}>{m.name}</b>
          <small>{m.author}</small>
          <span className="tcard-likes">
            <Icon name="heart" size={13} /> {compact(m.likes)}
          </span>
        </span>
      </button>
    </li>
  );

  return (
    <section className="view">
      <header className="view-head">
        <h1 className="view-title">{first ? t(game ? "home.firstTitle" : "onboarding.game") : t("home.title")}</h1>
        {first ? game && <p className="view-sub">{t("home.firstText")}</p> : total > 0 && !build && <p className="view-sub">{t("home.summary", { on: enabled, total, size: formatBytes(disk) })}</p>}
      </header>

      {steps && (
        <Onboarding gameFound={!!game} filesMissing={filesMissing} hasMods={total > 0} launched={launched} onGoSettings={() => onGo("settings")} onPlay={onPlay} onHide={onHideOnboarding} />
      )}

      {first ? (
        <div className="first-grid">
        <div className="first">
          <div className="rowbar-head">
            <h3 className="rowbar-title">{t("home.firstPick")}</h3>
            <button className="btn btn-sm btn-ghost" onClick={() => onGo("catalog")}>
              {t("home.toCatalog")}
            </button>
          </div>
          {popular?.length === 0 && <p className="note">{t("home.noCatalog")}. {t("home.noCatalogHint")}</p>}
          <ul className="tiles catalog-tiles">
            {(popular ?? []).slice(0, 4).map((m) => (
              <li key={m.id} className="tile">
                <button className="tile-cover tile-cover-btn" onClick={() => onOpen(m)} aria-label={`${t("catalog.details")}: ${m.name}`}>
                  {m.thumbnail ? <img className={cover(m, "tile-img")} src={m.thumbnail} alt="" decoding="async" /> : <span className="tile-img tile-img-empty" aria-hidden="true">{m.category ? catName(t, m.category) : ""}</span>}
                  <span className="tile-likes">
                    <Icon name="heart" size={13} /> {compact(m.likes)}
                  </span>
                </button>
                <div className="tile-body">
                  <div className="tile-title" title={m.name}>{m.name}</div>
                  {m.category && <span className={`tile-cat ${catClass(m.category)}`}>{catName(t, m.category)}</span>}
                </div>
                <div className="tile-actions">
                  <button className={`btn btn-sm ${queuedIds.has(m.id) ? "btn-wait" : ""}`} disabled={busy || !game || queuedIds.has(m.id)} onClick={() => onInstall(m)}>
                    {queuedIds.has(m.id) ? t("drawer.queued") : t("drawer.install")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
          {game && <p className="note first-found">✓ {t("settings.game.current", { path: game.root })} <button type="button" className="btn btn-sm btn-quiet" onClick={() => onGo("settings")}>{t("home.otherFolder")}</button></p>}
        </div>
        <aside className="first-doors">
          <div className="panel">
            <h3 className="panel-title">{t("home.bringTitle")}</h3>
            <p className="note">{t("home.bringText")}</p>
            <button type="button" className="btn" onClick={onImportOwn}>{t("home.bring")}</button>
          </div>
          <form className="panel" onSubmit={(e) => (e.preventDefault(), invite.trim() && onInvite(invite.trim()))}>
            <h3 className="panel-title">{t("home.friendTitle")}</h3>
            <input className="field" value={invite} placeholder={t("home.friendHint")} aria-label={t("home.friendHint")} onChange={(e) => setInvite(e.target.value)} />
            <button type="submit" className="btn" disabled={!invite.trim()}>{t("home.friendOpen")}</button>
          </form>
          <PartnerCard url={PARTNER_URL} />
        </aside>
        </div>
      ) : (
      <div className={`home ${show.hero && show.mine ? "" : "home-solo"} ${build ? "home-with-build" : ""}`}>
        {build && (
          <div className="home-build block">
            <div>
              <small>{t("home.nowBuild")}</small>
              <h2 title={build.name}>{build.name}</h2>
              <p className="note">
                {t("home.summary", { on: enabled, total, size: formatBytes(disk) })}
                {build.changed && (
                  <>
                    {" "}· {t("home.sinceSave")} <span className="is-ok">+{build.added}</span> <span className="is-changed">−{build.removed}</span>
                    <button className="btn btn-sm home-save" disabled={busy} onClick={build.onSave}>{t("profiles.saveChanges")}</button>
                  </>
                )}
              </p>
            </div>
            <ul className="home-build-pics">
              {mods.filter((m) => m.enabled).slice(0, 8).map((m) => (
                <li key={m.id} title={m.name}>
                  {m.remote_id && known[m.remote_id]?.thumbnail ? <img src={smallThumb(known[m.remote_id]!.thumbnail!)} alt={m.name} loading="lazy" /> : <span>{m.name.slice(0, 1)}</span>}
                </li>
              ))}
            </ul>
          </div>
        )}

        {show.hero && !build && (
          <div className="hero">
            {hero?.thumbnail && <img className="hero-art" src={larger(hero.thumbnail)} alt="" decoding="async" />}
            <div className="hero-body">
              <span className="tag-pill">{t("home.popularNow")}</span>
              {hero ? (
                <>
                  <h2 className="hero-title">{hero.name}</h2>
                  <p className="hero-meta">
                    {[hero.author, hero.category && catName(t, hero.category)].filter(Boolean).join(" · ")}
                    <span className="like like-inline">
                      <Icon name="heart" /> {compact(hero.likes)}
                    </span>
                  </p>
                  <div className="row">
                    <button className="btn" onClick={() => onOpen(hero)}>
                      {t("home.open")}
                    </button>
                    <button className="btn btn-quiet" onClick={() => onGo("catalog")}>
                      {t("home.toCatalog")}
                    </button>
                  </div>
                </>
              ) : (
                <>
                  <h2 className="hero-title">{!popular || !loaded ? "…" : popular.length > 0 ? t("home.haveAll") : t("home.noCatalog")}</h2>
                  {popular && popular.length === 0 && <p className="hero-meta">{t("home.noCatalogHint")}</p>}
                </>
              )}
              {offline && <p className="note note-warn">{t("home.offline")}</p>}
            </div>
          </div>
        )}

        <ForYou contents={contents} heroes={heroes} have={have} queuedIds={queuedIds} busy={busy} onOpen={onOpen} onInstall={onInstall} />

        {show.popular && (
          <div className="popular">
            {heroes.length > 0 && skins && (
              <Carousel className="heroes" title={t("home.heroes")}>
                {heroes.map((c) => (
                  <li key={c.id}>
                    <button className="hero-chip" title={t("home.pickHero", { name: c.name })} aria-label={t("home.pickHero", { name: c.name })} onClick={() => onBrowse(skins.id, c.id)}>
                      {portrait(c) ? <img src={portrait(c)!} alt="" loading="lazy" decoding="async" /> : <span className="hero-chip-ph">{c.name.slice(0, 1)}</span>}
                      <span className="hero-chip-name">{c.name}</span>
                    </button>
                  </li>
                ))}
              </Carousel>
            )}
            {fresh.length > 0 && (
              <Carousel
                title={t("home.fresh")}
                action={
                  <button className="btn btn-sm btn-ghost" onClick={() => onBrowse(null, null)}>
                    {t("home.seeAll")} <Icon name="right" size={14} />
                  </button>
                }
              >
                {fresh.map(card)}
              </Carousel>
            )}
          </div>
        )}

          {show.mine && (
          <div className="panel panel-mine">
            <h3 className="panel-title">{t("home.mine")}</h3>
            {total === 0 ? (
              <div className="empty-panel">
                <p>{t("library.empty")}</p>
                <button className="btn btn-primary" onClick={() => onGo("catalog")}>
                  {t("library.toCatalog")}
                </button>
              </div>
            ) : (
              <ul className="mine-list">
                {mods.slice(0, SHOWN).map((m) => {
                  const up = updateOf(m.id);
                  return (
                    <li key={m.id} className={`mine-row ${m.enabled ? "" : "mine-off"}`}>
                      {m.remote_id && known[m.remote_id]?.thumbnail ? (
                        <img className="mine-thumb" src={smallThumb(known[m.remote_id]!.thumbnail!)} alt="" loading="lazy" decoding="async" />
                      ) : (
                        <div className="plate plate-sm plate-nopic">
                          <span className="no-pic" aria-hidden>KAE<br />MODS</span>
                        </div>
                      )}
                      <div className="mine-name">
                        <b>{m.name}</b>
                        <small>{[m.version && `v${m.version}`, m.enabled ? t("library.enabled") : t("library.disabled")].filter(Boolean).join(" · ")}</small>
                        {up && (
                          <button className="btn btn-sm mine-update" disabled={busy} title={t("library.updateAvailable", { version: up.latest_version ? ` ${up.latest_version}` : "" })} onClick={() => onUpdate(m.id)}>
                            {t("library.update")}
                            {up.latest_version ? ` → ${up.latest_version}` : ""}
                          </button>
                        )}
                      </div>
                      <StateMark state={m.enabled ? "on" : "off"} label={m.name} hint={m.enabled ? t("home.disable") : t("home.enable")} disabled={busy} onClick={() => onToggle(m.id, !m.enabled)} />
                    </li>
                  );
                })}
                {foreignShown.map((g) => {
                  const mod = g.id ? known[g.id] : undefined;
                  const state = groupState(g);
                  return (
                    <li key={g.key} className={`mine-row ${state === "off" ? "mine-off" : ""}`}>
                      {mod?.thumbnail ? <img className="mine-thumb" src={smallThumb(mod.thumbnail)} alt="" loading="lazy" decoding="async" /> : <div className="mine-thumb mine-thumb-empty" />}
                      <div className="mine-name">
                        <b>{groupTitle(g, known, t)}</b>
                        <small>{[mod?.author, formatBytes(g.size)].filter(Boolean).join(" · ")}</small>
                      </div>
                      <StateMark state={state} label={groupTitle(g, known, t)} hint={state === "on" ? t("home.disable") : t("home.enable")} disabled={busy} onClick={() => onToggleForeign(g, state !== "on")} />
                    </li>
                  );
                })}
              </ul>
            )}
            {total > SHOWN && (
              <button className="btn btn-quiet" onClick={() => onGo("library")}>
                {t("home.allMods", { count: total })}
              </button>
            )}
          </div>
          )}

        <aside className="side">
          <div className="side-top">
            <Attention info={attention} calm={steps} />
            {friends}
            {partnerFeed.length === 0 && <PartnerCard url={PARTNER_URL} />}
          </div>
          {partnerFeed.length > 0 && (
            <div className="panel panel-news panel-partner-news">
              <div className="news-head">
                <div className="partner-head">
                  <img src={sleepnews} alt="SleepNews" width={84} height={33} />
                  <div>
                    <h3 className="panel-title">{t("partner.title")}</h3>
                    <span className="note">{t("partner.text")}</span>
                  </div>
                </div>
                <button className="btn btn-sm" onClick={() => void openExternal(PARTNER_URL)}>
                  {t("partner.open")} <Icon name="external" size={12} />
                </button>
              </div>
              <ul className="news-cards">
                {partnerFeed.slice(0, build ? 2 : 4).map((n) => (
                  <li key={n.id}>
                    <button disabled={!n.url} onClick={() => n.url && void openExternal(n.url)}>
                      <span className="news-pic">{n.image ? <img src={n.image} alt="" loading="lazy" referrerPolicy="no-referrer" onError={(e) => e.currentTarget.remove()} /> : null}<i aria-hidden="true">{n.tag ?? "Kae Mods"}</i></span>
                      <small>{[n.tag, n.date && new Date(`${n.date}T12:00:00`).toLocaleDateString(i18n.language, { day: "numeric", month: "long" })].filter(Boolean).join(" · ")}</small>
                      <b>{n.title}</b>
                    </button>
                  </li>
                ))}
              </ul>
            </div>
          )}
          <div className="panel panel-news">
            <div className="news-head">
              <h3 className="panel-title">{t("news.title")}</h3>
              <button className="btn btn-sm" onClick={() => void openExternal(`https://kaemods.cc/${lang}/news/`)}>
                {t("news.all")} <Icon name="external" size={12} />
              </button>
            </div>
            {news && news.length === 0 && <p className="note">{t("news.empty")}</p>}
            <ul className="news-cards" aria-busy={news === null}>
              {news === null && Array.from({ length: 4 }, (_, i) => <li key={i} className="skeleton" aria-hidden="true" />)}
              {news?.slice(0, 4).map((n) => (
                <li key={n.id}>
                  <button disabled={!n.url} onClick={() => n.url && void openExternal(n.url)}>
                    <span className="news-pic">{n.image ? <img src={n.image} alt="" loading="lazy" onError={(e) => e.currentTarget.remove()} /> : null}<i aria-hidden="true">{n.tag ?? "Kae Mods"}</i></span>
                    <small>{[n.tag, n.date && new Date(`${n.date}T12:00:00`).toLocaleDateString(lang === "ru" ? "ru-RU" : "en-US", { day: "numeric", month: "long" })].filter(Boolean).join(" · ")}</small>
                    <b>{n.title}</b>
                    {n.text && <span className="note">{n.text}</span>}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        </aside>
      </div>
      )}
    </section>
  );
}
