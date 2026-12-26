import Leave from "../../components/Leave";
import { useHeroPortraits } from "../../lib/portraits";
import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type AddonContent, type InstalledMod } from "../../lib/api";
import { groupTitle, type ForeignGroup } from "../../lib/foreign";
import { skinsByHero, type Skin } from "../../lib/heroSkins";
import { defaultKey, randomSkins, togglePool } from "../../lib/randomskins";
import type { CachedMod } from "../../lib/modcache";
import { HEROES } from "../../lib/heroes";
import Icon from "../../components/Icons";
import EmptyState from "../../components/EmptyState";
import EntranceButton from "../entrance/Entrance";
import HeroViewer from "./HeroViewer";
import Looks from "../looks/Looks";
import type { LookPreview } from "../../lib/looks";
import Wardrobe from "../wardrobe/Wardrobe";
import TeamRoom from "../squad/TeamRoom";

type Props = {
  mods: InstalledMod[] | null;
  groups: ForeignGroup[];
  known: Record<string, CachedMod | null>;
  contents: AddonContent[];
  gameFound: boolean;
  onToggle: (modId: number, enabled: boolean) => void;
  onToggleForeign: (g: ForeignGroup, enabled: boolean) => void;
  onGoCatalog: () => void;
  onAlbum: () => void;
  onCity: () => void;
  /** Opened by a link to a squad. */
  team?: boolean;
  /** Opens the catalog searching for this text (a hero name). */
  onFind: (text: string) => void;
  /** Mods were switched from here (a look was put on or taken off). */
  onChanged: () => void;
};

/** A hero picture fetched through the app (shrunk and kept on disk), shown once it has arrived. */
function ArtImage({ url, className }: { url: string; className: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let stale = false;
    let made: string | null = null;
    call<ArrayBuffer | number[]>("hero_art", { url, width: 960 }).then(
      (raw) => {
        if (stale) return;
        made = URL.createObjectURL(new Blob([raw instanceof ArrayBuffer ? raw : new Uint8Array(raw)], { type: "image/jpeg" }));
        setSrc(made);
      },
      () => {},
    );
    return () => {
      stale = true;
      if (made) URL.revokeObjectURL(made);
    };
  }, [url]);
  return src ? <img className={className} src={src} alt="" draggable={false} /> : <span className={className} aria-hidden="true" />;
}

/** Poster material of a hero (see the `hero_posters` command). */
type Poster = { name: string; tags: string[]; role: string; lore: string; color: string | null; background: string | null; cutout: string | null };
const heroKey = (name: string) => name.toLowerCase().replace(/^the /, "").replace(/[^\p{L}\p{N}]/gu, "");

export default function Skins({ mods, groups, known, contents, gameFound, onToggle, onToggleForeign, onGoCatalog, onFind, onAlbum, onCity, team, onChanged }: Props) {
  const { t, i18n } = useTranslation();
  const [posters, setPosters] = useState<Record<string, Poster>>({});
  useEffect(() => {
    let stale = false;
    call<Record<string, Poster>>("hero_posters", { lang: i18n.language.startsWith("ru") ? "russian" : "english" }).then(
      (r) => !stale && setPosters(r ?? {}),
      () => {},
    );
    return () => {
      stale = true;
    };
  }, [i18n.language]);
  const addonTitles = useMemo(() => {
    const bare = (n: string) => n.replace(/\.disabled$/i, "");
    return Object.fromEntries([
      ...groups.flatMap((g) => g.files.map((f) => [bare(f.name), groupTitle(g, known, t)] as const)),
      ...(mods ?? []).flatMap((m) => m.files.map((f) => [bare(f.name), m.name] as const)),
    ]);
  }, [groups, mods, known, t]);
  // hero portraits for the list (a hero without one just shows the name)
  const heroPic = useHeroPortraits();
  const portrait = (name: string) => heroPic(name);
  const [query, setQuery] = useState("");
  const [posterOpen, setPosterOpen] = useState(false);
  // favourite heroes are a personal list kept on this computer
  const [favs, setFavs] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem("kae.favHeroes") ?? "[]") as string[];
    } catch {
      return [];
    }
  });
  const toggleFav = (name: string) =>
    setFavs((cur) => {
      const next = cur.includes(name) ? cur.filter((x) => x !== name) : [...cur, name];
      try {
        localStorage.setItem("kae.favHeroes", JSON.stringify(next));
      } catch {
        /* the list lasts until restart */
      }
      return next;
    });
  const [picked, setPicked] = useState<string | null>(null);
  // undefined: what the hero wears now; null: the base game's model; a string: that mod's file
  const [preview, setPreview] = useState<string | null | undefined>(undefined);

  const [tab, setTab] = useState<"skins" | "looks">("skins");
  const [look, setLook] = useState<LookPreview | null>(null);
  const [rev, setRev] = useState(0);

  const byHero = useMemo(() => skinsByHero(mods ?? [], groups, known, contents, t), [mods, groups, known, contents, t]);
  const random = randomSkins.use();
  const [room, setRoom] = useState<"heroes" | "wardrobe" | "party">(team ? "party" : "heroes");

  const roster = HEROES;

  const list = roster.filter((h) => h.name.toLowerCase().includes(query.trim().toLowerCase()));
  const hero = roster.find((h) => h.name === picked) ?? list.find((h) => byHero.has(h.name)) ?? list[0] ?? null;
  const skins = hero ? [...(byHero.get(hero.name) ?? [])].sort((a, b) => a.slot - b.slot) : [];
  // when files overlap the game is assumed to take the lowest slot (not verified in the game)
  const wearing = skins.find((s) => s.enabled) ?? null;
  const shown = preview === undefined ? (wearing?.file ?? null) : preview;
  const viewed = tab === "looks" ? look : null;
  const viewAddon = tab === "looks" ? (viewed ? viewed.addon : (wearing?.file ?? null)) : shown;
  const viewSkin = skins.find((s) => s.file === viewAddon) ?? null;

  if (!gameFound) return <EmptyState art="skins" title={t("skins.noGame")} text={t("skins.noGameText")} />;

  const toggle = (s: Skin) => {
    if (s.own != null) onToggle(s.own, !s.enabled);
    else if (s.foreign) onToggleForeign(s.foreign, !s.enabled);
  };
  const dice = (id: string, title: string) => (
    <button type="button" className={`btn-icon skin-dice ${random.pool.includes(id) ? "is-fav" : ""}`} aria-pressed={random.pool.includes(id)} aria-label={`${t("skins.randomPick")}: ${title}`} title={t("skins.randomPick")} onClick={() => togglePool(id)}>
      <Icon name="dice" size={16} />
    </button>
  );
  const pick = (name: string) => {
    setPicked(name);
    setPreview(undefined);
  };

  const head = (
    <div className="view-head view-title-row">
      <h1 className="view-title">{t("skins.title")}</h1>
      <div className="seg wd-switch" role="radiogroup">
        {(["heroes", "wardrobe", "party"] as const).map((r) => (
          <button key={r} type="button" className="seg-btn" role="radio" aria-checked={room === r} onClick={() => setRoom(r)}>
            {t(r === "heroes" ? "wardrobe.heroes" : `${r}.title`)}
          </button>
        ))}
      </div>
      <div className="head-actions">
        <button type="button" className="btn" onClick={onCity}>
          {t("city.title")}
        </button>
        <button type="button" className="btn" onClick={onAlbum}>
          {t("album.open")}
        </button>
      </div>
    </div>
  );
  if (room === "party")
    return (
      <div className="view skins">
        {head}
        <TeamRoom byHero={byHero} mods={mods} groups={groups} onChanged={onChanged} />
      </div>
    );
  if (room === "wardrobe")
    return (
      <div className="view skins">
        {head}
        <Wardrobe
          byHero={byHero}
          onToggle={toggle}
          onOpen={(name) => {
            setRoom("heroes");
            setQuery("");
            pick(name);
          }}
        />
      </div>
    );

  return (
    <div className="view skins">
      {head}
      <div className="skins-grid">
        <aside className="skins-heroes block">
          <input className="field" placeholder={t("skins.search")} value={query} onChange={(e) => setQuery(e.target.value)} />
          <div className="skins-scroll">
            <h4 className="skins-group">{t("skins.favorites")}</h4>
            <ul>
              {list.filter((h) => favs.includes(h.name)).map((h) => {
              const all = byHero.get(h.name) ?? [];
              const on = all.filter((s) => s.enabled).sort((a, b) => a.slot - b.slot)[0];
              const fav = favs.includes(h.name);
              return (
                <li key={h.name} className="skins-li">
                  <button className="skins-hero" aria-current={hero?.name === h.name ? "true" : undefined} onClick={() => pick(h.name)}>
                    {portrait(h.name) ? <img className="skins-hero-ico" src={portrait(h.name)} alt="" loading="lazy" /> : <span className="skins-hero-ico skins-hero-ph" aria-hidden="true">{h.name.slice(0, 1)}</span>}
                    <span className="skins-hero-name">{h.name}</span>
                    <span className="skins-hero-sub">{on ? on.title : t("skins.default")}</span>
                    {all.length > 0 && <span className="rail-badge">{all.length}</span>}
                  </button>
                  <button type="button" className={`skins-star ${fav ? "is-fav" : ""}`} aria-pressed={fav} aria-label={fav ? t("skins.unfav") : t("skins.fav")} title={fav ? t("skins.unfav") : t("skins.fav")} onClick={() => toggleFav(h.name)}>
                    <svg width="16" height="16" viewBox="0 0 24 24" fill={fav ? "currentColor" : "none"} stroke="currentColor" strokeWidth="2" strokeLinejoin="round" aria-hidden="true">
                      <path d="m12 3.2 2.6 5.5 6 .8-4.4 4.2 1.1 6-5.3-2.9-5.3 2.9 1.1-6L3.4 9.5l6-.8z" />
                    </svg>
                  </button>
                </li>
              );
              })}
              {!list.some((h) => favs.includes(h.name)) && <li className="skins-empty">{t("skins.favHint")}</li>}
            </ul>
            <h4 className="skins-group">{t("skins.allHeroes")}</h4>
            <ul>
              {list.filter((h) => !favs.includes(h.name)).map((h) => {
              const all = byHero.get(h.name) ?? [];
              const on = all.filter((s) => s.enabled).sort((a, b) => a.slot - b.slot)[0];
              const fav = favs.includes(h.name);
              return (
                <li key={h.name} className="skins-li">
                  <button className="skins-hero" aria-current={hero?.name === h.name ? "true" : undefined} onClick={() => pick(h.name)}>
                    {portrait(h.name) ? <img className="skins-hero-ico" src={portrait(h.name)} alt="" loading="lazy" /> : <span className="skins-hero-ico skins-hero-ph" aria-hidden="true">{h.name.slice(0, 1)}</span>}
                    <span className="skins-hero-name">{h.name}</span>
                    <span className="skins-hero-sub">{on ? on.title : t("skins.default")}</span>
                    {all.length > 0 && <span className="rail-badge">{all.length}</span>}
                  </button>
                  <button type="button" className={`skins-star ${fav ? "is-fav" : ""}`} aria-pressed={fav} aria-label={fav ? t("skins.unfav") : t("skins.fav")} title={fav ? t("skins.unfav") : t("skins.fav")} onClick={() => toggleFav(h.name)}>
                    <svg width="16" height="16" viewBox="0 0 24 24" fill={fav ? "currentColor" : "none"} stroke="currentColor" strokeWidth="2" strokeLinejoin="round" aria-hidden="true">
                      <path d="m12 3.2 2.6 5.5 6 .8-4.4 4.2 1.1 6-5.3-2.9-5.3 2.9 1.1-6L3.4 9.5l6-.8z" />
                    </svg>
                  </button>
                </li>
              );
              })}
            </ul>
          </div>
        </aside>
        <div className="skins-stage">
        <aside className="skins-preview block">
          <h3 className="block-title">{t("skins.preview")}</h3>
          <p className="note">{viewed ? viewed.title : viewSkin ? viewSkin.title : t("skins.default")}</p>
          {hero && <EntranceButton key={hero.name} hero={hero} addonTitles={addonTitles} />}
          {hero && <HeroViewer hero={hero.codes[0]} codes={viewSkin ? [viewSkin.code, ...hero.codes] : hero.codes} addon={viewAddon} addonTitles={addonTitles} look={viewed} rev={rev} />}
        </aside>
        <section className="skins-center">
          {hero && (
            <>
              <div className="block skins-head">
                <div className="skins-head-row">
                  <h2 className="block-title">{hero.name}</h2>
                  <button type="button" className="btn btn-sm skins-poster-btn" onClick={() => setPosterOpen(true)}>
                    {t("skins.poster")}
                  </button>
                </div>
                <p className="note">
                  {t("skins.wearing")}: <b>{wearing ? wearing.title : t("skins.default")}</b> · {t("skins.count", { count: skins.length })}
                </p>
                {(skins.length > 0 || random.on) && (
                  <label className="check skins-random" title={t("skins.randomText")}>
                    <input type="checkbox" checked={random.on} onChange={(e) => randomSkins.set((s) => ({ ...s, on: e.target.checked }))} />
                    <span>{t("skins.random")}</span>
                  </label>
                )}
                {random.on && <p className="note">{t("skins.randomText")}</p>}
                <div className="seg" role="radiogroup" aria-label={t("looks.tabs")}>
                  {(["skins", "looks"] as const).map((k) => (
                    <button key={k} type="button" role="radio" aria-checked={tab === k} className="seg-btn" onClick={() => setTab(k)}>
                      {t(k === "skins" ? "looks.tabSkins" : "looks.tabLooks")}
                    </button>
                  ))}
                </div>
              </div>
              {tab === "looks" ? (
                <Looks
                  hero={hero}
                  mods={mods}
                  groups={groups}
                  onHero={pick}
                  onPreview={setLook}
                  onChanged={() => {
                    setRev((n) => n + 1);
                    onChanged();
                  }}
                />
              ) : (
                <>
              <div className="block skins-find">
                <div>
                  <b>{t("skins.findTitle")}</b>
                  <p className="note">{t("skins.findText", { name: hero.name })}</p>
                </div>
                <button className="btn" onClick={() => onFind(hero.name)}>
                  {t("skins.findBtn", { name: hero.name })}
                </button>
              </div>
              <div className="skins-list">
                <div className="skin-card-wrap">
                  <button className="skin-card" aria-pressed={shown === null} onClick={() => setPreview(null)}>
                    <span className="skin-thumb skin-thumb-default" />
                    <b>{t("skins.default")}</b>
                  </button>
                  <div className="skin-foot">
                    <span className="skin-state">{t("skins.defaultText")}</span>
                    {random.on && dice(defaultKey(hero.name), t("skins.default"))}
                  </div>
                </div>
                {skins.map((s) => (
                  <div key={s.key} className={`skin-card-wrap ${s.enabled ? "skin-on" : ""}`}>
                    <button className="skin-card" aria-pressed={shown === s.file} onClick={() => setPreview(s.file)}>
                      {s.thumb ? <img className="skin-thumb" src={s.thumb} alt="" loading="lazy" /> : <span className="skin-thumb skin-thumb-default" />}
                      <b>{s.title}</b>
                    </button>
                    <div className="skin-foot">
                      <span className={`skin-state ${s.enabled ? "skin-state-on" : ""}`}>{s.enabled ? (s === wearing ? t("skins.worn") : t("skins.on")) : t("skins.off")}</span>
                      {random.on && dice(s.rid, s.title)}
                      <button className="btn btn-sm" onClick={() => toggle(s)}>
                        {s.enabled ? t("skins.disable") : t("skins.enable")}
                      </button>
                    </div>
                  </div>
                ))}
              </div>
              {skins.length === 0 && (
                <p className="note">
                  {t("skins.none")}{" "}
                  <button className="link" onClick={onGoCatalog}>
                    {t("skins.browse")}
                  </button>
                </p>
              )}
                </>
              )}
            </>
          )}
        </section>
        </div>
      </div>
      <Leave top>
      {posterOpen && hero && (
        <>
          <div className="scrim" onClick={() => setPosterOpen(false)} />
          <div className="modal-wrap" onClick={() => setPosterOpen(false)}>
            <section className="poster-modal" role="dialog" aria-modal="true" aria-label={hero.name} onClick={(e) => e.stopPropagation()}>
              <button type="button" className="poster-close" aria-label={t("skins.posterClose")} onClick={() => setPosterOpen(false)}>
                <Icon name="close" size={18} />
              </button>
              {(() => {
                const poster = posters[heroKey(hero.name)];
                return (
                  <header className="hero-poster" style={{ ...(poster?.color ? { "--hero": poster.color } : {}), "--n": Math.max(4, (poster?.name ?? hero.name).length) } as React.CSSProperties}>
                    {poster?.background && <ArtImage key={poster.background} className="hero-poster-bg" url={poster.background} />}
                    {poster?.cutout && <img key={poster.cutout} className="hero-poster-cut" src={poster.cutout} alt="" decoding="async" draggable={false} />}
                    <div className="hero-poster-body">
                      {poster?.role && <span className="hero-poster-role">{poster.role}</span>}
                      <h2 className="hero-poster-name">{poster?.name ?? hero.name}</h2>
                      {poster && poster.tags.length > 0 && (
                        <div className="hero-poster-tags">
                          {poster.tags.map((x) => (
                            <span key={x} className="hero-sticker">
                              {x}
                            </span>
                          ))}
                        </div>
                      )}
                      {poster?.lore && <p className="hero-poster-lore">{poster.lore}</p>}
                      <p className="hero-poster-wear">
                        {t("skins.wearing")}: <b>{wearing ? wearing.title : t("skins.default")}</b> · {t("skins.count", { count: skins.length })}
                      </p>
                    </div>
                  </header>
                );
              })()}
            </section>
          </div>
        </>
      )}
      </Leave>
    </div>
  );
}
