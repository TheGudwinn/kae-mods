// "Put the lineup on": what will happen and how much it weighs, then the usual download queue.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Select from "../../components/Select";
import { call, type InstalledMod, type ModDetails, type ModFile, type Profile } from "../../lib/api";
import { formatBytes, humanizeError, isInstallable } from "../../lib/format";
import type { ForeignGroup } from "../../lib/foreign";
import type { Skin as HeroSkin } from "../../lib/heroSkins";
import { keepsReturn, slotLimit, type Skin } from "./model";
import { returnPoint, type ReturnPoint } from "./state";
import i18n from "../../i18n";

export type Plan = {
  off: { hero: string; skin: HeroSkin }[];
  on: HeroSkin[];
  download: Skin[];
  waiting: Skin[];
};

type Item = { skin: Skin; name: string; files: ModFile[]; file: string };
type Skip = { skin: Skin; why: "gone" | "adult" | "nofile" | "error" };
type Checked = { items: Item[]; skipped: Skip[]; limit: number };

const NUMBERED = /pak\d+_dir/i;

type Props = {
  world: { id: string; name: string };
  plan: Plan;
  /** Numbered files that are on now, the game's limit counts them. */
  enabledFiles: number;
  mods: InstalledMod[];
  groups: ForeignGroup[];
  onClose: () => void;
  /** Something changed; `text` says what. */
  onDone: (text: string, failed: string[]) => void;
};

export default function Lineup({ world, plan, enabledFiles, mods, groups, onClose, onDone }: Props) {
  const { t } = useTranslation();
  const [checked, setChecked] = useState<Checked | null>(null);
  const [done, setDone] = useState(0);
  const [working, setWorking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let stale = false;
    const items: Item[] = [];
    const skipped: Skip[] = [];
    (async () => {
      const second = await call<boolean>("second_folder").catch(() => false);
      // a few at a time: the catalog is a public site
      for (let i = 0; i < plan.download.length && !stale; i += 3) {
        await Promise.all(
          plan.download.slice(i, i + 3).map(async (skin) => {
            try {
              const d = await call<ModDetails>("mod_details", { id: skin.mod });
              if (d.summary.nsfw) return void skipped.push({ skin, why: "adult" });
              const files = d.files.filter((f) => isInstallable(f.name) && f.av_clean);
              if (!files.length) return void skipped.push({ skin, why: "nofile" });
              // several variants: the biggest is usually the whole skin, the player can change it below
              const file = files.reduce((a, b) => (b.size > a.size ? b : a)).id;
              items.push({ skin, name: d.summary.name, files, file });
            } catch (e) {
              skipped.push({ skin, why: /not.?found/i.test(String(e)) ? "gone" : "error" });
            }
          }),
        );
        if (!stale) setDone(Math.min(plan.download.length, i + 3));
      }
      if (!stale) {
        items.sort((a, b) => a.skin.hero.localeCompare(b.skin.hero));
        setChecked({ items, skipped, limit: slotLimit(second) });
      }
    })();
    return () => {
      stale = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the plan is fixed for the life of the window
  }, []);

  const size = (checked?.items ?? []).reduce((n, x) => n + (x.files.find((f) => f.id === x.file)?.size ?? 0), 0);
  // a hero keeps their old skin when the new one cannot be downloaded
  const skippedHeroes = new Set(checked?.skipped.map((s) => s.skin.hero));
  const off = plan.off.filter((x) => !skippedHeroes.has(x.hero));
  const filesOf = (s: HeroSkin) => (s.foreign ? s.foreign.files.length : (mods.find((m) => m.id === s.own)?.files.filter((f) => NUMBERED.test(f.name)).length ?? 1));
  const after = enabledFiles - off.reduce((n, x) => n + filesOf(x.skin), 0) + plan.on.reduce((n, s) => n + filesOf(s), 0) + (checked?.items.length ?? 0) + plan.waiting.length;
  const tooMany = !!checked && after > checked.limit;
  const nothing = !!checked && !checked.items.length && !plan.on.length && !off.length;

  const toggle = (s: HeroSkin, enabled: boolean) =>
    s.foreign ? call("set_foreign_enabled", { files: s.foreign.files.map((f) => f.name), id: s.foreign.id, enabled }) : call("set_mod_enabled", { id: s.own, enabled });

  /** The old set goes into a build first. A second lineup in a row keeps the set from before the first one. */
  async function keepOldSet(): Promise<ReturnPoint> {
    const builds = await call<Profile[]>("list_profiles");
    const active = builds.find((b) => b.active)?.id ?? null;
    const before = returnPoint.get();
    if (before && keepsReturn(before, builds)) return { ...before, world: world.id };
    const same = before && builds.some((b) => b.id === before.build) ? before.build : null;
    let build = same;
    if (same !== null) await call("update_profile_from_current", { id: same });
    else {
      const name = t("album.backupName");
      build = await call<number>("create_profile", { name }).catch(() => call<number>("create_profile", { name: `${name} ${new Date().toLocaleString(i18n.language)}` }));
    }
    await call("set_active_profile", { id: active === build ? null : active });
    return { build: build as number, active: active === build ? null : active, world: world.id, local: [], foreign: [], queued: [] };
  }

  async function apply() {
    if (!checked) return;
    setWorking(true);
    setError(null);
    try {
      const old = await keepOldSet();
      const point = { ...old, local: [...old.local], foreign: [...old.foreign], queued: [...old.queued] };
      returnPoint.set(point);
      const failed: string[] = [];
      const lost = new Set<string>();
      for (const x of checked.items) {
        try {
          await call("enqueue_install", { modId: x.skin.mod, fileId: x.file });
          point.queued.push(x.skin.mod);
        } catch (e) {
          if (/already_(installed|queued)/.test(String(e))) continue;
          failed.push(`${x.skin.as}: ${humanizeError(t, e)}`);
          lost.add(x.skin.hero);
        }
      }
      for (const { hero, skin } of off) {
        if (lost.has(hero)) continue;
        try {
          await toggle(skin, false);
          if (skin.foreign) point.foreign.push(skin.foreign.key);
          else if (!mods.find((m) => m.id === skin.own)?.remote_id) point.local.push(skin.own as number);
        } catch (e) {
          failed.push(`${skin.title}: ${humanizeError(t, e)}`);
        }
      }
      for (const s of plan.on) await toggle(s, true).catch((e) => failed.push(`${s.title}: ${humanizeError(t, e)}`));
      returnPoint.set({ ...point });
      onDone(t(point.queued.length ? "album.queued" : "album.put", { name: world.name, count: point.queued.length }), failed);
    } catch (e) {
      setError(humanizeError(t, e));
      setWorking(false);
    }
  }

  const title = t("album.confirmTitle", { name: world.name });
  const groupName = (s: HeroSkin) => s.title || groups.find((g) => g.key === s.foreign?.key)?.key || "";

  return (
    <>
      <div className="scrim scrim-top" />
      <div className="modal-wrap modal-wrap-top" onClick={working ? undefined : onClose}>
        <Dialog className="pick alb-pick" label={title} onClose={() => !working && onClose()}>
          <h2 className="pick-title">{title}</h2>
          {!checked ? (
            <p className="note" role="status">
              {t("album.checking", { done, total: plan.download.length })}
            </p>
          ) : (
            <div className="alb-scroll">
              <p className="alb-sum" role="status">
                {nothing ? t("album.nothing") : checked.items.length ? t("album.download", { count: checked.items.length, size: formatBytes(size) }) : t("album.noDownload")}
              </p>
              {plan.on.length > 0 && <p className="note">{t("album.willOn", { count: plan.on.length })}</p>}
              {plan.waiting.length > 0 && <p className="note">{t("album.waiting", { count: plan.waiting.length })}</p>}
              {off.length > 0 && <p className="note">{t("album.willOff", { list: off.map((x) => `${x.hero} — ${groupName(x.skin)}`).join(", ") })}</p>}
              {checked.skipped.length > 0 && (
                <ul className="alb-skipped">
                  {checked.skipped.map((s) => (
                    <li key={s.skin.mod}>{t(`album.skip.${s.why}`, { who: s.skin.as, hero: s.skin.hero })}</li>
                  ))}
                </ul>
              )}
              {checked.items.some((x) => x.files.length > 1) && (
                <div className="alb-variants">
                  <p className="note">{t("album.variantsHint")}</p>
                  {checked.items
                    .filter((x) => x.files.length > 1)
                    .map((x) => (
                      <div key={x.skin.mod} className="alb-variant">
                        <span>
                          {x.skin.hero} · {x.skin.as}
                        </span>
                        <Select
                          value={x.file}
                          label={t("album.variantFor", { who: x.skin.as })}
                          options={x.files.map((f) => ({ value: f.id, label: `${f.name} · ${formatBytes(f.size)}` }))}
                          onChange={(v) => setChecked({ ...checked, items: checked.items.map((y) => (y === x ? { ...y, file: String(v) } : y)) })}
                        />
                      </div>
                    ))}
                </div>
              )}
              {tooMany && (
                <p className="alb-warn" role="alert">
                  {t("album.tooMany", { after, limit: checked.limit })}
                </p>
              )}
              {!nothing && <p className="note">{t("album.backupNote", { name: t("album.backupName") })}</p>}
            </div>
          )}
          {error && (
            <p className="alb-warn" role="alert">
              {error}
            </p>
          )}
          <div className="confirm-actions">
            <button type="button" className="btn" disabled={working} onClick={onClose} autoFocus>
              {t("confirm.cancel")}
            </button>
            <button type="button" className="btn btn-primary" disabled={!checked || nothing || tooMany || working} onClick={() => void apply()}>
              {t("album.go")}
            </button>
          </div>
        </Dialog>
      </div>
    </>
  );
}
