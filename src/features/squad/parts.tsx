/** What parcels, the theme of the week and the shared album have in common. */
import { lazy, Suspense, useMemo, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Leave from "../../components/Leave";
import Select from "../../components/Select";
import { call, type ModDetails, type ModFile } from "../../lib/api";
import { isInstallable } from "../../lib/format";
import { HEROES } from "../../lib/heroes";
import type { Skin } from "../../lib/heroSkins";
import type { Look } from "../../lib/looks";
import type { CachedMod } from "../../lib/modcache";
import { cover } from "../../lib/nsfw";
import { useHeroPortraits } from "../../lib/portraits";
import { heroByCode } from "../party/apply";
import { plainLook, skinId, skinLook, type Squad } from "./model";
import { mine } from "./squad";

const TryOn = lazy(() => import("../store/TryOn")); // brings the 3D engine

export type PartProps = {
  squad: Squad;
  onSquad: (s: Squad) => void;
  byHero: Map<string, Skin[]>;
  locked: boolean;
  busy: boolean;
  error: string;
  /** Does the work with the page's own waiting state and errors; false: it did not work out. */
  run: (work: () => Promise<void>) => Promise<boolean>;
  onNote: (text: string) => void;
  onChanged: () => void;
};

/** The 3D window of a mod that need not be installed. */
export function useTry(run: PartProps["run"]) {
  const { t } = useTranslation();
  const [shown, setShown] = useState<{ id: string; name: string; file: ModFile } | null>(null);
  const open = (id: string) =>
    void run(async () => {
      const d = await call<ModDetails>("mod_details", { id });
      const files = d.files.filter((f) => isInstallable(f.name) && f.av_clean);
      if (!files.length) throw new Error("no_view");
      setShown({ id, name: d.summary.name, file: files.reduce((a, b) => (b.size > a.size ? b : a)) });
    });
  const view = (
    <Leave top>
      {shown && (
        <Suspense fallback={<p className="note">{t("looks.checking")}</p>}>
          <TryOn modId={shown.id} name={shown.name} file={shown.file} onClose={() => setShown(null)} />
        </Suspense>
      )}
    </Leave>
  );
  return [open, view] as const;
}

/** A look as a picture of its skin, with the hero's portrait when the skin has none. */
export function LookCard({ look, info, title, sub, className = "", children }: { look: Look; info: Record<string, CachedMod>; title?: string; sub?: string; className?: string; children?: ReactNode }) {
  const { t } = useTranslation();
  const portrait = useHeroPortraits();
  const hero = heroByCode(look.hero)!;
  const id = skinId(look);
  const m = id ? info[id] : undefined;
  const face = portrait(hero.name);
  return (
    <article className={`block sq-card ${className}`}>
      <div className="sq-pic">{m?.thumbnail ? <img className={cover(m)} src={m.thumbnail} alt="" loading="lazy" decoding="async" /> : face && <img className="sq-face" src={face} alt="" />}</div>
      <b>{title ?? (look.skin === undefined ? t("looks.gameSkin") : look.mods[look.skin].name)}</b>
      <span className="note">{[hero.name, sub, look.abilities.some((a) => a.sound !== undefined) && t("looks.sounds")].filter(Boolean).join(" · ")}</span>
      {children && <div className="sq-card-actions">{children}</div>}
    </article>
  );
}

const inCatalog = (s: Skin) => /^\d{1,12}$/.test(s.rid);

/** Chooses a hero and one of the player's skins for it. */
export function PickLook({ title, text, ok, byHero, busy, error, withText, withSecret, onClose, onDone }: { title: string; text: string; ok: string; byHero: PartProps["byHero"]; busy: boolean; error: string; withText?: string; withSecret?: string; onClose: () => void; onDone: (make: () => Promise<Look>, words: string, secret: boolean) => void }) {
  const { t } = useTranslation();
  const portrait = useHeroPortraits();
  const heroes = useMemo(() => HEROES.filter((h) => (byHero.get(h.name) ?? []).some(inCatalog)), [byHero]);
  const [hero, setHero] = useState(heroes[0]?.name ?? "");
  const skins = [...new Map((byHero.get(hero) ?? []).filter(inCatalog).map((s) => [s.rid, s])).values()];
  const [rid, setRid] = useState("");
  const [words, setWords] = useState("");
  const [secret, setSecret] = useState(false);
  const chosen = rid === "now" ? null : (skins.find((s) => s.rid === rid) ?? skins[0] ?? null);
  const make = async () => {
    const code = heroByCode(HEROES.find((h) => h.name === hero)!.codes[0])!.codes[0];
    if (chosen) return skinLook(code, chosen.rid, chosen.title);
    const now = plainLook(await mine(code, t("party.lookName", { name: hero })));
    if (now.mods.some((m) => !m.id)) throw new Error("local_mod");
    if (now.skin === undefined && !now.abilities.length) throw new Error("bare_hero");
    return now;
  };
  return (
    <Dialog label={title} className="confirm pt-window" onClose={onClose}>
      <h2>{title}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          onDone(make, words.trim(), secret);
        }}
      >
        <p className="note">{heroes.length ? text : t("squad.pick.none")}</p>
        {heroes.length > 0 && (
          <>
            <Select value={hero} label={t("party.hero")} options={heroes.map((h) => ({ value: h.name, label: h.name, icon: portrait(h.name) ?? undefined }))} onChange={(v) => (setHero(v), setRid(""))} />
            <Select value={chosen?.rid ?? "now"} label={t("squad.pick.skin")} options={[...skins.map((s) => ({ value: s.rid, label: s.title })), { value: "now", label: t("squad.pick.now") }]} onChange={setRid} />
            {withText && <input className="field" aria-label={withText} placeholder={withText} value={words} maxLength={140} onChange={(e) => setWords(e.target.value)} />}
            {withSecret && (
              <label className="check">
                <input type="checkbox" checked={secret} onChange={(e) => setSecret(e.target.checked)} />
                {withSecret}
              </label>
            )}
          </>
        )}
        {error && (
          <p className="note pt-warn" role="alert">
            {error}
          </p>
        )}
        <div className="confirm-actions">
          <button type="button" className="btn" onClick={onClose}>
            {t("looks.cancel")}
          </button>
          <button type="submit" className="btn btn-primary" disabled={busy || !heroes.length}>
            {ok}
          </button>
        </div>
      </form>
    </Dialog>
  );
}

export function Over({ children, onClose }: { children: ReactNode; onClose: () => void }) {
  return (
    <Leave top>
      {children && (
        <>
          <div className="scrim" />
          <div className="modal-wrap" onClick={onClose}>
            {children}
          </div>
        </>
      )}
    </Leave>
  );
}
