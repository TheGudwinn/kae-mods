import { addToGroup, dropGroup, groupList, takeFromGroup } from "./groups";
import { useEffect, useMemo, useState, useRef } from "react";
import { useTranslation } from "react-i18next";
import { call, type AddonContent, type ConflictPair, type Content, type InstalledMod, type LastAction, type Mod, type ModUpdate, type UpdateReport } from "../../lib/api";
import { groupState, groupTitle, newerOnCatalog, type ForeignGroup, type GroupState } from "../../lib/foreign";
import { smallThumb, type CachedMod } from "../../lib/modcache";
import { contentForFiles, mainKinds } from "../../lib/content";
import { catName, formatBytes } from "../../lib/format";
import { camStateOf, repairTitle, type CamState, type Compat } from "../../lib/compat";
import MoreMenu from "../../components/MoreMenu";
import StateMark from "../../components/StateMark";
import { SearchField } from "../../components/SearchField";
import { Fold } from "../../components/Leave";
import Select from "../../components/Select";
import { useFlip, useSteadyBusy } from "../../lib/motion";
import Icon from "../../components/Icons";
import Attention, { type AttentionInfo } from "../../components/Attention";
import EmptyState from "../../components/EmptyState";
import Leave from "../../components/Leave";
import { modOf, pageOf } from "../../lib/openmod";
import ConflictDialog, { type ConflictWith } from "./ConflictDialog";
import { useRowDrag } from "./useRowDrag";
import { openExternal } from "../../lib/open";
import { Tags } from "./ContentView";
import { foreignPin, ownPin, setPinned, usePins } from "../../lib/pins";
import { useHeroPortraits } from "../../lib/portraits";
import { realHeroes } from "../../lib/heroes";

type Props = {
  mods: InstalledMod[] | null;
  /** Mods installed by other managers, one entry per mod, and what the catalog knows about them. */
  groups: ForeignGroup[];
  known: Record<string, CachedMod | null>;
  /** What each addon installed by this app contains. */
  contents: AddonContent[];
  last: LastAction | null;
  busy: boolean;
  onToggle: (id: number, enabled: boolean) => void;
  onToggleForeign: (g: ForeignGroup, enabled: boolean) => void;
  onRemove: (id: number) => void;
  onUndo: () => void;
  onReorder: (ids: number[]) => void;
  /** Opens the window of a mod the catalog knows. */
  onOpen: (m: Mod) => void;
  /** What the mods need, shown above the list. */
  attention: AttentionInfo | null;
  report: UpdateReport | null;
  checking: boolean;
  /** Looks for updates and checks the hero cameras. */
  onCheck: () => void;
  onUpdate: (id: number) => void;
  /** Opens the list of versions of a mod this app installed. */
  onVersions: (id: number, name: string) => void;
  /** Updates a mod that another manager installed, inside the app. */
  onUpdateForeign: (remoteId: string, name: string) => void;
  /** Updates the selected mods that have an update: ours by id, other managers' by catalog id. */
  onBulkUpdate: (ids: number[], foreignMods: { id: string; name: string }[]) => void;
  onGoCatalog: () => void;
  /** Takes over what Deadlock Mod Manager has. */
  onImportDmm: () => void;
  /** Installs a mod from a file on this computer. */
  onInstallFile: () => void;
  /** Camera check of the hero models inside the mods. */
  compat: Compat;
  gameFound: boolean;
  /** The game is running now: changes apply on its next start. */
  gameRunning: boolean;
  onBulkToggle: (ids: number[], groups: ForeignGroup[], enabled: boolean) => void;
  /** `others`: selected mods of other managers, which stay. */
  onBulkRemove: (ids: number[], others: number) => void;
};

/** One tile of the library, whoever installed the mod. */
type Item = {
  key: string;
  title: string;
  thumb: string | null;
  sub: string;
  state: GroupState;
  content: Content | null;
  size: number;
  hero: string | null;
  kinds: string[];
  own?: InstalledMod;
  group?: ForeignGroup;
  update?: ModUpdate;
  /** Another manager's mod whose catalog page changed after the file was put here: maybe a newer version. */
  newer?: { modified: number; installed: number; url: string };
  /** Camera check: needs the repair, or has been repaired. */
  cam?: CamState;
  error?: string;
  /** The catalog (GameBanana) knows this mod. */
  found: boolean;
  /** Position in the load order for our own mods. */
  order: number;
};

type Status = "all" | "on" | "off" | "updates" | "conflicts";
type Sort = "load" | "name" | "size" | "state";

/** Catalog thumbnail at the size the catalog gives (a tile is wider than the 100 px preview). Defined here, not inside the page, so tiles keep their image when the list re-renders. */
function Thumb({ url }: { url: string }) {
  return (
    <img
      className="tile-img"
      src={url}
      alt=""
      loading="lazy"
      decoding="async"
      onError={(e) => {
        // the full-size picture is the default; the small one is only a fallback
        const img = e.currentTarget;
        const small = smallThumb(url);
        if (img.src !== small) img.src = small;
      }}
    />
  );
}

export default function Library({ mods, groups, known, contents, last, busy, onToggle, onToggleForeign, onRemove, onUndo, attention, report, checking, onCheck, onUpdate, onVersions, onUpdateForeign, onBulkUpdate, onGoCatalog, onImportDmm, onInstallFile, compat, gameFound, gameRunning, onReorder, onOpen, onBulkToggle, onBulkRemove }: Props) {
  const { t } = useTranslation();
  const [picked, setPicked] = useState<Set<string>>(new Set()); // tiles selected for a bulk action
  const [query, setQuery] = useState("");
  const [status, setStatus] = useState<Status>("all");
  const [tune, setTune] = useState(false);
  const [kind, setKind] = useState("");
  const [hero, setHero] = useState("");
  const [sort, setSort] = useState<Sort>("load");
  const myGroups = groupList.use();
  const [group, setGroup] = useState("");
  const [grouping, setGrouping] = useState(false);
  const [newGroup, setNewGroup] = useState("");
  const inGroup = myGroups.find((g) => g.name === group);

  const pick = (key: string) =>
    setPicked((prev) => {
      const next = new Set(prev);
      if (!next.delete(key)) next.add(key);
      return next;
    });

  // the new order is shown at once and holds until the list is read again
  const [placed, setPlaced] = useState<number[] | null>(null);
  useEffect(() => setPlaced(null), [mods]);
  const own = useMemo(() => {
    const list = mods ?? [];
    return placed ? [...list].sort((a, b) => placed.indexOf(a.id) - placed.indexOf(b.id)) : list;
  }, [mods, placed]);
  const portrait = useHeroPortraits();
  // the check is cheap to repeat and reads the mod files themselves, so it follows what is installed
  const filesKey = useMemo(() => [...own.flatMap((m) => m.files.map((f) => `${f.name}:${f.enabled}`)), ...groups.flatMap((g) => g.files.map((f) => `${f.name}:${f.enabled}`))].sort().join("|"), [own, groups]);
  const { scan: scanCompat } = compat;
  useEffect(() => {
    if (gameFound && mods && filesKey) void scanCompat();
  }, [gameFound, mods, filesKey, scanCompat]);
  // read again whenever the list is: switching, moving and installing all change who wins
  const [pairs, setPairs] = useState<ConflictPair[]>([]);
  useEffect(() => {
    if (!gameFound || !mods) return;
    let live = true;
    call<ConflictPair[]>("mod_conflicts")
      .then((p) => live && setPairs(p))
      .catch(() => live && setPairs([]));
    return () => {
      live = false;
    };
  }, [gameFound, mods, groups]);
  const pins = usePins();
  const [clashOf, setClashOf] = useState<string | null>(null);
  const updateFor = (id: number): ModUpdate | undefined => report?.updates.find((u) => u.mod_id === id);

  const items: Item[] = useMemo(() => {
    const list: Item[] = [];
    own.forEach((m, i) => {
      const c = contentForFiles(contents, m.files.map((f) => f.name));
      const cat = m.remote_id ? known[m.remote_id] : null;
      const size = m.files.reduce((s, f) => s + f.size, 0);
      list.push({
        key: `mod-${m.id}`,
        title: m.name,
        thumb: cat?.thumbnail ?? null,
        sub: [m.version && `v${m.version}`, formatBytes(size), m.files.length > 1 && t("library.files", { count: m.files.length })].filter(Boolean).join(" · "),
        state: m.enabled ? "on" : "off",
        content: c,
        size,
        hero: (c ? realHeroes(c.heroes)[0]?.name : null) ?? null,
        kinds: c ? mainKinds(c, 6) : [],
        found: !!cat,
        own: m,
        update: updateFor(m.id),
        cam: camStateOf(compat.report, m.files.map((f) => f.name)) ?? undefined,
        order: i,
      });
    });
    groups.forEach((g, i) => {
      const mod = g.id ? known[g.id] : null;
      const hint = !g.id && g.content ? [...new Set(g.content.sample.map((p) => p.split("/").pop() ?? p))].slice(0, 2).join(", ") : null;
      const err = g.files.find((f) => f.error)?.error;
      list.push({
        key: `foreign-${g.key}`,
        title: groupTitle(g, known, t),
        thumb: mod?.thumbnail ?? null,
        sub: [mod ? [mod.author, mod.category && catName(t, mod.category)].filter(Boolean).join(" · ") : hint, g.files.length > 1 ? t("library.files", { count: g.files.length }) : null, formatBytes(g.size)].filter(Boolean).join(" · "),
        state: groupState(g),
        content: g.content,
        size: g.size,
        hero: (g.content ? realHeroes(g.content.heroes)[0]?.name : null) ?? null,
        kinds: g.content ? mainKinds(g.content, 6) : [],
        found: !!mod,
        newer: newerOnCatalog(g, mod),
        group: g,
        error: err ?? undefined,
        cam: camStateOf(compat.report, g.files.map((f) => f.name)) ?? undefined,
        order: own.length + i,
      });
    });
    return list;
    // eslint-disable-next-line react-hooks/exhaustive-deps -- updateFor only reads `report`
  }, [own, groups, known, contents, report, compat.report, pins, t]);

  /** Conflicts by row. Files of one mod that overlap each other are its own business. */
  const clashes = useMemo(() => {
    const rowOf = new Map<string, Item>();
    for (const i of items) for (const f of i.own?.files ?? i.group?.files ?? []) rowOf.set(f.name.replace(/\.disabled$/, ""), i);
    const out = new Map<string, ConflictWith[]>();
    const add = (it: Item, other: Item, wins: boolean, p: ConflictPair) => {
      const list = out.get(it.key) ?? [];
      const same = list.find((c) => c.key === other.key && c.wins === wins);
      if (same) {
        same.count += p.count;
        same.files = [...new Set([...same.files, ...p.files])];
      } else list.push({ key: other.key, title: other.title, wins, count: p.count, files: p.files });
      out.set(it.key, list);
    };
    for (const p of pairs) {
      const w = rowOf.get(p.winner);
      const l = rowOf.get(p.loser);
      if (!w || !l || w === l) continue;
      add(w, l, true, p);
      add(l, w, false, p);
    }
    return out;
  }, [items, pairs]);
  // the last conflict was settled while its filter was on: show the whole list again
  useEffect(() => {
    if (clashes.size === 0) setStatus((s) => (s === "conflicts" ? "all" : s));
  }, [clashes]);

  const heroes = useMemo(() => [...new Set(items.map((i) => i.hero).filter((h): h is string => !!h))].sort((a, b) => a.localeCompare(b)), [items]);
  const kinds = useMemo(() => [...new Set(items.flatMap((i) => i.kinds))].sort(), [items]);

  const q = query.trim().toLowerCase();
  const visible = useMemo(() => {
    const hay = (i: Item) =>
      [i.title, i.sub, ...(i.content?.heroes.map((h) => `${h.name} ${h.code}`) ?? []), ...i.kinds.map((k) => t(`kind.${k}`)), ...(i.own?.files.map((f) => f.name) ?? []), ...(i.group?.files.map((f) => f.name) ?? []), i.group?.id ?? ""]
        .join(" ")
        .toLowerCase();
    const out = items.filter(
      (i) =>
        (!q || hay(i).includes(q)) &&
        (status === "all" || (status === "conflicts" ? clashes.has(i.key) : status === "updates" ? !!i.update || !!i.newer : status === "on" ? i.state !== "off" : i.state === "off")) &&
        (!kind || i.kinds.includes(kind)) &&
        (!hero || i.hero === hero) &&
        (!inGroup || inGroup.keys.includes(i.key)),
    );
    // mods the catalog does not know go after the ones it knows
    const known1 = (a: Item, b: Item) => Number(b.found) - Number(a.found);
    const byName = (a: Item, b: Item) => known1(a, b) || a.title.localeCompare(b.title);
    if (sort === "name") out.sort(byName);
    else if (sort === "size") out.sort((a, b) => known1(a, b) || b.size - a.size || byName(a, b));
    else if (sort === "state") out.sort((a, b) => Number(b.state !== "off") - Number(a.state !== "off") || byName(a, b));
    else out.sort((a, b) => a.order - b.order);
    return out;
  }, [items, q, status, kind, hero, sort, clashes, inGroup, t]);

  // the quick buttons take what the list shows: with a filter on, only the mods found
  const toTurnOn = visible.filter((i) => i.state !== "on");
  const toTurnOff = visible.filter((i) => i.state !== "off");
  const switchShown = (list: Item[], enabled: boolean) => onBulkToggle(list.flatMap((i) => (i.own ? [i.own.id] : [])), list.flatMap((i) => (i.group ? [i.group] : [])), enabled);

  // how many mods each tab would show
  const counts: Record<Status, number> = {
    all: items.length,
    on: items.filter((i) => i.state !== "off").length,
    off: items.filter((i) => i.state === "off").length,
    updates: items.filter((i) => !!i.update || !!i.newer).length,
    conflicts: clashes.size,
  };
  const filtered = !!q || status !== "all" || !!kind || !!hero || !!inGroup;
  const total = items.length;
  const totals = useMemo(
    () => ({ count: items.length, enabled: items.filter((i) => i.state !== "off").length, bytes: items.reduce((s, i) => s + i.size, 0) }),
    [items],
  );
  const pickedItems = items.filter((i) => picked.has(i.key));
  const pickedOwn = pickedItems.flatMap((i) => (i.own ? [i.own.id] : []));
  const updOwn = pickedItems.flatMap((i) => (i.own && i.update ? [i.own.id] : []));
  const updForeign = pickedItems.flatMap((i) => (i.group?.id && i.newer ? [{ id: i.group.id, name: i.title }] : []));
  const bulkUpdate = () => {
    onBulkUpdate(updOwn, updForeign);
    setPicked(new Set());
  };
  const bulk = (enabled: boolean) => {
    onBulkToggle(pickedOwn.length ? pickedItems.filter((i) => i.own && (enabled ? i.state !== "on" : i.state !== "off")).map((i) => i.own!.id) : [], pickedItems.filter((i) => i.group && (enabled ? i.state !== "on" : i.state !== "off")).map((i) => i.group!), enabled);
    setPicked(new Set());
  };

  const reset = () => {
    setQuery("");
    setStatus("all");
    setKind("");
    setGroup("");
    setHero("");
  };

  const spinning = useSteadyBusy(checking);
  const rack = useRef<HTMLUListElement>(null);
  const byHand = useRef(false);
  useFlip(rack, visible.map((i) => i.key).join(), byHand);

  const kindOf = last && ["install", "uninstall", "toggle", "profile", "reorder", "update", "foreign", "dmm", "crosshair", "autoexec"].includes(last.kind) ? last.kind : "generic";
  const undoLabel = last
    ? t("library.undo", {
        what: t(`action.${kindOf}`, { name: last.mod_name ?? "" }),
      })
    : null;

  /** One mod as a rack row: the numbered slot plate first (the load order is the point of the page), then what it is. */
  const move = (id: number, to: number) => {
    const ids = own.map((m) => m.id).filter((x) => x !== id);
    ids.splice(to, 0, id);
    setPlaced(ids);
    onReorder(ids);
  };
  // the place in the order can only be seen, and changed by hand, in the whole list sorted by it
  const orderable = sort === "load" && !filtered && own.length > 1;
  const { dragging, handle } = useRowDrag(rack, (key, to) => {
    byHand.current = true;
    move(Number(key.slice(4)), to);
  });
  const clash = clashOf ? items.find((i) => i.key === clashOf && clashes.has(i.key)) : undefined;
  const renderRow = (it: Item) => {
    const m = it.own;
    const g = it.group;
    const toggle = () => (m ? onToggle(m.id, it.state !== "on") : g && onToggleForeign(g, it.state !== "on"));
    const page = m?.remote_id && (m.source ?? "gamebanana") === "gamebanana" ? m.remote_id : g?.id;
    const open = page ? () => onOpen(modOf(page, it.title, m?.version ?? null, known[page])) : null;
    const pic = it.thumb ? <Thumb url={it.thumb} /> : <span className="no-pic" aria-hidden>KAE<br />MODS</span>;
    const locked = busy || gameRunning;
    // only a mod with a page can get updates
    const pin = m ? (m.remote_id ? ownPin(m.id) : null) : g?.id ? foreignPin(g.id) : null;
    const pinned = !!pin && pins.has(pin);
    const pinItem = pin ? [{ label: t(pinned ? "library.unpin" : "library.pin"), onClick: () => setPinned(pin, !pinned) }] : [];
    const names = (m?.files ?? g?.files ?? []).map((f) => f.name);
    const keepItem =
      it.cam?.state === "kept"
        ? [{ label: t("library.allowRepair"), disabled: gameRunning || compat.repairing, onClick: () => void compat.keep(names, false) }]
        : it.cam && it.cam.state !== "stuck"
          ? [{ label: t("library.keepOriginal"), disabled: gameRunning || compat.repairing, onClick: () => void compat.keep(names, true) }]
          : [];
    const file = it.error ? (m?.files[0]?.name ?? g?.files.find((f) => f.error)?.name) : undefined;
    return (
      <li key={it.key} data-flip={it.key} data-own={m ? "" : undefined} className={`rack-row ${dragging === it.key ? "rack-drag" : ""} ${it.state === "off" ? "rack-off" : ""} ${it.error || (it.state !== "off" && (it.cam?.state === "needs" || it.cam?.state === "stuck")) ? "rack-broken" : ""} ${picked.has(it.key) ? "rack-picked" : ""}`}>
        <label className={`rack-pick ${picked.size > 0 ? "rack-pick-shown" : ""}`} title={t("library.select")}>
          <input type="checkbox" checked={picked.has(it.key)} aria-label={`${t("library.select")}: ${it.title}`} onChange={() => pick(it.key)} />
        </label>
        {sort === "load" && (m ? (
          <button
            type="button"
            className="rack-grip"
            disabled={!orderable || locked || m.parked}
            aria-label={t("library.gripLabel", { name: it.title, place: it.order + 1 })}
            title={m.parked ? t("library.parkedHint") : orderable ? t("library.gripHint") : t("library.slotHint")}
            {...handle(it.key)}
            onKeyDown={(e) => {
              const to = e.key === "ArrowUp" ? it.order - 1 : e.key === "ArrowDown" ? it.order + 1 : -1;
              if (to < 0 || to >= own.length) return;
              e.preventDefault();
              move(m.id, to);
            }}
          >
            {it.order + 1}
            {orderable && !m.parked && <Icon name="grip" size={12} />}
          </button>
        ) : <span aria-hidden="true" />)}
        <div className="rack-thumb">
          {open ? (
            <button type="button" className="rack-open" tabIndex={-1} aria-hidden="true" onClick={open}>
              {pic}
            </button>
          ) : (
            pic
          )}
        </div>
        <div className="rack-main">
          <div className="rack-title" title={it.title}>
            {open ? (
              <button type="button" className="rack-name" onClick={open}>
                {it.title}
              </button>
            ) : (
              it.title
            )}
          </div>
          <div className="rack-sub">
            {it.error ? (
              <>
                <span className="slot-error" title={it.error}>{t("library.unreadable")}</span>
                <span>{t(m ? "library.unreadableOwn" : "library.unreadableOther")}</span>
                {file && (
                  <button className="flag flag-link" onClick={() => void call("reveal_addon", { name: file }).catch(() => undefined)}>
                    {t("library.reveal")}
                  </button>
                )}
              </>
            ) : (
              it.sub
            )}
            {it.update && <span className="flag flag-update">{t("library.updateAvailable", { version: it.update.latest_version ? ` ${it.update.latest_version}` : "" })}</span>}
            {it.newer && <span className="flag flag-update">{t("library.newerOnCatalog")}</span>}
            {it.update && m?.remote_id && (
              <button className="flag flag-link" onClick={() => void openExternal(pageOf(m.remote_id!))}>
                {t("library.whatsNew")}
                <Icon name="external" size={12} />
              </button>
            )}
            {m?.parked && <span className="flag" title={t("library.parkedHint")}>{t("library.parked")}</span>}
            {pinned && <span className="flag" title={t("library.pinnedHint")}>{t("library.pinned")}</span>}
            {clashes.has(it.key) && (
              <button className="flag flag-link flag-clash" onClick={() => setClashOf(it.key)}>
                {t(clashes.get(it.key)!.some((c) => !c.wins) ? "conflict.flagLoses" : "conflict.flagWins")}
              </button>
            )}
            {it.cam && <span className={`flag flag-cam-${it.cam.state}`} title={t(`library.cam_${it.cam.state}_text`)}>{t(`library.cam_${it.cam.state}`)}</span>}
          </div>
        </div>
        <div className="rack-tags">{it.error ? null : it.content ? <Tags content={it.content} skipHero={!it.thumb && !!it.hero && !!g && !g.id} /> : <span className="rack-sub">{t("library.noContent")}</span>}</div>
        <div className="rack-actions">
          {m && it.update && (
            <button className="btn btn-sm" disabled={busy} onClick={() => onUpdate(m.id)}>
              {t("library.update")}
            </button>
          )}
          {g?.id && it.newer && (
            <button className="btn btn-sm" disabled={busy || gameRunning} onClick={() => onUpdateForeign(g.id!, it.title)}>
              {t("library.update")}
            </button>
          )}
          {(m || g) && (
            <span className="rack-quick">
              {m?.remote_id && (m.source ?? "gamebanana") === "gamebanana" && (
                <button type="button" className="btn btn-sm" disabled={busy || gameRunning} title={t("library.versions")} onClick={() => onVersions(m.id, m.name)}>
                  {t("library.version")}
                </button>
              )}
              {pin && (
                <button type="button" className="btn-icon rack-toggle" aria-pressed={pinned} aria-label={`${pinItem[0].label}: ${it.title}`} title={pinItem[0].label} disabled={busy} onClick={pinItem[0].onClick}>
                  <Icon name="pin" size={16} />
                </button>
              )}
              {keepItem.map((k) => (
                <button key={k.label} type="button" className="btn-icon rack-toggle" aria-pressed={it.cam?.state === "kept"} aria-label={`${k.label}: ${it.title}`} title={k.label} disabled={busy || k.disabled} onClick={k.onClick}>
                  <Icon name="lock" size={16} />
                </button>
              ))}
              {m && (
                <button type="button" className="btn-icon" disabled={busy} aria-label={`${t("library.remove")}: ${m.name}`} title={t("library.remove")} onClick={() => onRemove(m.id)}>
                  <Icon name="trash" size={16} />
                </button>
              )}
            </span>
          )}
          <StateMark state={it.state} label={it.title} hint={it.state === "on" ? t("home.disable") : t("home.enable")} disabled={busy || !!it.error} onClick={toggle} />
        </div>
      </li>
    );
  };

  return (
    <section className="view">
      <header className="view-head">
        <div className="view-title-row">
          <h1 className="view-title">{t("library.title")}</h1>
          <div className="head-actions">
            {/* every way to get a mod in, behind one button */}
            <MoreMenu
              label={t("library.add")}
              className="btn btn-primary"
              disabled={busy}
              items={[
                { label: t("library.toCatalog"), onClick: onGoCatalog },
                { label: t("library.fromFile"), disabled: !gameFound, onClick: onInstallFile },
                { label: t("dmm.button"), disabled: !gameFound, onClick: onImportDmm },
              ]}
            >
              <Icon name="plus" size={16} />
              {t("library.add")}
            </MoreMenu>
            {total > 0 && (
              <MoreMenu
                label={spinning ? t("library.checking") : t("library.more")}
                items={[
                  { label: t("library.checkMods"), disabled: busy || spinning, onClick: onCheck },
                  { label: t(filtered ? "library.onFound" : "library.onAll"), disabled: busy || !gameFound || toTurnOn.length === 0, onClick: () => switchShown(toTurnOn, true) },
                  { label: t(filtered ? "library.offFound" : "library.offAll"), disabled: busy || !gameFound || toTurnOff.length === 0, onClick: () => switchShown(toTurnOff, false) },
                  { label: t("library.pickAll"), disabled: visible.length === 0, onClick: () => setPicked(new Set(visible.map((i) => i.key))) },
                ]}
              >
                <Icon name={spinning ? "spin" : "more"} size={16} />
              </MoreMenu>
            )}
          </div>
        </div>
        <div className="lib-sub">
          {total > 0 && <p className="view-sub">{t("library.totals", { count: totals.count, enabled: totals.enabled, size: formatBytes(totals.bytes) })}</p>}
          {undoLabel && (
            <button className="btn btn-sm btn-ghost" disabled={busy} onClick={onUndo} title={undoLabel} aria-label={undoLabel}>
              <Icon name="undo" size={14} />
              <span className="undo-what">{t(`undo.${kindOf}`)}</span>
            </button>
          )}
        </div>
        {report && !checking && (report.failed > 0 || report.offline) && (
          <p className="note">
            {report.failed > 0 && t("library.checkFailed", { count: report.failed })} {report.offline && t("library.checkOffline")}
          </p>
        )}
        {compat.error && <p className="form-error">{compat.error}</p>}
        {compat.done && (repairTitle(t, compat.done) || compat.done.skipped.length > 0) && (
          <div className="notice ok-notice" role="status">
            {repairTitle(t, compat.done) && <b>{repairTitle(t, compat.done)}</b>}
            {compat.done.skipped.map(([m, why]) => (
              <span key={m}>
                {m}: {why}
              </span>
            ))}
            {repairTitle(t, compat.done) && <span>{t("library.camRestart")}</span>}
          </div>
        )}
        {gameRunning && (
          <div className="notice" role="status">
            <b>{t("library.runningTitle")}</b>
            <span>{t("library.runningText")}</span>
          </div>
        )}
        <Attention info={attention} />
      </header>

      {mods && total === 0 && (
        <EmptyState art="library" title={t("library.emptyTitle")} text={t("library.empty")}>
          <button className="btn btn-primary" onClick={onGoCatalog}>
            {t("library.toCatalog")}
          </button>
          <button className="btn" disabled={busy || !gameFound} onClick={onImportDmm}>
            {t("dmm.button")}
          </button>
        </EmptyState>
      )}

      {total > 0 && (
        <div className="filterbar lib-bar bar-row">
          <SearchField value={query} label={t("library.search")} onChange={setQuery} />
          <div className="lib-filters" role="group" aria-label={t("library.filters")}>
            <div className="seg" role="radiogroup" aria-label={t("library.status")}>
              {(["all", "on", "off", "updates", ...(clashes.size > 0 ? ["conflicts"] : [])] as Status[]).map((s) => (
                <button key={s} type="button" role="radio" aria-checked={status === s} className={`seg-btn ${status === s ? "seg-on" : ""}`} onClick={() => setStatus(s)}>
                  {t(`library.status_${s}`)}
                  {s !== "all" && counts[s] > 0 && <span className="seg-count">{counts[s]}</span>}
                </button>
              ))}
            </div>
            <button type="button" className="btn btn-sm filters-btn" aria-expanded={tune} onClick={() => setTune(!tune)}>
              <Icon name="sliders" size={16} />
              {t("library.filters")}
              {(!!hero || !!kind) && <span className="seg-count">{Number(!!hero) + Number(!!kind)}</span>}
            </button>
          </div>
          {myGroups.length > 0 && (
          <div className="lib-groups" role="group" aria-label={t("library.groups")}>
            <button type="button" className="chip" aria-pressed={!inGroup} onClick={() => setGroup("")}>
              {t("library.groupAll")}
            </button>
          {myGroups.map((g) => (
              <button key={g.name} type="button" className="chip" aria-pressed={group === g.name} onClick={() => setGroup(group === g.name ? "" : g.name)}>
                {g.name}
                <span className="seg-count">{items.filter((i) => g.keys.includes(i.key)).length}</span>
              </button>
            ))}
            {inGroup && (
              <button type="button" className="btn btn-sm btn-quiet" onClick={() => (dropGroup(inGroup.name), setGroup(""))}>
                {t("library.groupDelete")}
              </button>
          )}
          </div>
          )}
        </div>
      )}
      {total > 0 && (
        <Fold open={tune}>
          <div className="filters-row">
            <div className="filter-field">
              <small>{t("library.filterHero")}</small>
              <Select className="select-filter" label={t("library.filterHero")} value={hero} onChange={setHero} options={[{ value: "", label: t("library.allHeroes") }, ...heroes.map((h) => ({ value: h, label: h, icon: portrait(h) }))]} />
            </div>
            <div className="filter-field">
              <small>{t("library.filterKind")}</small>
              <Select className="select-filter" label={t("library.filterKind")} value={kind} onChange={setKind} options={[{ value: "", label: t("library.allKinds") }, ...kinds.map((k) => ({ value: k, label: t(`kind.${k}`) }))]} />
            </div>
            <div className="filter-field">
              <small>{t("library.sort")}</small>
              <Select className="select-filter select-sort" label={t("library.sort")} value={sort} onChange={(v) => setSort(v as Sort)} options={(["load", "name", "size", "state"] as const).map((v) => ({ value: v, label: t(`library.sort_${v}`) }))} />
            </div>
            <button className="btn-icon lib-reset" disabled={!filtered} aria-label={t("library.resetFilters")} title={t("library.resetFilters")} onClick={reset}>
            <Icon name="undo" size={16} />
          </button>
          </div>
        </Fold>
      )}

      {total > 0 && visible.length === 0 && (
        <EmptyState art="search" title={t("library.noMatchTitle")} text={t("library.noMatch")}>
          <button className="btn btn-primary" onClick={reset}>
            {t("library.resetFilters")}
          </button>
        </EmptyState>
      )}

      {/* a file can be dropped anywhere in the window; the block says so */}
      {total > 0 && (
        <button type="button" className="lib-drop" disabled={busy || !gameFound} onClick={onInstallFile}>
          <Icon name="file" size={18} />
          <span>
            <b>{t("library.dropBoxTitle")}</b>
            <small>{t("library.dropBoxText")}</small>
          </span>
        </button>
      )}

      {visible.length > 0 && <ul className={`rack ${sort === "load" ? "rack-ordered" : ""}`} ref={rack} data-flip-list>
          {visible.map(renderRow)}
        </ul>}

      {groups.length > 0 && <p className="note lib-foot">{t("library.foreignWarn")}</p>}

      {picked.size > 0 && (
        <div className="bulkbar" role="region" aria-label={t("library.bulk")}>
          <button className="btn-icon" aria-label={t("library.pickNone")} title={t("library.pickNone")} onClick={() => (setPicked(new Set()), setGrouping(false))}>
            <Icon name="close" size={16} />
          </button>
          <span className="bulk-count">{t("library.picked", { count: picked.size })}</span>
          {picked.size < visible.length && (
            <button className="btn btn-sm btn-quiet" onClick={() => setPicked(new Set(visible.map((i) => i.key)))}>
              {t("library.pickAllN", { count: visible.length })}
            </button>
          )}
          <div className="bulk-actions">
            {grouping ? (
              <form
                className="bulk-group"
                onSubmit={(e) => {
                  e.preventDefault();
                  addToGroup(newGroup, [...picked]);
                  setNewGroup("");
                  setGrouping(false);
                  setPicked(new Set());
                }}
              >
                <input autoFocus value={newGroup} maxLength={32} placeholder={t("library.groupName")} aria-label={t("library.groupName")} onChange={(e) => setNewGroup(e.target.value)} />
                <button className="btn btn-sm" type="submit" disabled={!newGroup.trim()}>
                  {t("library.groupCreate")}
                </button>
              </form>
            ) : (
              <MoreMenu
                label={t("library.group")}
                className="btn btn-sm"
                items={[
                  ...myGroups.map((g) => ({ label: t("library.groupInto", { name: g.name }), onClick: () => (addToGroup(g.name, [...picked]), setPicked(new Set())) })),
                  { label: t("library.groupNew"), onClick: () => setGrouping(true) },
                  ...(inGroup ? [{ label: t("library.groupTake"), onClick: () => (takeFromGroup(inGroup.name, [...picked]), setPicked(new Set())) }] : []),
                ]}
              >
                {t("library.group")}
                <Icon name="down" size={14} />
              </MoreMenu>
            )}
            <div className="seg bulk-switch" role="group" aria-label={t("library.status")}>
              <button type="button" className="seg-btn" disabled={busy} onClick={() => bulk(true)}>
                {t("library.bulkEnable")}
              </button>
              <button type="button" className="seg-btn" disabled={busy} onClick={() => bulk(false)}>
                {t("library.bulkDisable")}
              </button>
            </div>
            {updOwn.length + updForeign.length > 0 && (
              <button className="btn btn-sm btn-primary" disabled={busy || gameRunning} onClick={bulkUpdate}>
                <Icon name="refresh" size={14} />
                {t("library.bulkUpdate", { count: updOwn.length + updForeign.length })}
              </button>
            )}
            <button className="btn-icon bulk-trash" disabled={busy || pickedOwn.length === 0} onClick={() => onBulkRemove(pickedOwn, pickedItems.length - pickedOwn.length)} aria-label={t("library.bulkRemove")} title={pickedOwn.length === 0 ? t("library.bulkRemoveNone") : t("library.bulkRemove")}>
              <Icon name="trash" size={16} />
            </button>
          </div>
        </div>
      )}
      <Leave top>
        {clash && (
          <ConflictDialog
            name={clash.title}
            list={clashes.get(clash.key)!}
            locked={busy || gameRunning}
            picture={(key) => {
              const url = items.find((i) => i.key === (key ?? clash.key))?.thumb;
              return url ? <Thumb url={url} /> : <span className="no-pic" aria-hidden>KAE<br />MODS</span>;
            }}
            lockedText={gameRunning ? t("library.runningTitle") : undefined}
            canPlace={(other) => !!clash.own && !!items.find((i) => i.key === other)?.own}
            onPrefer={(w, l) => {
              const winner = items.find((i) => i.key === (w ?? clash.key))?.own;
              const loser = items.find((i) => i.key === (l ?? clash.key));
              if (winner && loser?.own) move(winner.id, loser.order);
            }}
            onDisable={(key) => {
              const it = items.find((i) => i.key === (key ?? clash.key));
              if (it?.own) onToggle(it.own.id, false);
              else if (it?.group) onToggleForeign(it.group, false);
            }}
            onClose={() => setClashOf(null)}
          />
        )}
      </Leave>
    </section>
  );
}
