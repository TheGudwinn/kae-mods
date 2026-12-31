import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type AddonContent, type Finding, type InstalledMod, type UpdateReport } from "../../lib/api";
import Bisect from "./Bisect";
import ErrorFix from "./ErrorFix";
import Tidy from "./Tidy";
import type { BisectApi } from "../../lib/bisect";
import { groupTitle, type ForeignGroup } from "../../lib/foreign";
import type { CachedMod } from "../../lib/modcache";
import { ackPatch, findSuspects, usePatchAcked } from "../../lib/patch";
import { humanizeError } from "../../lib/format";
import { autoFix, isFixable, isModelFault, modRepairs, repairTitle, type Compat, type FixPart } from "../../lib/compat";

type Props = {
  game: unknown;
  compat: Compat;
  mods: InstalledMod[] | null;
  contents: AddonContent[];
  report: UpdateReport | null;
  checking: boolean;
  busy: boolean;
  onCheckUpdates: () => void;
  onUpdate: (id: number) => void;
  onUpdateMany: (ids: number[]) => void;
  /** Switches the mods off in one go (journaled, so the library undo button brings them back). */
  onDisable: (ids: number[]) => void;
  onSwitch: (ids: number[], groups: ForeignGroup[], enabled: boolean) => void;
  onRemove: (ids: number[]) => void;
  gameRunning: boolean;
  onPlay: () => void;
  bisect: BisectApi;
  /** Mods of other managers: the search looks through them too. */
  groups: ForeignGroup[];
  known: Record<string, CachedMod | null>;
  /** Called after a fix changed game files, so the library and counters are read again. */
  onChanged: () => void;
};

const shortName = (n: string) => n.replace(/\.disabled$/i, "");

function CompatPanel({ compat, nameOf, onOff }: { compat: Compat; nameOf: (file: string) => string; onOff?: (file: string) => void }) {
  const { t } = useTranslation();
  const { report: rep, scanning, repairing, error, done } = compat;
  const busy = scanning || repairing;
  const [auto, setAuto] = useState(autoFix.on);

  const fixable = rep?.findings.some(isFixable) ?? false;
  const rows = rep ? modRepairs(rep, nameOf) : [];
  const broken = rows.filter((r) => r.state === "needs").length;
  // what is wrong with our own package or between mods, not with one mod
  const general = rep?.findings.filter((f) => !(isModelFault(f.kind) && f.mods.length > 0) && f.kind !== "text_old" && f.kind !== "events_old" && f.kind !== "hud_old") ?? [];
  const data = rep?.data ?? [];
  const partsOf = (files: string[]) => {
    const names = new Set(files.map(shortName));
    const found = new Map<FixPart, boolean>();
    for (const p of rep?.parts ?? []) if (names.has(shortName(p.file))) found.set(p.part, (found.get(p.part) ?? false) || p.on);
    return [...found];
  };

  return (
    <section className="block">
      <div className="view-title-row">
        <h2 className="block-title">{t("fixes.compat.title")}</h2>
        <button className="btn" disabled={busy} onClick={() => void compat.scan()}>
          {busy ? t("fixes.compat.scanning") : t("fixes.compat.scan")}
        </button>
      </div>
      <p className="note">{t("fixes.compat.text")}</p>
      <label className="check">
        <input type="checkbox" checked={auto} onChange={(e) => (autoFix.set(e.target.checked), setAuto(e.target.checked))} />
        {t("fixes.compat.autoFix")}
      </label>
      {compat.canUndo && (
        <div className="row">
          <button className="btn btn-sm" disabled={busy} onClick={() => void compat.undoRepair().then(() => setAuto(false))}>
            {t("fixes.compat.undo")}
          </button>
          <span className="note">{t("fixes.compat.undoHint")}</span>
        </div>
      )}
      {error && <p className="form-error">{error}</p>}
      {done && (repairTitle(t, done) || done.skipped.length > 0) && (
        <div className="notice ok-notice" role="status">
          {repairTitle(t, done) && <b>{repairTitle(t, done)}</b>}
          {done.skipped.map(([m, why]) => (
            <span key={m}>
              {m}: {why}
            </span>
          ))}
        </div>
      )}
      {rep && fixable && (
        <div className="row">
          <button className="btn" disabled={busy} onClick={() => void compat.repair()}>
            {broken > 0 ? t("fixes.compat.repairMods", { count: broken }) : t("fixes.compat.repair")}
          </button>
          <span className="note">{t("fixes.compat.repairHint")}</span>
        </div>
      )}
      {rep && (
        <>
          {general.length + rows.length + data.length === 0 && (
            <div className="notice ok-notice" role="status">
              <span>{t("fixes.compat.clean")}</span>
            </div>
          )}
          <ul className="finds">
            {general.map((f) => (
              <li key={f.kind + f.model} className={`find find-${f.severity}`}>
                <div className="find-main">
                  <div className="find-title">{t(`fixes.compat.${f.kind}`)}</div>
                  <p className="find-text">{t(`fixes.compat.${f.kind}_text`)}</p>
                  {f.mods.length > 0 && (
                    <ul className="find-items">
                      <li>{f.mods.map(nameOf).join(" · ")}</li>
                    </ul>
                  )}
                </div>
              </li>
            ))}
            {rows.map((r) => (
              <li key={r.state + r.name} className={`find find-${r.state === "needs" || r.state === "stuck" ? "warn" : "info"}`}>
                <div className="find-main">
                  <div className="find-title">{r.name}</div>
                  <p className="find-text">
                    <b>{t(`fixes.compat.state_${r.state}`)}</b>
                    {r.kinds.length > 0 && ` · ${r.kinds.map((k) => t(`fixes.compat.short_${k}`)).join(", ")}`}
                  </p>
                  <details className="compat-details">
                    <summary>{t("fixes.moreInfo")}</summary>
                    {r.state === "stuck" && <p className="note">{t("library.cam_stuck_text")}</p>}
                    {r.kinds.map((k) => (
                      <p key={k} className="note">
                        {t(`fixes.compat.${k}_text`)}
                      </p>
                    ))}
                    <ul className="find-items">
                      {r.models.map((m) => (
                        <li key={m}>{m}</li>
                      ))}
                    </ul>
                  </details>
                  {r.state !== "stuck" && partsOf(r.files).length > 1 && (
                    <div className="row">
                      {partsOf(r.files).map(([part, on]) => (
                        <label key={part} className="check">
                          <input type="checkbox" checked={on} disabled={busy} onChange={(e) => void compat.keep(r.files, !e.target.checked, part)} />
                          {t(`fixes.compat.part_${part}`)}
                        </label>
                      ))}
                    </div>
                  )}
                </div>
                {r.state !== "stuck" && (
                  <button className="btn btn-sm" disabled={busy} title={r.state === "kept" ? undefined : t("library.keepOriginalHint")} onClick={() => void compat.keep(r.files, r.state !== "kept")}>
                    {t(r.state === "kept" ? "library.allowRepair" : "library.keepOriginal")}
                  </button>
                )}
              </li>
            ))}
            {data.map((d) => (
              <li key={d.file + d.path} className={`find find-${d.state === "needs" ? "warn" : "info"}`}>
                <div className="find-main">
                  <div className="find-title">{nameOf(d.file)}</div>
                  <p className="find-text">
                    <b>{t(`fixes.compat.data_${d.kind}`, { count: d.missing })}</b>
                    {d.state === "fixed" && ` · ${t("fixes.compat.state_fixed")}`}
                  </p>
                  <details className="compat-details">
                    <summary>{t("fixes.moreInfo")}</summary>
                    <p className="note">{t(`fixes.compat.data_${d.kind}_text`)}</p>
                    <ul className="find-items">
                      <li>{d.path}</li>
                    </ul>
                  </details>
                </div>
                {d.kind === "events_old" && (
                  <button className="btn btn-sm" disabled={busy} onClick={() => void compat.gameSounds(d.file, d.path, d.state === "offered")}>
                    {t(d.state === "offered" ? "fixes.compat.useGameSounds" : "fixes.compat.useModSounds")}
                  </button>
                )}
                {d.kind === "hud_old" && onOff && (
                  <button className="btn btn-sm" disabled={busy} onClick={() => onOff(d.file)}>
                    {t("fixes.fix_disable")}
                  </button>
                )}
              </li>
            ))}
          </ul>
          <details className="compat-details">
            <summary>{t("fixes.compat.details")}</summary>
            <ul className="find-items">
              <li>{t("fixes.compat.mods", { count: rep.details.mods_scanned })}</li>
              <li>{t("fixes.compat.heroModels", { count: rep.details.hero_models, read: rep.details.models_looked_into })}</li>
              {rep.details.mods_unreadable.length > 0 && <li>{t("fixes.compat.unreadable", { list: rep.details.mods_unreadable.join(", ") })}</li>}
              {rep.details.skipped.length > 0 && <li>{t("fixes.compat.skipped")}</li>}
              {rep.details.skipped.map(([m, p, why]) => (
                <li key={m + p}>
                  {shortName(m)} · {p} · {why}
                </li>
              ))}
            </ul>
          </details>
          <p className="note">{t("fixes.compat.repairNote")}</p>
        </>
      )}
    </section>
  );
}

function PatchPanel({ game, mods, contents, report, checking, busy, onCheckUpdates, onUpdate, onUpdateMany, onDisable }: Omit<Props, "compat" | "onChanged" | "gameRunning" | "onPlay" | "bisect" | "groups" | "known" | "onSwitch" | "onRemove">) {
  const { t } = useTranslation();
  const build = (game as { build_id?: string | null } | null | undefined)?.build_id ?? null;
  const acked = usePatchAcked(build);
  const suspects = findSuspects(mods, contents, build, report);
  if (!build || acked || suspects.length === 0) return null;
  const risky = suspects.filter((s) => s.risk !== "low");
  const withUpdate = suspects.filter((s) => s.update);

  return (
    <section className="block">
      <div className="view-title-row">
        <h2 className="block-title">{t("fixes.patch.title", { build })}</h2>
        <button className="btn" disabled={checking || busy} onClick={onCheckUpdates}>
          {checking ? t("fixes.patch.checking") : t("fixes.patch.check")}
        </button>
      </div>
      <p className="note">{t("fixes.patch.text", { count: suspects.length })}</p>
      <div className="row">
        {risky.length > 0 && (
          <button className="btn" disabled={busy} onClick={() => onDisable(risky.map((s) => s.mod.id))}>
            {t("fixes.patch.disableRisky", { count: risky.length })}
          </button>
        )}
        {withUpdate.length > 0 && (
          <button className="btn" disabled={busy} onClick={() => onUpdateMany(withUpdate.map((s) => s.mod.id))}>
            {t("fixes.patch.updateAll", { count: withUpdate.length })}
          </button>
        )}
        <button className="btn btn-quiet" onClick={() => ackPatch(build)}>
          {t("fixes.patch.dismiss")}
        </button>
      </div>
      <ul className="finds">
        {suspects.map((s) => (
          <li key={s.mod.id} className={`find find-${s.risk === "high" ? "error" : s.risk === "mid" ? "warn" : "info"}`}>
            <div className="find-main">
              <div className="find-title">{s.mod.name}</div>
              <p className="find-text">
                {t(`fixes.patch.risk_${s.risk}`)}
                {s.kinds.length > 0 && ` · ${s.kinds.map((k) => t(`kind.${k}`)).join(", ")}`}
                {` · ${t("fixes.patch.built", { build: s.mod.game_build })}`}
              </p>
            </div>
            {s.update && (
              <button className="btn" disabled={busy} onClick={() => onUpdate(s.mod.id)}>
                {t("fixes.patch.update")}
              </button>
            )}
          </li>
        ))}
      </ul>
      <p className="note">{t("fixes.patch.note")}</p>
    </section>
  );
}

export default function Fixes({ game, compat, onChanged, gameRunning, onPlay, bisect, groups, known, onSwitch, onRemove, ...patch }: Props) {
  const { t } = useTranslation();
  const nameOf = (file: string) => {
    const f = shortName(file);
    const g = groups.find((x) => x.files.some((y) => shortName(y.name) === f));
    return patch.mods?.find((m) => m.files.some((y) => shortName(y.name) === f))?.name ?? (g ? groupTitle(g, known, t) : f);
  };
  const [findings, setFindings] = useState<Finding[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [working, setWorking] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [searching, setSearching] = useState(false);

  const scan = useCallback(async () => {
    setError(null);
    try {
      setFindings(await call<Finding[]>("run_checks"));
    } catch (e) {
      setFindings(null);
      setError(humanizeError(t, e));
    }
  }, [t]);

  useEffect(() => {
    void scan();
  }, [scan, game]);

  const fix = async (f: Finding) => {
    if (!f.fix) return;
    setWorking(f.kind);
    setNote(null);
    try {
      await call("apply_fix", { fix: f.fix, items: f.items });
      setNote(t("fixes.done"));
      onChanged();
      await scan();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setWorking(null);
    }
  };

  const findRow = (f: Finding) => (
          <li key={f.kind} className={`find find-${f.severity}`}>
            <div className="find-main">
              <div className="find-title">{t(`fixes.${f.kind}.title`)}</div>
              <p className="find-text">{t(`fixes.${f.kind}.text`)}</p>
              {t(`fixes.${f.kind}.details`, { defaultValue: "" }) && (
                <details className="compat-details">
                  <summary>{t("fixes.moreInfo")}</summary>
                  <p className="note">{t(`fixes.${f.kind}.details`)}</p>
                </details>
              )}
              {f.items.length > 0 && (
                <ul className="find-items">
                  {f.items.slice(0, 8).map((i) => (
                    <li key={i}>{nameOf(i)}</li>
                  ))}
                  {f.items.length > 8 && <li>{t("fixes.more", { count: f.items.length - 8 })}</li>}
                </ul>
              )}
            </div>
            {f.fix && (
              <button className="btn" disabled={!!working} onClick={() => void fix(f)}>
                {working === f.kind ? "…" : t(`fixes.fix_${f.fix}`)}
              </button>
            )}
          </li>
  );

  const switchOff = (file: string) => void call("apply_fix", { fix: "disable", items: [file] }).then(() => (onChanged(), compat.scan()), (e) => setError(humanizeError(t, e)));
  const compatBroken = compat.report?.findings.some(isFixable) ?? false;
  const problems = (findings?.filter((f) => f.severity !== "info").length ?? 0) + (compatBroken ? 1 : 0);

  return (
    <section className="view">
      <header className="view-head">
        <div className="view-title-row">
          <h1 className="view-title">{t("fixes.title")}</h1>
          <div className="head-actions">
            <button className="btn" disabled={!!working || compat.scanning || compat.repairing} onClick={() => (void scan(), void compat.scan())}>
              {t("fixes.checkAll")}
            </button>
          </div>
        </div>
      </header>

      {/* the answer first: can I play, and what is broken */}
      {findings && (
        <div className={`verdict ${problems ? "verdict-bad" : "verdict-ok"}`} role="status">
          <span aria-hidden="true">{problems || "✓"}</span>
          <div>
            <b>{problems ? t("fixes.verdictBad", { count: problems }) : t("fixes.allGood")}</b>
            <small>{problems ? t("fixes.verdictBadText") : t("fixes.allGoodText")}</small>
          </div>
          {compatBroken && (
            <button className="btn btn-primary verdict-fix" disabled={compat.scanning || compat.repairing} onClick={() => void compat.repair()}>
              {t("fixes.compat.repair")}
            </button>
          )}
        </div>
      )}

      <PatchPanel game={game} {...patch} />

      {error && <p className="form-error">{error}</p>}
      {note && <p className="note">{note}</p>}
      {!findings && !error && <p className="note">{t("fixes.checking")}</p>}

      <ul className="finds">{findings?.filter((f) => f.severity !== "info").map(findRow)}</ul>
      <details className="fold-block block">
        <summary>{t("fixes.allResults")}</summary>
        <ul className="finds">{findings?.filter((f) => f.severity === "info").map(findRow)}</ul>
        <p className="note">{t("fixes.undoNote")}</p>
        <CompatPanel compat={compat} nameOf={nameOf} onOff={switchOff} />
      </details>

      <ErrorFix
        compat={compat}
        nameOf={nameOf}
        onChanged={() => (onChanged(), void scan())}
        onSearch={() => {
          setSearching(true);
          requestAnimationFrame(() => document.getElementById("bisect-block")?.scrollIntoView({ behavior: "smooth" }));
        }}
      />

      <Tidy mods={patch.mods} groups={groups} contents={patch.contents} build={(game as { build_id?: string | null } | null)?.build_id ?? null} busy={patch.busy} onSwitch={onSwitch} onRemove={onRemove} />
      {bisect.search ? (
        <Bisect mods={patch.mods} groups={groups} known={known} busy={patch.busy} gameFound={!!game} gameRunning={gameRunning} bisect={bisect} onPlay={onPlay} />
      ) : (
        <details id="bisect-block" className="fold-block block" open={searching} onToggle={(e) => setSearching(e.currentTarget.open)}>
          <summary>{t("fixes.stillWrong")}</summary>
          <Bisect mods={patch.mods} groups={groups} known={known} busy={patch.busy} gameFound={!!game} gameRunning={gameRunning} bisect={bisect} onPlay={onPlay} />
        </details>
      )}
    </section>
  );
}
