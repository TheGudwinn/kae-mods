/** The shared album: the squad gathers one world together, every hero is taken by one player. */
import { useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import { call } from "../../lib/api";
import { heroOfCode, HEROES } from "../../lib/heroes";
import { cover } from "../../lib/nsfw";
import { useHeroPortraits } from "../../lib/portraits";
import { useModInfo } from "../../lib/thumbs";
import { byHero as heroesOf, type Skin, type World } from "../album/model";
import { drawLineup } from "../album/picture";
import { openWorld, picks, useAlbums } from "../album/state";
import { saveCapture } from "../skins/viewerConfig";
import { takenIn, type TeamAlbum as AlbumData } from "./model";
import { Over, useTry, type PartProps } from "./parts";
import { squads } from "./squad";
import "../album/album.css";

type Props = PartProps & { album: AlbumData; installed: ReadonlySet<string>; onAlbum: () => void };
const codeOf = (hero: string) => HEROES.find((h) => h.name === hero)?.codes[0] ?? "";

export default function TeamAlbum({ squad, album, onSquad, locked, busy, error, run, onNote, onChanged, installed, onAlbum }: Props) {
  const { t, i18n } = useTranslation();
  const albums = useAlbums();
  const portrait = useHeroPortraits();
  const [hero, setHero] = useState<string | null>(null);
  const [asked, setAsked] = useState<ReadonlySet<string>>(new Set());
  const [tryOn, tryView] = useTry(run);
  const own = squad.owner === squad.me;
  const world = albums.worlds.find((w) => w.id === album.world);
  const title = (w: World) => (i18n.language.startsWith("ru") ? w.name.ru : w.name.en);
  const info = useModInfo(world ? world.skins.map((s) => s.mod) : albums.worlds.flatMap((w) => [...heroesOf(w).values()].slice(0, 4).map((l) => l[0].mod)));
  const choose = (id: string | null) => void run(async () => onSquad(await squads.world(squad.id, id)));

  if (!album.world)
    return (
      <section className="sq-part">
        <p className="note sq-lead">{t("squad.album.text")}</p>
        <ul className="alb-worlds">
          {albums.worlds.map((w) => (
            <li key={w.id}>
              <button type="button" className="alb-world" disabled={locked} onClick={() => choose(w.id)}>
                <span className="alb-strip" aria-hidden="true">
                  {[...heroesOf(w).values()].slice(0, 4).map(([s]) => {
                    const m = info[s.mod];
                    return m?.thumbnail ? <img key={s.mod} className={cover(m)} src={m.thumbnail} alt="" loading="lazy" decoding="async" /> : <i key={s.mod} />;
                  })}
                </span>
                <b>{title(w)}</b>
                <small>{t("squad.album.heroes", { count: heroesOf(w).size })}</small>
              </button>
            </li>
          ))}
        </ul>
      </section>
    );
  if (!world)
    return (
      <section className="sq-part">
        <p className="note">{t("squad.album.unknown")}</p>
        {own && (
          <button type="button" className="btn" disabled={locked} onClick={() => choose(null)}>
            {t("squad.album.other")}
          </button>
        )}
      </section>
    );

  const heroes = heroesOf(world);
  const taken = takenIn(squad, album, heroes, (code) => heroOfCode(code)?.name ?? null);
  const full = taken.size === heroes.size;
  const take = (name: string, mod: string | null) =>
    void run(async () => {
      onSquad(await squads.take(squad.id, codeOf(name), mod));
      setHero(null);
    });
  const install = (s: Skin) =>
    void run(async () => {
      await call("enqueue_install", { modId: s.mod, fileId: null }).catch((e) => {
        if (!/already_(installed|queued)/.test(String(e))) throw e;
      });
      setAsked((a) => new Set([...a, s.mod]));
      onChanged();
    });
  const poster = () =>
    void run(async () => {
      const cells = [...taken].map(([name, c]) => ({ image: info[c.skin.mod]?.thumbnail ?? null, who: c.skin.as, hero: `${name} · ${c.member.name}` }));
      cells.sort((a, b) => a.hero.localeCompare(b.hero));
      const blob = await drawLineup(title(world), t("squad.album.posterSub", { name: squad.name }), cells);
      if (await saveCapture(blob, `kae-squad-${world.id}`, "png", t("album.picture"))) onNote(t("album.pictureSaved"));
    });
  /** The personal album does the downloading and the switching; it starts with what the squad has chosen. */
  const gather = () => {
    picks.set((all) => ({ ...all, [world.id]: { ...all[world.id], ...Object.fromEntries([...taken].map(([name, c]) => [name, c.skin.mod])) } }));
    openWorld.set(world.id);
    onAlbum();
  };
  const holder = hero ? taken.get(hero) : undefined;

  return (
    <section className="sq-part alb-shared">
      <div className="alb-head">
        <div>
          <h2 className="block-title">{title(world)}</h2>
          <p className="note">{t("squad.album.progress", { have: taken.size, total: heroes.size })}</p>
          <span className="alb-bar alb-bar-wide" aria-hidden="true">
            <i style={{ transform: `scaleX(${taken.size / heroes.size})` }} />
          </span>
        </div>
        <div className="head-actions">
          {(own || !album.taken.length) && (
            <button type="button" className="btn" disabled={locked} title={album.taken.length ? t("squad.album.otherHint") : undefined} onClick={() => choose(null)}>
              {t("squad.album.other")}
            </button>
          )}
          <button type="button" className="btn" disabled={locked || !taken.size} title={t("squad.album.gatherHint")} onClick={gather}>
            {t("squad.album.gather")}
          </button>
        </div>
      </div>
      {full && (
        <div className="alb-reward">
          <div>
            <b>{t("squad.album.fullTitle")}</b>
            <span>{t("squad.album.fullText")}</span>
          </div>
          <button type="button" className="btn btn-primary" disabled={locked} onClick={poster}>
            {t("squad.album.poster")}
          </button>
        </div>
      )}
      <ul className="alb-grid">
        {HEROES.filter((h) => heroes.has(h.name)).map((h) => {
          const c = taken.get(h.name);
          const m = c && info[c.skin.mod];
          const face = portrait(h.name);
          return (
            <li key={h.name}>
              <button type="button" className={`alb-slot ${c ? "alb-have" : "alb-missing"}`} disabled={locked} onClick={() => setHero(h.name)}>
                <span className="alb-pic">{m?.thumbnail ? <img className={cover(m)} src={m.thumbnail} alt="" loading="lazy" decoding="async" /> : face && <img className="alb-face" src={face} alt="" />}</span>
                <b>{c ? c.skin.as : h.name}</b>
                <small>{c ? `${h.name} · ${c.member.id === squad.me ? t("squad.album.me") : c.member.name}` : t("squad.album.free")}</small>
              </button>
            </li>
          );
        })}
      </ul>

      <Over onClose={() => setHero(null)}>
        {hero && (
          <Dialog className="pick alb-pick" label={t("album.who", { name: hero })} onClose={() => setHero(null)}>
            <h2 className="pick-title">{t("album.who", { name: hero })}</h2>
            <p className="note">{holder && holder.member.id !== squad.me ? t("squad.album.takenBy", { name: holder.member.name }) : t("squad.album.need")}</p>
            <ul className="alb-options alb-scroll">
              {(heroes.get(hero) ?? []).map((s) => {
                const m = info[s.mod];
                const on = holder?.skin.mod === s.mod;
                return (
                  <li key={s.mod} className={on ? "alb-on" : ""}>
                    <div className="alb-choose">
                      <span className="alb-thumb">{m?.thumbnail && <img className={cover(m)} src={m.thumbnail} alt="" />}</span>
                      <span>
                        <b>{s.as}</b>
                        <small>{m?.name ?? `#${s.mod}`}</small>
                      </span>
                    </div>
                    <button type="button" className="btn btn-small" disabled={locked} onClick={() => tryOn(s.mod)}>
                      3D
                    </button>
                    {(!holder || holder.member.id === squad.me) &&
                      !on &&
                      (installed.has(s.mod) ? (
                        <button type="button" className="btn btn-small btn-primary" disabled={locked} onClick={() => take(hero, s.mod)}>
                          {t("squad.album.take")}
                        </button>
                      ) : (
                        <button type="button" className="btn btn-small" disabled={locked || asked.has(s.mod)} onClick={() => install(s)}>
                          {t(asked.has(s.mod) ? "squad.album.coming" : "squad.album.download")}
                        </button>
                      ))}
                  </li>
                );
              })}
            </ul>
            {error && (
              <p className="note pt-warn" role="alert">
                {error}
              </p>
            )}
            <div className="confirm-actions">
              {holder && (own || holder.member.id === squad.me) && (
                <button type="button" className="btn" disabled={busy} onClick={() => take(hero, null)}>
                  {t("squad.album.release")}
                </button>
              )}
              <button type="button" className="btn btn-primary" onClick={() => setHero(null)}>
                {t("album.ok")}
              </button>
            </div>
          </Dialog>
        )}
      </Over>
      {tryView}
    </section>
  );
}
