/** Colours of the lane troopers, laid out like the heroes page: the kinds, the trooper in 3D, its parts. */
import { lazy, Suspense, useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import type { ForeignAddon, InstalledMod } from "../../lib/api";
import ColorEditor from "./ColorEditor";
import HatPanel, { type HatInfo } from "./HatPanel";
import type { Hat } from "./hat";
import "./creeps.css";

const CreepViewer = lazy(() => import("./CreepViewer"));

const KINDS = ["ranged", "melee", "medic"] as const;
const SIDES = ["amber", "sapphire"] as const;
type Kind = (typeof KINDS)[number];
type Part = "friend" | "enemy" | "body" | "extra";
type Choice = Partial<Record<Part, string>> & { hat?: Hat; model?: string };
type Choices = Partial<Record<Kind, Choice>>;

interface State {
  addon: string | null;
  /** The file of the mod when it is installed but switched off. */
  off: string | null;
  original: { friend: string; enemy: string } | null;
  mine: Choices;
}

/** The dark grey the mod paints bodies with: what a picker shows while a part is left as it is. */
const AS_IS = "#3c3d41";
/** Ready head colours, your team and the enemy; all of them stay apart for colour-blind eyes. */
const PAIRS: [string, string][] = [
  ["#1f8fff", "#ff8a00"],
  ["#ffe000", "#8a2be2"],
  ["#00d9c0", "#ff2d8a"],
  ["#ffffff", "#ff2020"],
];
const same = (a: Choices, b: Choices) => KINDS.every((k) => (["friend", "enemy", "body", "extra"] as const).every((p) => a[k]?.[p] === b[k]?.[p]) && JSON.stringify(a[k]?.hat) === JSON.stringify(b[k]?.hat));

interface Props {
  /** A change in either means the mod may have come or gone. */
  mods: InstalledMod[] | null;
  foreign: ForeignAddon[];
  onBack: () => void;
  onInstallFile: () => void;
  onChanged: () => void;
}

export default function Creeps({ mods, foreign, onBack, onInstallFile, onChanged }: Props) {
  const { t } = useTranslation();
  const [state, setState] = useState<State | null>(null);
  const [draft, setDraft] = useState<Choices>({});
  const [kind, setKind] = useState<Kind>("ranged");
  const [side, setSide] = useState<(typeof SIDES)[number]>("amber");
  const [team, setTeam] = useState<"friend" | "enemy">("friend");
  const [busy, setBusy] = useState(false);
  /** The part whose editor is open. */
  const [open, setOpen] = useState<Part | null>(null);
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const [hats, setHats] = useState<HatInfo[]>([]);
  useEffect(() => void call<HatInfo[]>("creeps_hats").then(setHats, (e) => console.error("creep hats", e)), []);

  const fail = useCallback((e: unknown) => setError(t(`creeps.err.${String(e).split(":")[0]}`, { defaultValue: humanizeError(t, e) })), [t]);
  const load = useCallback(
    () =>
      call<State>("creeps_state").then((s) => {
        setState(s);
        setDraft(s.mine);
      }, fail),
    [fail],
  );
  useEffect(() => void load(), [load, mods, foreign]);

  const switchOn = async (file: string) => {
    setBusy(true);
    setError("");
    try {
      const own = mods?.find((m) => m.files.some((f) => f.name === file));
      if (own) await call("set_mod_enabled", { id: own.id, enabled: true });
      else await call("set_foreign_enabled", { files: [file], id: null, enabled: true });
      onChanged();
      await load();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const save = async (choices: Choices) => {
    setBusy(true);
    setError("");
    setNote("");
    try {
      const r = await call<{ skipped: [string, string][] }>("creeps_save", { choices });
      if (r.skipped.length) console.error("creeps", r.skipped);
      setNote(t(r.skipped.length ? "creeps.partly" : Object.keys(choices).length ? "creeps.saved" : "creeps.restored"));
      await load();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const put = (part: Part, color: string | undefined) => {
    setNote("");
    setDraft((d) => {
      const own = { ...d[kind], [part]: color };
      if (color === undefined) delete own[part];
      const next = { ...d, [kind]: own };
      if (!Object.keys(own).length) delete next[kind];
      return next;
    });
  };

  /** Sets the parts given on every kind named; no colour = back to the mod's. */
  const spread = (kinds: readonly Kind[], parts: Partial<Record<Part, string | undefined>>) => {
    setNote("");
    setDraft((d) => {
      const next = { ...d };
      for (const k of kinds) {
        const own = { ...next[k] };
        for (const [p, color] of Object.entries(parts) as [Part, string | undefined][]) {
          if (color === undefined) delete own[p];
          else own[p] = color;
        }
        if (Object.keys(own).length) next[k] = own;
        else delete next[k];
      }
      return next;
    });
  };
  const dressUp = (hat: Hat | undefined) => {
    setNote("");
    setDraft((d) => {
      const own = { ...d[kind], hat };
      if (!hat) delete own.hat;
      const next = { ...d, [kind]: own };
      if (!Object.keys(own).length) delete next[kind];
      return next;
    });
  };
  const worn = draft[kind]?.hat;
  const place = hats.find((h) => h.id === worn?.id)?.place;
  const original = state?.original;
  const head = draft[kind]?.[team] ?? original?.[team] ?? "#ffffff";
  const body = draft[kind]?.body ?? null;
  const extra = draft[kind]?.extra ?? null;
  const look = useMemo(() => ({ head, body, extra }), [head, body, extra]);
  const used = [...new Set(Object.values(draft).flatMap((c) => Object.values(c ?? {}).filter((v): v is string => typeof v === "string")))].slice(0, 12);
  const parts: Part[] = kind === "ranged" ? ["friend", "enemy", "body"] : ["friend", "enemy", "body", "extra"];
  const changed = !!state && !same(draft, state.mine);
  // the last "apply" or "as in the mod" went through and nothing was touched since
  const ready = !busy && !changed && !!note;

  const seg = <T extends string>(label: string, value: T, all: readonly T[], pick: (v: T) => void) => (
    <div className="seg" role="radiogroup" aria-label={label}>
      {all.map((v) => (
        <button key={v} type="button" role="radio" aria-checked={value === v} className="seg-btn" onClick={() => pick(v)}>
          {t(`creeps.${v as string}`)}
        </button>
      ))}
    </div>
  );

  return (
    <div className="view skins creeps">
      <div className="view-head view-title-row creeps-head">
        <div>
          <h1 className="view-title">{t("creeps.title")}</h1>
          <p className="view-sub">{t("creeps.subtitle")}</p>
        </div>
        <div className="head-actions">
          <button type="button" className="btn" onClick={onBack}>
            {t("creeps.back")}
          </button>
          {state && Object.keys(state.mine).length > 0 && (
            <button type="button" className="btn" disabled={busy} onClick={() => void save({})}>
              {t("creeps.reset")}
            </button>
          )}
          <button type="button" className="btn btn-primary" disabled={busy || !changed || !state?.addon} data-ready={ready || undefined} onClick={() => void save(draft)}>
            {busy ? t("creeps.saving") : ready ? t("creeps.ready") : t("creeps.save")}
          </button>
        </div>
      </div>
      <p className={ready ? "note creeps-ready" : "note"} role="status">
        {state && !state.addon ? "" : note || t("creeps.hint")}
      </p>
      {state && !state.addon && (
        <section className="block creeps-need">
          <h2 className="block-title">{t(state.off ? "creeps.offTitle" : "creeps.needTitle")}</h2>
          <p className="note">{t(state.off ? "creeps.offText" : "creeps.needText")}</p>
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => (state.off ? void switchOn(state.off) : onInstallFile())}>
            {t(state.off ? "creeps.switchOn" : "creeps.install")}
          </button>
        </section>
      )}
      {error && (
        <p className="note creeps-error" role="alert">
          {error}
        </p>
      )}
      {state?.addon && original && (
        <div className="skins-grid">
          <aside className="block cat-side hero-side">
            <nav aria-label={t("creeps.title")}>
              {KINDS.map((k) => (
                <button key={k} type="button" className="cat-row" aria-pressed={kind === k} onClick={() => setKind(k)}>
                  <i aria-hidden="true" style={{ background: draft[k]?.[team] ?? original[team] }} />
                  <span>{t(`creeps.${k}`)}</span>
                </button>
              ))}
            </nav>
          </aside>
          <div className="skins-stage">
            <aside className="skins-preview block">
              <div className="creeps-tools">
                {seg(t("creeps.sideLabel"), side, SIDES, setSide)}
                {seg(t("creeps.teamLabel"), team, ["friend", "enemy"] as const, setTeam)}
              </div>
              <Suspense fallback={<div className="skin-viewer" />}>
                <CreepViewer kind={kind} side={side} look={look} hat={worn} place={place} />
              </Suspense>
            </aside>
            <section className="block">
              <h2 className="block-title">{t(`creeps.${kind}`)}</h2>
              <ul className="creeps-parts">
                {parts.map((p) => {
                  const own = draft[kind]?.[p];
                  const usual = p === "friend" || p === "enemy" ? original[p] : AS_IS;
                  const name = t(p === "extra" ? `creeps.extra_${kind}` : `creeps.part_${p}`);
                  return (
                    <li key={p} onKeyDown={(e) => e.key === "Escape" && setOpen(null)}>
                      <button
                        type="button"
                        className="creeps-open"
                        aria-expanded={open === p}
                        disabled={busy}
                        onClick={() => {
                          if (p === "friend" || p === "enemy") setTeam(p);
                          setOpen(open === p ? null : p);
                        }}
                      >
                        <i style={{ background: own ?? usual }} />
                        <span className="creeps-text">
                          <span className="creeps-name">{name}</span>
                          <span className="creeps-code">{own ?? t("creeps.asMod")}</span>
                        </span>
                      </button>
                      {p !== "extra" && (
                        <button type="button" className="btn btn-sm" disabled={busy} title={t("creeps.toAllText")} onClick={() => spread(KINDS, { [p]: own })}>
                          {t("creeps.toAll")}
                        </button>
                      )}
                      {own && (
                        <button type="button" className="btn-icon creeps-off" disabled={busy} aria-label={`${name}: ${t("creeps.asModButton")}`} title={t("creeps.asModButton")} onClick={() => put(p, undefined)}>
                          <Icon name="close" size={14} />
                        </button>
                      )}
                      {open === p && !busy && <ColorEditor key={`${kind}-${p}`} value={own ?? usual} used={used} onChange={(c) => put(p, c)} />}
                    </li>
                  );
                })}
              </ul>
              <div className="creeps-quick">
                <button type="button" className="btn btn-sm" disabled={busy} onClick={() => spread(KINDS, { friend: draft[kind]?.friend, enemy: draft[kind]?.enemy, body: draft[kind]?.body })}>
                  {t("creeps.copyKind")}
                </button>
                <button type="button" className="btn btn-sm" disabled={busy} onClick={() => put("body", head)}>
                  {t("creeps.bodyLikeHead")}
                </button>
                <button type="button" className="btn btn-sm" disabled={busy || !draft[kind]} onClick={() => spread([kind], { friend: undefined, enemy: undefined, body: undefined, extra: undefined })}>
                  {t("creeps.resetKind")}
                </button>
              </div>
              <HatPanel list={hats} value={worn} disabled={busy} onChange={dressUp} />
              <h3 className="creeps-sub">{t("creeps.pairs")}</h3>
              <div className="creeps-pairs">
                {PAIRS.map(([friend, enemy]) => (
                  <button key={friend + enemy} type="button" className="creeps-pair" disabled={busy} aria-label={`${t("creeps.part_friend")} ${friend}, ${t("creeps.part_enemy")} ${enemy}`} onClick={() => spread(KINDS, { friend, enemy })}>
                    <i style={{ background: friend }} />
                    <i style={{ background: enemy }} />
                  </button>
                ))}
              </div>
            </section>
          </div>
        </div>
      )}
    </div>
  );
}
