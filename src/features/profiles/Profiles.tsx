import type { Mod } from "../../lib/api";
import type { CachedMod } from "../../lib/modcache";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Profile } from "../../lib/api";
import { launchLabels, type Launch, type LooseLaunch } from "../../lib/launch";
import { pageOf } from "../../lib/openmod";
import { useModInfo } from "../../lib/thumbs";
import Icon from "../../components/Icons";
import MoreMenu from "../../components/MoreMenu";
import { publishedBuilds } from "../community/published";
import "../community/community.css";
import "./newbuild.css";
import EmptyState from "../../components/EmptyState";
import Leave from "../../components/Leave";
import BuildDialog from "./BuildDialog";
import BuildMods from "./BuildMods";

/** Mods shown on a card: every card has the same size, the rest is one click away. */
const STRIP = 4;

type Props = {
  profiles: Profile[] | null;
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
  onCopyPortable: (p: Profile) => void;
  onImportCode: (code: string) => Promise<boolean>;
  onGoLibrary: () => void;
  onOpen: (m: Mod) => void;
  onAlbum: () => void;
};

export default function Profiles({ profiles, startNew, onStarted, busy, changed, launch, onCreate, onApply, onUpdate, onInstallMissing, onLaunch, onApplyLoose, onRemoveLoose, onPublish, onRename, onDelete, onExport, onImport, onCopyCode, onCopyPortable, onImportCode, onGoLibrary, onOpen, onAlbum }: Props) {
  const { t } = useTranslation();
  const [dialog, setDialog] = useState<"new" | "import" | null>(null);
  const published = publishedBuilds();
  const [editing, setEditing] = useState<{ id: number; value: string } | null>(null);
  useEffect(() => {
    if (!startNew) return;
    setDialog("new");
    onStarted();
  }, [startNew, onStarted]);
  const [inside, setInside] = useState<number | null>(null);
  const insideBuild = profiles?.find((p) => p.id === inside);
  const [query, setQuery] = useState("");
  const many = (profiles?.length ?? 0) > 6;
  const shown = (profiles ?? []).filter((p) => !many || p.name.toLowerCase().includes(query.trim().toLowerCase()));
  // a tile opens the mod's card, built from what the catalog told us about it
  const open = (m: { source: string; remote_id: string; name: string; version: string | null }, c?: CachedMod) =>
    m.source === "gamebanana" && // a mod from a file has no page
    onOpen({ source: m.source, id: m.remote_id, name: c?.name ?? m.name, author: c?.author ?? null, category: c?.category ?? null, thumbnail: c?.thumbnail ?? null, version: m.version, likes: 0, views: 0, updated_at: c?.updated_at ?? 0, page_url: c?.page_url ?? pageOf(m.remote_id) });
  const info = useModInfo((profiles ?? []).flatMap((p) => p.mods.map((m) => m.remote_id)));

  return (
    <section className="view">
      <header className="view-head">
        <div className="view-title-row">
          <h1 className="view-title">{t("profiles.title")}</h1>
          <div className="head-actions">
            <button className="btn" onClick={onAlbum}>
              {t("album.open")}
            </button>
            <button className="btn" disabled={busy} onClick={() => setDialog("import")}>
              {t("profiles.importShort")}
            </button>
            <button className="btn btn-primary" disabled={busy} onClick={() => setDialog("new")}>
              <Icon name="plus" size={16} />
              {t("profiles.newBlock")}
            </button>
          </div>
        </div>
        <p className="view-sub">{t("profiles.subtitle")}</p>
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
      <ul className="profiles">
        {shown.map((p) => {
          const on = p.mods.filter((m) => m.enabled).length;
          const missing = p.mods.filter((m) => !m.installed).length;
          const prefs = launch.of(p.id);
          return (
            <li key={p.id} className={`profile ${p.active ? "profile-active" : ""}`}>
              <div className="profile-main">
                {editing?.id === p.id ? (
                  <form
                    className="rename"
                    onSubmit={async (e) => {
                      e.preventDefault();
                      if (await onRename(p.id, editing.value)) setEditing(null);
                    }}
                  >
                    <input className="field" autoFocus value={editing.value} maxLength={100} aria-label={t("profiles.rename")} onChange={(e) => setEditing({ id: p.id, value: e.target.value })} />
                    <button className="btn btn-primary" type="submit" disabled={busy || !editing.value.trim()}>
                      {t("profiles.save")}
                    </button>
                    <button className="btn btn-quiet" type="button" onClick={() => setEditing(null)}>
                      {t("profiles.cancel")}
                    </button>
                  </form>
                ) : (
                  <div className="profile-name">
                    <span className="build-title" title={p.name}>{p.name}</span>
                    {p.active && <span className="tag-active">{t("profiles.active")}</span>}
                    {p.active && changed && <span className="tag-changed" title={t("profiles.changedHint")}>{t("profiles.changed")}</span>}
                  </div>
                )}
                <div className="slot-meta">
                  <button className="link" onClick={() => setInside(p.id)}>{t("profiles.counts", { total: p.mods.length, on })}</button>
                  {missing > 0 && <span className="missing"> · {t("profiles.missingCount", { count: missing })}</span>}
                  {prefs && ` · ${t("launch.meta", { list: launchLabels(prefs, (k) => t(k)).join(", ") })}`}
                </div>
                <div className="build-strip">
                  {p.mods.slice(0, p.mods.length > STRIP ? STRIP - 1 : STRIP).map((m) => {
                    const c = info[m.remote_id];
                    return (
                      <button key={`${m.source}:${m.remote_id}`} className={`build-tile ${m.enabled ? "" : "is-off"} ${m.installed ? "" : "is-missing"}`} title={`${m.name} · ${m.installed ? (m.enabled ? t("profiles.on") : t("profiles.off")) : t("profiles.notInstalled")}`} aria-label={m.name} onClick={() => open(m, c)}>
                        <span className="build-pic">{c?.thumbnail ? <img src={c.thumbnail} alt="" loading="lazy" /> : <span className="no-pic" aria-hidden>KAE<br />MODS</span>}</span>
                        <span className="build-name">{m.name}</span>
                      </button>
                    );
                  })}
                  {p.mods.length > STRIP && (
                    <button className="build-tile build-all" onClick={() => setInside(p.id)} aria-label={t("profiles.allMods", { count: p.mods.length })}>
                      <span className="build-pic">+{p.mods.length - STRIP + 1}</span>
                      <span className="build-name">{t("profiles.showAll")}</span>
                    </button>
                  )}
                  {p.mods.length === 0 && <p className="note">{t("profiles.empty_set")}</p>}
                </div>
              </div>

              <div className="profile-actions">
                {p.active ? (
                  <button className="btn" disabled={busy || !changed} title={changed ? undefined : t("profiles.sameHint")} onClick={() => onUpdate(p)}>
                    {changed ? t("profiles.saveChanges") : t("profiles.same")}
                  </button>
                ) : (
                  <button className="btn btn-primary" disabled={busy} onClick={() => onApply(p)}>
                    {t("profiles.apply")}
                  </button>
                )}
                <MoreMenu
                  label={t("profiles.share")}
                  disabled={busy}
                  items={[
                    { label: published[p.id] ? t("profiles.republish") : t("profiles.publish"), disabled: p.mods.length === 0, onClick: () => onPublish(p, published[p.id]) },
                    { label: t("profiles.copyCode"), onClick: () => onCopyCode(p) },
                    { label: t("profiles.copyPortable"), disabled: p.mods.length === 0, onClick: () => onCopyPortable(p) },
                    { label: t("profiles.export"), onClick: () => onExport(p) },
                  ]}
                >
                  <Icon name="share" size={16} />
                  {t("profiles.share")}
                </MoreMenu>
                <MoreMenu
                  label={`${t("profiles.more")}: ${p.name}`}
                  className="btn btn-dots"
                  disabled={busy}
                  items={[
                    { label: t("profiles.showAll"), onClick: () => setInside(p.id) },
                    ...(missing > 0 ? [{ label: t("profiles.installMissing", { count: missing }), onClick: () => onInstallMissing(p) }] : []),
                    p.active ? { label: changed ? t("profiles.dropChanges") : t("profiles.applyAgain"), onClick: () => onApply(p) } : { label: t("profiles.update"), onClick: () => onUpdate(p) },
                    { label: prefs ? t("launch.refresh") : t("launch.remember"), onClick: () => onLaunch(p, true) },
                    ...(prefs ? [{ label: t("launch.forget"), onClick: () => onLaunch(p, false) }] : []),
                    { label: t("profiles.rename"), onClick: () => setEditing({ id: p.id, value: p.name }) },
                    { label: t("profiles.remove"), danger: true, onClick: () => onDelete(p.id) },
                  ]}
                >
                  <Icon name="more" size={18} />
                </MoreMenu>
              </div>
            </li>
          );
        })}
      </ul>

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

      <Leave top>{insideBuild && <BuildMods build={insideBuild} info={info} busy={busy} onClose={() => setInside(null)} onOpen={(m, c) => (setInside(null), open(m, c))} onInstallMissing={() => (setInside(null), onInstallMissing(insideBuild))} />}</Leave>
      <Leave top>{dialog && <BuildDialog mode={dialog} busy={busy} onClose={() => setDialog(null)} onCreate={onCreate} onImportCode={onImportCode} onImportFile={onImport} />}</Leave>
    </section>
  );
}
