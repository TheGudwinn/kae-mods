import { useTranslation } from "react-i18next";
import type { InstalledMod } from "../../lib/api";
import { groupState, groupTitle, type ForeignGroup } from "../../lib/foreign";
import type { CachedMod } from "../../lib/modcache";
import { over, testsLeft, type BisectApi } from "../../lib/bisect";

type Props = {
  mods: InstalledMod[] | null;
  groups: ForeignGroup[];
  known: Record<string, CachedMod | null>;
  busy: boolean;
  gameFound: boolean;
  gameRunning: boolean;
  bisect: BisectApi;
  onPlay: () => void;
};

/**
 * Finds the mod that breaks the game. First everything is off, so that a fault of the game itself is not blamed on
 * a mod; then the suspects are halved, and a mod is named only after the game was fine with that one mod off.
 */
export default function Bisect({ mods, groups, known, busy, gameFound, gameRunning, bisect, onPlay }: Props) {
  const { t } = useTranslation();
  const { search: s, working } = bisect;
  const lock = busy || working;
  const units = [
    ...(mods ?? []).filter((m) => m.enabled).map((m) => ({ key: `mod:${m.id}`, name: m.name })),
    ...groups.filter((g) => groupState(g) === "on").map((g) => ({ key: `group:${g.key}`, name: groupTitle(g, known, t) })),
  ];
  const partial = groups.filter((g) => groupState(g) === "partial").map((g) => groupTitle(g, known, t));
  const name = (key?: string) => (key && s?.names[key]) ?? key ?? "";
  const list = (names: string[]) => (
    <ul className="find-items">
      {names.slice(0, 6).map((n) => (
        <li key={n}>{n}</li>
      ))}
      {names.length > 6 && <li>{t("fixes.more", { count: names.length - 6 })}</li>}
    </ul>
  );

  return (
    <section className="block" id="bisect">
      <div className="view-title-row">
        <h2 className="block-title">{t("fixes.bisect.title")}</h2>
        {!s && (
          <button className="btn" disabled={lock || !gameFound || units.length < 1} onClick={() => void bisect.start(units, partial)}>
            {t("fixes.bisect.start")}
          </button>
        )}
      </div>
      <p className="note">{units.length < 1 && !s ? t("fixes.bisect.few") : t("fixes.bisect.text")}</p>

      {s && s.failed.length > 0 && (
        <div className="notice" role="alert">
          <b>{t("fixes.bisect.failed")}</b>
          <span>{t("fixes.bisect.failedText")}</span>
          {list(s.failed.map(name))}
          <div className="row">
            <button className="btn btn-primary" disabled={lock} onClick={() => void bisect.retry()}>
              {t("fixes.bisect.retry")}
            </button>
            <button className="btn btn-quiet" disabled={lock} onClick={() => void bisect.finish()}>
              {t("fixes.bisect.cancel")}
            </button>
          </div>
        </div>
      )}

      {s && s.failed.length === 0 && !over(s) && (
        <div className="notice" role="status">
          <b>{t("fixes.bisect.step", { step: s.step })}</b>
          <span>{s.phase === "none" ? t("fixes.bisect.testNone") : s.phase === "verify" ? t("fixes.bisect.testOne", { name: name(s.suspects[0]) }) : t("fixes.bisect.testHalf", { off: s.off.length, left: s.suspects.length })}</span>
          <span>{t("fixes.bisect.left", { count: testsLeft(s) })}</span>
          {s.phase === "half" && (
            <>
              <span className="find-head">{t("fixes.bisect.offNow")}</span>
              {list(s.off.map(name))}
            </>
          )}
          {s.skipped.length > 0 && <span className="note">{t("fixes.bisect.skipped", { list: s.skipped.join(", ") })}</span>}
          <div className="row">
            <button className="btn btn-primary" disabled={!gameFound || gameRunning || lock} onClick={onPlay}>
              {t("fixes.bisect.play")}
            </button>
            <button className="btn" disabled={lock || gameRunning} onClick={() => void bisect.answer(true)}>
              {t("fixes.bisect.still")}
            </button>
            <button className="btn" disabled={lock || gameRunning} onClick={() => void bisect.answer(false)}>
              {t("fixes.bisect.gone")}
            </button>
            <button className="btn btn-quiet" disabled={lock} onClick={() => void bisect.finish()}>
              {t("fixes.bisect.cancel")}
            </button>
          </div>
          {gameRunning && <span className="note">{t("fixes.bisect.running")}</span>}
        </div>
      )}

      {s && s.failed.length === 0 && over(s) && (
        <div className="notice ok-notice" role="status">
          <b>{s.phase === "found" ? t("fixes.bisect.found", { name: name(s.suspects[0]) }) : t(`fixes.bisect.${s.phase}`)}</b>
          <span>{t(`fixes.bisect.${s.phase}Text`)}</span>
          {s.phase !== "found" && s.skipped.length > 0 && <span className="note">{t("fixes.bisect.skipped", { list: s.skipped.join(", ") })}</span>}
          <div className="row">
            {s.phase === "found" ? (
              <>
                <button className="btn btn-primary" disabled={lock} onClick={() => void bisect.finish(s.suspects)}>
                  {t("fixes.bisect.keepOff")}
                </button>
                <button className="btn" disabled={lock} onClick={() => void bisect.finish()}>
                  {t("fixes.bisect.restore")}
                </button>
              </>
            ) : (
              <button className="btn" disabled={lock} onClick={() => void bisect.finish()}>
                {t("fixes.bisect.close")}
              </button>
            )}
          </div>
        </div>
      )}
    </section>
  );
}
