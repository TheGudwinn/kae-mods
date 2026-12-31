import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type AddonContent, type ConflictPair, type InstalledMod } from "../../lib/api";
import { leftovers, sizeOf } from "../../lib/cleanup";
import type { ForeignGroup } from "../../lib/foreign";
import { formatBytes } from "../../lib/format";
import { shareHealth } from "../../lib/health";
import { changesTo, snapshots, takeSnapshot, type Snapshot } from "../../lib/snapshots";

type Props = {
  mods: InstalledMod[] | null;
  groups: ForeignGroup[];
  contents: AddonContent[];
  build: string | null;
  busy: boolean;
  onSwitch: (ids: number[], groups: ForeignGroup[], enabled: boolean) => void;
  onRemove: (ids: number[]) => void;
};

/** Snapshots of what was on, and the clean-up of mods that change nothing. */
export default function Tidy({ mods, groups, contents, build, busy, onSwitch, onRemove }: Props) {
  const { t, i18n } = useTranslation();
  const list = snapshots.use();
  const sharing = shareHealth.use();
  const [pairs, setPairs] = useState<ConflictPair[]>([]);
  useEffect(() => {
    let stale = false;
    void call<ConflictPair[]>("mod_conflicts").then((p) => !stale && setPairs(p), (e) => console.error("conflicts", e));
    return () => {
      stale = true;
    };
  }, [mods]);
  if (!mods) return null;

  const files = new Map(contents.map((c) => [c.name.replace(/\.disabled$/i, ""), c.content.total_files]));
  const found = leftovers(mods, files, pairs);
  const back = (s: Snapshot) => {
    const c = changesTo(s, mods, groups);
    if (c.on.ids.length + c.on.groups.length > 0) onSwitch(c.on.ids, c.on.groups, true);
    if (c.off.ids.length + c.off.groups.length > 0) onSwitch(c.off.ids, c.off.groups, false);
  };
  const count = (s: Snapshot) => {
    const c = changesTo(s, mods, groups);
    return c.on.ids.length + c.on.groups.length + c.off.ids.length + c.off.groups.length;
  };
  const when = (at: number) => new Date(at).toLocaleString(i18n.language, { day: "numeric", month: "long", hour: "2-digit", minute: "2-digit" });

  return (
    <>
      <details className="fold-block block">
        <summary>
          {t("fixes.snap.title")}
          {list.length > 0 && <small>{t("fixes.snap.last", { when: when(Math.max(...list.map((x) => x.at))) })}</small>}
        </summary>
      <section className="block">
        <div className="view-title-row">
          <span />
          <button type="button" className="btn" onClick={() => takeSnapshot(mods, groups, build, false)}>
            {t("fixes.snap.take")}
          </button>
        </div>
        <p className="note">{t("fixes.snap.text")}</p>
        <ul className="finds">
          {list.map((s) => (
            <li key={s.at} className="find find-info">
              <div className="find-main">
                <div className="find-title">{when(s.at)}</div>
                <p className="find-text">
                  {s.auto ? t("fixes.snap.auto", { build: s.build }) : t("fixes.snap.hand")} · {t("fixes.snap.on", { count: Object.values(s.mods).filter(Boolean).length })}
                </p>
              </div>
              <button type="button" className="btn btn-sm" disabled={busy || count(s) === 0} onClick={() => back(s)}>
                {count(s) === 0 ? t("fixes.snap.same") : t("fixes.snap.back", { count: count(s) })}
              </button>
            </li>
          ))}
        </ul>
      </section>
      </details>
      <details className="fold-block block">
        <summary>{t("fixes.tidy.title")}</summary>
      <section className="block">
        {found.copies.length + found.hidden.length + found.off.length === 0 && <p className="note">{t("fixes.tidy.clean")}</p>}
        <ul className="finds">
          {(["copies", "hidden", "off"] as const).map(
            (kind) =>
              found[kind].length > 0 && (
                <li key={kind} className="find find-info">
                  <div className="find-main">
                    <div className="find-title">
                      {t(`fixes.tidy.${kind}`, { count: found[kind].length })} · {formatBytes(sizeOf(found[kind]))}
                    </div>
                    <p className="find-text">{t(`fixes.tidy.${kind}_text`)}</p>
                    <details className="compat-details">
                      <summary>{t("fixes.moreInfo")}</summary>
                      <ul className="find-items">
                        {found[kind].map((m) => (
                          <li key={m.id}>{m.name}</li>
                        ))}
                      </ul>
                    </details>
                  </div>
                  {kind === "hidden" ? (
                    <button type="button" className="btn btn-sm" disabled={busy} onClick={() => onSwitch(found[kind].map((m) => m.id), [], false)}>
                      {t("fixes.fix_disable")}
                    </button>
                  ) : (
                    <button type="button" className="btn btn-sm btn-danger" disabled={busy} onClick={() => onRemove(found[kind].map((m) => m.id))}>
                      {t("fixes.tidy.remove")}
                    </button>
                  )}
                </li>
              ),
          )}
        </ul>
      </section>
      </details>
      <label className="check">
        <input type="checkbox" checked={sharing} onChange={(e) => shareHealth.set(e.target.checked)} />
        <span>{t("fixes.health")}</span>
      </label>
    </>
  );
}
