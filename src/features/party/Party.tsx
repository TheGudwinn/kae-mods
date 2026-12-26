/** A team dressed together: up to six looks on one scene, one code for all of them and one button to put them on. */
import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Icon from "../../components/Icons";
import Leave from "../../components/Leave";
import Select from "../../components/Select";
import { call, type InstalledMod } from "../../lib/api";
import type { ForeignGroup } from "../../lib/foreign";
import { formatBytes } from "../../lib/format";
import { HEROES } from "../../lib/heroes";
import type { Skin } from "../../lib/heroSkins";
import { lookError, looksApi, tintsOf, type Inspect, type Look, type Mate, type ModState } from "../../lib/looks";
import { mainHeroes } from "../../lib/mains";
import { still } from "../../lib/motion";
import { useHeroPortraits } from "../../lib/portraits";
import { stored } from "../../lib/stored";
import { saveCapture } from "../skins/viewerConfig";
import { STAGINGS, type StagingId } from "../skins/scene/stagings";
import TeamScene, { type SceneHero, type TeamSceneHandle } from "../wardrobe/TeamScene";
import { isStyle, STYLES, type StyleId } from "./style";
import "../wardrobe/wardrobe.css";
import "./party.css";

const SIX = 6;
/** A code made elsewhere may name the hero by another of its names. */
const heroByCode = (code: string) => HEROES.find((h) => h.codes.includes(code));
const heroOf = (look: Look) => heroByCode(look.hero);
const isMate = (v: unknown): v is Mate => {
  const look = (v as Mate | null)?.look;
  return !!look && typeof (v as Mate).player === "string" && look.format === "kae-look" && Array.isArray(look.mods) && Array.isArray(look.colors) && Array.isArray(look.hidden) && Array.isArray(look.abilities) && !!heroOf(look);
};

const team = stored<Mate[]>("kae.party", [], (v): v is Mate[] => Array.isArray(v) && v.length <= SIX && v.every(isMate));
const teamStyle = stored<StyleId | null>("kae.partyStyle", null, (v): v is StyleId | null => v === null || isStyle(v));
const me = stored<string>("kae.partyName", "", (v): v is string => typeof v === "string");
/** Heroes the team was put on, to take it off them again. */
const wornBy = stored<string[]>("kae.partyWorn", [], (v): v is string[] => Array.isArray(v) && v.every((x) => typeof x === "string"));

const bare = (file: string) => file.replace(/\.disabled$/, "");

type Props = {
  byHero: Map<string, Skin[]>;
  mods: InstalledMod[] | null;
  groups: ForeignGroup[];
  onChanged: () => void;
};

export default function Party({ byHero, mods, groups, onChanged }: Props) {
  const { t } = useTranslation();
  const portrait = useHeroPortraits();
  const mates = team.use();
  const style = teamStyle.use();
  const worn = wornBy.use();
  const scene = useRef<TeamSceneHandle>(null);
  const [staging, setStaging] = useState<StagingId>("photo");
  const [selected, setSelected] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState("");
  const [ask, setAsk] = useState<"add" | "paste" | "code" | null>(null);
  const [code, setCode] = useState("");
  const [note, setNote] = useState("");
  const [errors, setErrors] = useState<string[]>([]);
  const [found, setFound] = useState<Record<string, { of: Look; result: Inspect }>>({});

  // what of each look is here; asked one after another, the catalog is a public site
  useEffect(() => {
    let stale = false;
    (async () => {
      for (const { look } of mates) {
        const result = await looksApi.inspect(look, heroOf(look)!.codes).catch((e) => (console.error("party look", e), null));
        if (stale) return;
        if (result) setFound((f) => ({ ...f, [look.hero]: { of: look, result } }));
      }
    })();
    return () => {
      stale = true;
    };
  }, [mates, mods, groups]);

  const stateOf = (look: Look) => (found[look.hero]?.of === look ? found[look.hero].result : null);
  const skinOf = (look: Look) => stateOf(look)?.mods.find((m) => m.role === "skin") ?? null;
  /** The skin of the look is here, or it needs none. */
  const ready = (look: Look) => {
    const s = skinOf(look);
    return !!stateOf(look) && (look.skin === undefined || s?.status === "here" || s?.status === "other");
  };

  // heroes are drawn once it is known what of them is here
  const members: SceneHero[] = mates
    .filter((m) => stateOf(m.look))
    .map(({ player, look }) => {
      const hero = heroOf(look)!;
      const here = ready(look);
      const file = here ? stateOf(look)!.skin_file : null;
      const skinCode = file && (byHero.get(hero.name) ?? []).find((s) => s.file === bare(file))?.code;
      return {
        id: look.hero,
        hero: hero.name,
        skin: file ? { file: bare(file), code: skinCode || hero.codes[0] } : null,
        title: player || hero.name,
        note: here ? look.name : t("party.noSkin"),
        // the colours of a skin that is not here have nothing to lie on
        look: { tints: here ? tintsOf(look) : {}, hidden: here ? look.hidden : [], style },
      };
    });

  /** The look as the scene draws it, with the style of the team in it. */
  const styled = (look: Look): Look => {
    const colors = style && ready(look) ? scene.current?.colors(look.hero) : null;
    return colors ? { ...look, colors: Object.entries(colors).map(([texture, { only, ...tint }]) => ({ texture, ...tint, ...(only != null && { only }) })) } : look;
  };

  const run = async (what: string, work: () => Promise<void>) => {
    setBusy(what);
    setErrors([]);
    setNote("");
    try {
      await work();
    } catch (e) {
      setErrors([lookError(t, e)]);
    } finally {
      setBusy("");
    }
  };

  /** New ones take the place of the same heroes. */
  const seat = (list: Mate[]) => {
    // one name of a hero everywhere, so that the page of the hero finds what is worn
    const known = list.filter((m) => heroOf(m.look)).map((m) => ({ ...m, look: { ...m.look, hero: heroOf(m.look)!.codes[0] } }));
    if (known.length < list.length) throw new Error("look_bad:hero");
    const names = known.map((m) => heroOf(m.look)!.name);
    if (new Set(names).size < names.length) throw new Error("look_same_hero");
    const next = [...team.get().filter((m) => !names.includes(heroOf(m.look)!.name)), ...known];
    if (next.length > SIX) throw new Error("look_party_full");
    team.set(next);
  };

  const addMine = (heroCode: string, name: string) =>
    run(t("party.adding"), async () => {
      const hero = HEROES.find((h) => h.codes[0] === heroCode)!;
      me.set(name);
      const now = await looksApi.now(heroCode, hero.codes);
      seat([{ player: name, look: { ...now, name: t("party.lookName", { name: hero.name }), author: name } }]);
      setAsk(null);
    });
  const paste = (text: string) =>
    run(t("party.adding"), async () => {
      seat(await looksApi.partyRead(text));
      setAsk(null);
    });
  const share = () =>
    run(t("party.packing"), async () => {
      setCode(await looksApi.partyCode(mates.map((m) => ({ ...m, look: styled(m.look) }))));
      setAsk("code");
    });

  const missing = mates.flatMap(({ look }) => stateOf(look)?.mods.filter((m) => m.status === "missing" && m.id) ?? []);
  const toGet = [...new Map(missing.map((m) => [`${m.id}|${m.file_id}`, m])).values()];
  const install = () =>
    run(t("party.queueing"), async () => {
      const failed: string[] = [];
      const get = (m: ModState, fileId: string | null) => call("enqueue_install", { modId: m.id, fileId });
      for (const m of toGet) {
        await get(m, m.file_id)
          // the author has removed that file since: the current one is taken
          .catch((e) => (String(e).includes("no_files") ? get(m, null) : Promise.reject(e)))
          .catch((e) => /already_(installed|queued)/.test(String(e)) || failed.push(`${m.name}: ${lookError(t, e)}`));
      }
      setErrors(failed);
      if (failed.length < toGet.length) setNote(t("party.queued"));
      onChanged();
    });

  const fits = mates.filter((m) => ready(m.look));
  const wearAll = () =>
    run(t("party.wearing"), async () => {
      const failed: string[] = [];
      const plain: string[] = [];
      let [done, repair] = [0, false];
      // the scene reads the files again while mods are switched, so its colours are taken first
      const list = fits.map(({ look }) => ({ look, dressed: styled(look), hero: heroOf(look)! }));
      for (const { look, dressed, hero } of list) {
        setBusy(`${t("party.wearing")} ${hero.name}`);
        try {
          const r = await looksApi.wear(dressed, hero.codes, false).catch((e) => {
            if (dressed === look || !String(e).includes("author_forbids")) throw e;
            // the style is ours, not a part of the look: without it the look may be allowed
            plain.push(hero.name);
            return looksApi.wear(look, hero.codes, false);
          });
          repair ||= r.repair;
          done++;
          wornBy.set((w) => [...new Set([...w, look.hero])]);
        } catch (e) {
          failed.push(`${hero.name}: ${lookError(t, e)}`);
          // these stop all the others as well
          if (/game_running|look_vanilla/.test(String(e))) break;
        }
      }
      if (repair) await call("repair_models", { auto: true }).catch((e) => failed.push(lookError(t, e)));
      if (plain.length) failed.push(t("party.noStyle", { list: plain.join(", ") }));
      setErrors(failed);
      if (done) setNote(t("party.worn", { done, total: list.length }));
      onChanged();
    });
  const takeOff = () =>
    run(t("party.returning"), async () => {
      const failed: string[] = [];
      let repair = false;
      for (const hero of [...worn].reverse()) {
        try {
          repair = (await looksApi.back(hero)).repair || repair;
        } catch (e) {
          // already taken off or kept on the page of the hero
          if (!String(e).includes("look_gone")) {
            failed.push(`${heroByCode(hero)?.name ?? hero}: ${lookError(t, e)}`);
            continue;
          }
        }
        wornBy.set((w) => w.filter((x) => x !== hero));
      }
      if (repair) await call("repair_models", { auto: true }).catch((e) => failed.push(lookError(t, e)));
      setErrors(failed);
      if (!failed.length) setNote(t("party.returned"));
      onChanged();
    });

  const shot = () =>
    run(t("party.packing"), async () => {
      const blob = await scene.current?.shot();
      if (blob && (await saveCapture(blob, "team", "png", t("skins.vw.saveShot")))) setNote(t("skins.vw.saved"));
    });

  const size = toGet.reduce((n, m) => n + (m.size ?? 0), 0);
  const working = busy !== "";

  return (
    <div className="wd">
      <section className="block wd-stage">
        <div className="wd-bar">
          <div className="seg" role="radiogroup" aria-label={t("wardrobe.staging")}>
            {STAGINGS.map((s) => (
              <button key={s.id} type="button" className="seg-btn" role="radio" aria-checked={staging === s.id} onClick={() => setStaging(s.id)}>
                {t(`wardrobe.stagings.${s.id}`)}
              </button>
            ))}
          </div>
          <div className="wd-tools">
            <button type="button" className="btn-icon" aria-label={t("wardrobe.resetCamera")} title={t("wardrobe.resetCamera")} onClick={() => scene.current?.reset()}>
              <Icon name="refresh" size={16} />
            </button>
            <button type="button" className="btn btn-sm" disabled={working || loading || !members.length} onClick={() => void shot()}>
              <Icon name="camera" size={16} /> {t("skins.vw.saveShot")}
            </button>
          </div>
        </div>
        <div className="wd-view">
          <TeamScene ref={scene} members={members} staging={staging} playing={!still()} labels selected={selected} onSelect={setSelected} onOpen={setSelected} onBusy={setLoading} />
          {!mates.length && (
            <div className="pt-start">
              <b>{t("party.emptyTitle")}</b>
              <p>{t("party.emptyText")}</p>
            </div>
          )}
        </div>
        <div className="pt-styles" role="radiogroup" aria-label={t("party.style")}>
          <span className="note">{t("party.style")}</span>
          {[null, ...STYLES].map((s) => (
            <button key={s?.id ?? "none"} type="button" className="wd-chip" role="radio" aria-checked={style === (s?.id ?? null)} aria-pressed={style === (s?.id ?? null)} disabled={working} onClick={() => teamStyle.set(s?.id ?? null)}>
              {s && <i style={{ background: s.swatch }} aria-hidden="true" />}
              <span>{t(`party.styles.${s?.id ?? "none"}`)}</span>
            </button>
          ))}
        </div>
      </section>

      <div className="pt-actions">
        <button type="button" className="btn" disabled={working} onClick={() => setAsk("add")}>
          {t("party.add")}
        </button>
        <button type="button" className="btn" disabled={working} onClick={() => setAsk("paste")}>
          {t("party.paste")}
        </button>
        <button type="button" className="btn" disabled={working || loading || !mates.length} onClick={() => void share()}>
          {t("party.share")}
        </button>
        <span className="pt-gap" />
        {worn.length > 0 && (
          <button type="button" className="btn" disabled={working} onClick={() => void takeOff()}>
            {t("party.back")}
          </button>
        )}
        {toGet.length > 0 && (
          <button type="button" className="btn" disabled={working} onClick={() => void install()}>
            {t("party.install", { count: toGet.length, size: formatBytes(size) })}
          </button>
        )}
        <button type="button" className="btn btn-primary" disabled={working || loading || !fits.length} title={t("party.wearHint")} onClick={() => void wearAll()}>
          {t("party.wear")}
        </button>
      </div>
      {(busy || note) && (
        <p className="note" role="status">
          {busy || note}
        </p>
      )}
      {errors.length > 0 && !ask && (
        <ul className="pt-errors" role="alert">
          {errors.map((e) => (
            <li key={e}>{e}</li>
          ))}
        </ul>
      )}

      <ul className="pt-list">
        {mates.map(({ player, look }) => {
          const hero = heroOf(look)!;
          const pic = portrait(hero.name);
          const skin = skinOf(look);
          const lacks = stateOf(look)?.mods.filter((m) => m.status === "missing").length ?? 0;
          return (
            <li key={look.hero} className={`block pt-mate ${selected === look.hero ? "is-on" : ""}`}>
              {pic ? <img src={pic} alt="" /> : <span className="wd-card-ph" aria-hidden="true">{hero.name.slice(0, 1)}</span>}
              <div>
                <b>{player || t("party.nobody")}</b>
                <span>
                  {hero.name} · {look.name}
                </span>
                <span className="note">
                  {!stateOf(look) ? t("looks.checking") : lacks ? t("party.lacks", { count: lacks }) : skin?.status === "other" ? t("looks.status.other") : t("party.allHere")}
                  {stateOf(look)?.mods.some((m) => m.nsfw) && " · 18+"}
                </span>
              </div>
              <button type="button" className="btn-icon" disabled={working} aria-label={`${t("party.remove")}: ${hero.name}`} title={t("party.remove")} onClick={() => team.set((l) => l.filter((m) => m.look.hero !== look.hero))}>
                <Icon name="close" size={16} />
              </button>
            </li>
          );
        })}
      </ul>

      <Leave top>
        {ask && (
          <>
            <div className="scrim" />
            <div className="modal-wrap" onClick={() => setAsk(null)}>
              <Window
                ask={ask}
                code={code}
                busy={working}
                error={errors[0] ?? ""}
                onClose={() => {
                  setAsk(null);
                  setErrors([]);
                }}
                onAdd={(h, n) => void addMine(h, n)}
                onPaste={(c) => void paste(c)}
              />
            </div>
          </>
        )}
      </Leave>
    </div>
  );
}

type WindowProps = { ask: "add" | "paste" | "code"; code: string; busy: boolean; error: string; onClose: () => void; onAdd: (hero: string, name: string) => void; onPaste: (code: string) => void };

function Window({ ask, code, busy, error, onClose, onAdd, onPaste }: WindowProps) {
  const { t } = useTranslation();
  const heroes = useMemo(() => HEROES.map((h) => ({ value: h.codes[0], label: h.name })), []);
  const [hero, setHero] = useState(() => (HEROES.find((h) => h.name === mainHeroes.get()[0]) ?? HEROES[0]).codes[0]);
  const [name, setName] = useState(me.get);
  const [text, setText] = useState("");
  const [copied, setCopied] = useState<boolean | null>(null);
  const title = t(`party.ask.${ask}`);
  const cancel = (
    <button type="button" className="btn" onClick={onClose}>
      {t(ask === "code" ? "looks.close" : "looks.cancel")}
    </button>
  );
  return (
    <Dialog label={title} className="confirm pt-window" onClose={onClose}>
      <h2>{title}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          if (ask === "add") onAdd(hero, name.trim());
          else if (ask === "paste" && text.trim()) onPaste(text);
        }}
      >
        <p className="note">{t(`party.askText.${ask}`)}</p>
        {ask === "add" && (
          <>
            <input className="field" aria-label={t("party.yourName")} placeholder={t("party.yourName")} value={name} maxLength={40} onChange={(e) => setName(e.target.value)} autoFocus />
            <Select value={hero} label={t("party.hero")} options={heroes} onChange={setHero} />
          </>
        )}
        {ask === "paste" && <textarea className="field pt-code" rows={5} aria-label={t("party.codeLabel")} placeholder="kaep1:… / kael1:…" value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} autoFocus />}
        {ask === "code" && <textarea className="field pt-code" rows={5} aria-label={t("party.codeLabel")} readOnly value={code} onFocus={(e) => e.target.select()} />}
        {(error || copied === false) && (
          <p className="note pt-warn" role="alert">
            {error || t("looks.err.clipboard")}
          </p>
        )}
        <div className="confirm-actions">
          {cancel}
          {ask === "code" ? (
            <button type="button" className="btn btn-primary" onClick={() => void navigator.clipboard.writeText(code).then(() => setCopied(true), () => setCopied(false))}>
              {t(copied ? "looks.copied" : "looks.copy")}
            </button>
          ) : (
            <button type="submit" className="btn btn-primary" disabled={busy || (ask === "paste" && !text.trim())}>
              {t("party.addOk")}
            </button>
          )}
        </div>
      </form>
    </Dialog>
  );
}
