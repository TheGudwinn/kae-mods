import type { Mod } from "../../lib/api";
import type { CachedMod } from "../../lib/modcache";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { InstalledMod, Profile } from "../../lib/api";
import { launchLabels, type Launch, type LooseLaunch } from "../../lib/launch";
import { pageOf } from "../../lib/openmod";
import { useModInfo } from "../../lib/thumbs";
import Icon from "../../components/Icons";
import StateMark from "../../components/StateMark";
import MoreMenu from "../../components/MoreMenu";
import { publishedBuilds } from "../community/published";
import "../community/community.css";
import "./newbuild.css";
import EmptyState from "../../components/EmptyState";
import Leave from "../../components/Leave";
import BuildDialog from "./BuildDialog";
import { catClass, catName, isKindCategory } from "../../lib/format";
import { smallThumb } from "../../lib/modcache";
import HeroIcon from "../../components/HeroIcon";

/** Covers stacked on a row of the list. */
const STACK = 3;

type Props = {
  profiles: Profile[] | null;
  /** What is in the game now: the difference with the build in use is made from it. */
  installed: InstalledMod[] | null;
  /** Asked from the top bar: open the "new build" window right away. */
  startNew: boolean;
  onStarted: () => void;
  busy: boolean;
  /** The mods are not as the build in use holds them. */
  changed: boolean;
  /** Launch settings that belong to the builds. */
  launch: Launch;
  onCreate: (name: string, withLaunch: boolean) => Promise<boolean>;
  onApply: (p: Profile) => void;
  onUpdate: (p: Profile) => void;
  /** Downloads the mods of the build that are not installed. */
  onInstallMissing: (p: Profile) => void;
  /** Remembers the current launch settings in the build, or forgets them. */
  onLaunch: (p: Profile, remember: boolean) => void;
  onApplyLoose: (l: LooseLaunch) => void;
  onRemoveLoose: (l: LooseLaunch) => void;
  /** Opens the publish form for this build; `packId` when it is already in the catalog. */
  onPublish: (p: Profile, packId?: string) => void;
  onRename: (id: number, name: string) => Promise<boolean>;
  onDelete: (id: number) => void;
  onExport: (p: Profile) => void;
  onImport: () => void;
  onCopyCode: (p: Profile) => void;
  /** A mod of a build is switched on or off inside it. */
  onSwitch: (p: Profile, m: Profile["mods"][number], enabled: boolean) => void;
  onImportCode: (code: string) => Promise<boolean>;
  onGoLibrary: () => void;
  onOpen: (m: Mod) => void;
  onAlbum: () => void;
  /** the switch between my builds and players' builds */
  tabs: React.ReactNode;
};

export default function Profiles({ profiles, installed, startNew, onStarted, busy, changed, launch, onCreate, onApply, onUpdate, onInstallMissing, onLaunch, onApplyLoose, onRemoveLoose, onPublish, onRename, onDelete, onExport, onImport, onCopyCode, onSwitch, onImportCode, onGoLibrary, onOpen, onAlbum, tabs }: Props) {
  const { t } = useTranslation();
  const [dialog, setDialog] = useState<"new" | "import" | null>(null);
  const published = publishedBuilds();
  const [editing, setEditing] = useState<{ id: number; value: string } | null>(null);
  useEffect(() => {
    if (!startNew) return;
    setDialog("new");
    onStarted();
  }, [startNew, onStarted]);
  const [picked, setPicked] = useState<number | null>(null);
  const [query, setQuery] = useState("");
  const many = (profiles?.length ?? 0) > 6;
  const shown = (profiles ?? []).filter((p) => !many || p.name.toLowerCase().includes(query.trim().toLowerCase()));
  // a tile opens the mod's card, built from what the catalog told us about it
  const open = (m: { source: string; remote_id: string; name: string; version: string | null }, c?: CachedMod) =>
    m.source === "gamebanana" && // a mod from a file has no page
    onOpen({ source: m.source, id: m.remote_id, name: c?.name ?? m.name, author: c?.author ?? null, category: c?.category ?? null, thumbnail: c?.thumbnail ?? null, version: m.version, likes: 0, views: 0, updated_at: c?.updated_at ?? 0, page_url: c?.page_url ?? pageOf(m.remote_id) });
  const info = useModInfo((profiles ?? []).flatMap((p) => p.mods.map((m) => m.remote_id)));
  // a click only shows a build; switching it on is a button of its own
  const sel = shown.find((p) => p.id === picked) ?? shown.find((p) => p.active) ?? shown[0];
  const cov = (m: Profile["mods"][number]) => {
    const c = info[m.remote_id];
    return c?.thumbnail ? <img src={smallThumb(c.thumbnail)} alt="" loading="lazy" /> : <span className="no-pic" aria-hidden>KAE<br />MODS</span>;
  };
  // what is switched on now and not in the build, and the other way round
  const held = (m: InstalledMod) => sel?.mods.find((x) => x.source === m.source && x.remote_id === m.remote_id);
  const off = sel?.active && changed ? (installed ?? []).filter((m) => m.remote_id && !m.enabled && held(m)?.enabled).map((m) => m.name) : [];
  const added = sel?.active && changed ? (installed ?? []).filter((m) => m.remote_id && m.enabled && !held(m)?.enabled).map((m) => m.name) : [];
  const missingIn = sel?.mods.filter((m) => !m.installed).length ?? 0;

  return (
    <section className="view">
      <header className="view-head">
        <div className="view-title-row">
          <div className="title-tabs">
            <h1 className="view-title">{t("nav.profilesAll")}</h1>
            {tabs}
          </div>
          <div className="head-actions">
            <button className="btn btn-primary" disabled={busy} onClick={() => setDialog("new")}>
              <Icon name="plus" size={16} />
              {t("profiles.newBlock")}
            </button>
            <MoreMenu
              label={t("library.more")}
              items={[
                { label: t("profiles.importShort"), disabled: busy, onClick: () => setDialog("import") },
                { label: t("album.open"), onClick: onAlbum },
              ]}
            >
              <Icon name="more" size={18} />
            </MoreMenu>
          </div>
        </div>
      </header>

      {profiles && profiles.length === 0 && (
        <EmptyState art="profiles" title={t("profiles.emptyTitle")} text={t("profiles.empty")}>
          <button className="btn btn-primary" onClick={onGoLibrary}>
            {t("profiles.toLibrary")}
          </button>
          <button className="btn" disabled={busy} onClick={() => setDialog("import")}>
            {t("profiles.importShort")}
          </button>
        </EmptyState>
      )}

      {many && <input className="field search builds-find" data-page-search type="search" value={query} placeholder={t("profiles.findBuild")} aria-label={t("profiles.findBuild")} onChange={(e) => setQuery(e.target.value)} />}
      {many && shown.length === 0 && <p className="note">{t("profiles.nothingFound")}</p>}
      {sel && (
        <div className="builds">
          <aside className="builds-list block">
            <ul>
              {shown.map((p) => {
                const missing = p.mods.filter((m) => !m.installed).length;
                return (
                  <li key={p.id}>
                    <button type="button" className="build-row" aria-current={p.id === sel.id ? "true" : undefined} onClick={() => (setPicked(p.id), setEditing(null))}>
                      <span className="build-stack" aria-hidden="true">
                        {p.mods.slice(0, STACK).map((m) => <i key={`${m.source}:${m.remote_id}`}>{cov(m)}</i>)}
                      </span>
                      <span className="build-row-text">
                        <b title={p.name}>{p.name}</b>
                        <small>
                          {p.active && <span className="is-ok">{t("profiles.active")} · </span>}
                          {p.active && changed ? <span className="is-changed">{t("profiles.changed")}</span> : missing > 0 ? <span className="is-changed">{t("profiles.missingCount", { count: missing })}</span> : t("profiles.counts", { total: p.mods.length, on: p.mods.filter((m) => m.enabled).length })}
                        </small>
                      </span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </aside>

          <div className="builds-pane block">
            <header>
              <div>
                <small className={sel.active ? "is-ok" : ""}>{sel.active ? t("profiles.active") : t("profiles.counts", { total: sel.mods.length, on: sel.mods.filter((m) => m.enabled).length })}</small>
                {editing?.id === sel.id ? (
                  <form
                    className="rename"
                    onSubmit={async (e) => {
                      e.preventDefault();
                      if (await onRename(sel.id, editing.value)) setEditing(null);
                    }}
                  >
                    <input className="field" autoFocus value={editing.value} maxLength={100} aria-label={t("profiles.rename")} onChange={(e) => setEditing({ id: sel.id, value: e.target.value })} />
                    <button className="btn btn-primary" type="submit" disabled={busy || !editing.value.trim()}>
                      {t("profiles.save")}
                    </button>
                    <button className="btn btn-quiet" type="button" onClick={() => setEditing(null)}>
                      {t("profiles.cancel")}
                    </button>
                  </form>
                ) : (
                  <h2 title={sel.name}>{sel.name}</h2>
                )}
                {launch.of(sel.id) && <small>{t("launch.meta", { list: launchLabels(launch.of(sel.id)!, (k) => t(k)).join(", ") })}</small>}
              </div>
              <div className="profile-actions">
                {!sel.active ? (
                  <button className="btn btn-primary" disabled={busy} onClick={() => onApply(sel)}>
                    {t("profiles.apply")}
                  </button>
                ) : changed && off.length === 0 && added.length === 0 ? (
                  <button className="btn btn-primary" disabled={busy} onClick={() => onUpdate(sel)}>
                    {t("profiles.saveChanges")}
                  </button>
                ) : null}
                <MoreMenu
                  label={t("profiles.share")}
                  disabled={busy}
                  items={[
                    { label: published[sel.id] ? t("profiles.republish") : t("profiles.publish"), disabled: sel.mods.length === 0, onClick: () => onPublish(sel, published[sel.id]) },
                    { label: t("profiles.copyCode"), onClick: () => onCopyCode(sel) },
                    { label: t("profiles.export"), onClick: () => onExport(sel) },
                  ]}
                >
                  <Icon name="share" size={16} />
                  {t("profiles.share")}
                </MoreMenu>
                <MoreMenu
                  label={`${t("profiles.more")}: ${sel.name}`}
                  className="btn btn-dots"
                  disabled={busy}
                  items={[
                    sel.active ? { label: changed ? t("profiles.dropChanges") : t("profiles.applyAgain"), onClick: () => onApply(sel) } : { label: t("profiles.update"), onClick: () => onUpdate(sel) },
                    { label: launch.of(sel.id) ? t("launch.refresh") : t("launch.remember"), onClick: () => onLaunch(sel, true) },
                    ...(launch.of(sel.id) ? [{ label: t("launch.forget"), onClick: () => onLaunch(sel, false) }] : []),
                    { label: t("profiles.rename"), onClick: () => setEditing({ id: sel.id, value: sel.name }) },
                    { label: t("profiles.remove"), danger: true, onClick: () => onDelete(sel.id) },
                  ]}
                >
                  <Icon name="more" size={18} />
                </MoreMenu>
              </div>
            </header>

            {(off.length > 0 || added.length > 0) && (
              <section className="build-diff">
                <h3>{t("profiles.diffTitle")}</h3>
                {([["diffOn", added], ["diffOff", off]] as const).map(([key, names]) => names.length > 0 && (
                  <div key={key} className={key}>
                    <h4>{t(`profiles.${key}`)} <span>{names.length}</span></h4>
                    <ul>{names.map((n) => <li key={n} title={n}>{n}</li>)}</ul>
                  </div>
                ))}
                {sel.active && changed && (
                  <div className="row build-diff-actions">
                    <button className="btn btn-sm btn-primary" disabled={busy} onClick={() => onUpdate(sel)}>
                      {t("profiles.saveChanges")}
                    </button>
                    <button className="btn btn-sm" disabled={busy} onClick={() => onApply(sel)}>
                      {t("profiles.dropChanges")}
                    </button>
                  </div>
                )}
              </section>
            )}
            {missingIn > 0 && (
              <button className="btn" disabled={busy} onClick={() => onInstallMissing(sel)}>
                {t("profiles.installMissing", { count: missingIn })}
              </button>
            )}
            {sel.mods.length === 0 && <p className="note">{t("profiles.empty_set")}</p>}
            <ul className="build-rows">
              {sel.mods.map((m) => {
                const c = info[m.remote_id];
                return (
                  <li key={`${m.source}:${m.remote_id}`}>
                    <button type="button" className={m.enabled ? "" : "is-off"} onClick={() => open(m, c)}>
                      <span className="build-pic">{cov(m)}</span>
                      <b title={m.name}>{m.name}</b>
                      {c?.category ? (
                        <span className={`tag ${isKindCategory(c.category) ? catClass(c.category) : "tag-hero"}`}>
                          {!isKindCategory(c.category) && <HeroIcon name={c.category} className="tag-ico" />}
                          {catName(t, c.category)}
                        </span>
                      ) : <span />}
                      {!m.installed && <small className="is-changed">{t("profiles.notInstalled")}</small>}
                    </button>
                    {m.installed && <StateMark state={m.enabled ? "on" : "off"} label={m.name} hint={t(m.enabled ? "profiles.switchOff" : "profiles.switchOn")} disabled={busy} onClick={() => onSwitch(sel, m, !m.enabled)} />}
                  </li>
                );
              })}
            </ul>
          </div>
        </div>
      )}

      {launch.loose.length > 0 && (
        <section className="block loose">
          <h2 className="block-title">{t("launch.looseTitle")}</h2>
          <p className="note">{t("launch.looseText")}</p>
          <ul>
            {launch.loose.map((l) => {
              const build = profiles?.find((p) => p.id === l.build);
              return (
                <li key={l.id}>
                  <div>
                    <b>{l.name}</b>
                    <small>{[build && t("launch.looseBuild", { name: build.name }), launchLabels(l.prefs, (k) => t(k)).join(", ")].filter(Boolean).join(" · ")}</small>
                  </div>
                  <button className="btn" disabled={busy} onClick={() => onApplyLoose(l)}>
                    {t("profiles.apply")}
                  </button>
                  <button className="btn-icon btn-icon-danger" aria-label={`${t("profiles.remove")}: ${l.name}`} title={t("profiles.remove")} onClick={() => onRemoveLoose(l)}>
                    <Icon name="trash" size={16} />
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      )}

      <Leave top>{dialog && <BuildDialog mode={dialog} busy={busy} onClose={() => setDialog(null)} onCreate={onCreate} onImportCode={onImportCode} onImportFile={onImport} />}</Leave>
    </section>
  );
}
