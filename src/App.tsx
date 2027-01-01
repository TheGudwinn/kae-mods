import MomentsPage from "./features/moments/MomentsPage";
import CrosshairPage from "./features/crosshair/CrosshairPage";
import DmmImport, { type DmmChoice, type DmmPreview } from "./features/library/DmmImport";
import VersionDialog from "./features/library/VersionDialog";
import { saveCrosshairs } from "./lib/crosshair";
import { addFavIds } from "./lib/favs";
import { skinsByHero, type Skin } from "./lib/heroSkins";
import { useNsfwAttribute } from "./lib/nsfw";
import { drawSkins, randomSkins } from "./lib/randomskins";
import { Fragment, lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { groupState, groupTitle, groupForeign, newerOnCatalog, useForeignMods, type ForeignGroup } from "./lib/foreign";
import {
  call,
  isTauri,
  type ApplyResult,
  type ImportedBuild, type ModVersion, type Profile,
  type AddonContent,
  type Finding,
  type ForeignAddon,
  type GamePrefs,
  type GameInstall,
  type InstallResult,
  type InstalledMod,
  type ModDetails,
  type ModFile,
  type LastAction,
  type Mod,
  type ProgressEvent,
  type QueueRow,
  type UpdateInfo,
  type UpdateReport,
} from "./lib/api";
import { skipUpdate, withoutSkipped } from "./lib/skipped";
import MoreMenu from "./components/MoreMenu";
import { usePins, withoutPinned } from "./lib/pins";
import { formatBytes, humanizeError, isInstallable } from "./lib/format";
import { autoFix, camStateOf, isFixable, shortName, useCompat, type AutoFix } from "./lib/compat";
import { baseName, isModFile, isPicture, useFileDrop } from "./lib/drop";
import { findSuspects, readParked, readyToReturn, usePatchAcked, writeParked } from "./lib/patch";
import type { AttentionInfo } from "./components/Attention";
import Activity, { type ActivityState } from "./components/Activity";
import ErrorBoundary from "./components/ErrorBoundary";
import Feedback from "./components/Feedback";
import TooltipLayer from "./components/TooltipLayer";
import UpdateBanner from "./components/UpdateBanner";
import WindowControls from "./components/WindowControls";
import Icon from "./components/Icons";
import Select from "./components/Select";
import Confirm, { type ConfirmState } from "./components/Confirm";
import History, { type HistoryItem } from "./components/History";
import SetupNav, { SECTIONS, type Section, type SetupPage } from "./features/settings/SetupNav";
import OwnFiles from "./features/city/OwnFiles";
import { fetchBroken, shareHealth, tellBroken } from "./lib/health";
import MovePc from "./features/settings/MovePc";
import HeavyMods from "./features/performance/HeavyMods";
import Compare from "./features/store/Compare";
import TopFriends from "./features/squad/TopFriends";
import DownloadsPop from "./features/downloads/DownloadsPop";
import { setAppearance, useAppearance, useEffectiveWallpaper, useWallpaper, wallVideo } from "./lib/appearance";
import Home from "./features/home/Home";
import { squadLink } from "./features/community/link";
import gameMark from "./assets/deadlock/mark.webp";
import Catalog from "./features/store/Catalog";
import ModDrawer from "./features/store/ModDrawer";
import Library from "./features/library/Library";
import { useLibrarySync } from "./features/account/account";
import TopAccount from "./features/account/TopAccount";
import LinkInstall from "./features/community/LinkInstall";
import SquadGate, { squadNews, type News } from "./features/squad/SquadGate";
import { tellSquad, useSquadPlays } from "./features/squad/useSquadPlays";
import { useRoulette } from "./features/squad/roulette";
import { snapshots, takeSnapshot } from "./lib/snapshots";
import { openSquad, teamMode, useMail } from "./features/squad/squad";
import RailFriends, { useInvites } from "./features/squad/RailFriends";
import HomeFriends from "./features/squad/HomeFriends";
import Community, { type PublishRequest } from "./features/community/Community";
import Profiles from "./features/profiles/Profiles";
import Collections from "./features/profiles/Collections";
import { launchLabels, useLaunch, type LooseLaunch } from "./lib/launch";
import Settings from "./features/settings/Settings";
import Downloads from "./features/downloads/Downloads";
import Performance from "./features/performance/Performance";
import Fixes from "./features/fixes/Fixes";
import Stats from "./features/stats/Stats";
import { useBackground } from "./lib/background";
import { usePresence } from "./lib/presence";
import Leave from "./components/Leave";
import Dialog from "./components/Dialog";
import { HAS_MINECRAFT } from "./lib/edition";
import { PARTNER_URL } from "./lib/partner";
import { openExternal } from "./lib/open";
import { pageOf } from "./lib/openmod";
import partnerLogo from "./assets/partner/sleepnews.png";
import { crossfade } from "./lib/motion";
import { over, useBisect } from "./lib/bisect";
import { buildDiff, drifted } from "./lib/drift";
import Minecraft, { type McPage } from "./features/minecraft/Minecraft";
const Album = lazy(() => import("./features/album/Album"));
const City = lazy(() => import("./features/city/City"));
const Creeps = lazy(() => import("./features/creeps/Creeps"));
const Skins = lazy(() => import("./features/skins/Skins")); // pulls in the 3D engine, so it loads on first visit

type GameId = "deadlock" | "minecraft";
type View = "home" | "catalog" | "library" | "profiles" | "community" | "downloads" | "performance" | "fixes" | "skins" | "album" | "city" | "creeps" | "stats" | "crosshair" | "moments" | "settings" | "friends";

export default function App() {
  const { t } = useTranslation();
  const look = useAppearance();
  const wallpaper = useEffectiveWallpaper();
  const ownWallpaper = useWallpaper();
  // a local build the player asked to publish (or to update in the catalog)
  const [publish, setPublish] = useState<PublishRequest | null>(null);
  const [view, setViewRaw] = useState<View>("home");
  const [gameId, setGameId] = useState<GameId>(() => {
    try {
      return HAS_MINECRAFT && localStorage.getItem("kae.game") === "minecraft" ? "minecraft" : "deadlock";
    } catch {
      return "deadlock";
    }
  });
  const [mcPage, setMcPage] = useState<McPage>("instances");
  usePresence(gameId === "minecraft" ? "Minecraft" : "Deadlock", gameId === "minecraft" ? t(`presence.mc.${mcPage}`) : t(`presence.view.${view}`), (n) => t("presence.playing", { name: n }));
  const chooseGame = (g: GameId) => {
    setGameId(g);
    try {
      localStorage.setItem("kae.game", g);
    } catch {
      /* the choice is just forgotten */
    }
  };
  const viewRef = useRef(view);
  viewRef.current = view;
  // Page changes cross-fade through the browser's View Transitions when it has them.
  // settings that are typed but not saved: ask before leaving them
  const unsaved = useRef(false);
  const onSettingsDirty = useCallback((d: boolean) => {
    unsaved.current = d;
  }, []);
  const guardUnsaved = useCallback(
    (go: () => void) => {
      if (!unsaved.current) return go();
      setConfirm({
        title: t("settings.leaveTitle"),
        text: t("settings.leaveText"),
        confirm: t("settings.leaveYes"),
        danger: true,
        onConfirm: () => {
          unsaved.current = false;
          go();
        },
      });
    },
    [t],
  );
  const showView = useCallback((v: View) => {
    crossfade(() => setViewRaw(v));
  }, []);
  const setView = useCallback(
    (v: View) => {
      if (v !== viewRef.current) guardUnsaved(() => showView(v));
    },
    [guardUnsaved, showView],
  );
  // the first start opens the panel with its labels; the player's own choice is never touched
  useEffect(() => {
    // the first start opens the wide sidebar, so that the pages are named
    try {
      if (!localStorage.getItem("kae.welcome") && !localStorage.getItem("kea.appearance")) setAppearance({ rail: "open" });
      localStorage.setItem("kae.welcome", "1");
    } catch {
      /* storage can be unavailable */
    }
  }, []);
  useNsfwAttribute();
  // the side buttons of the mouse walk back and forward through the pages
  const walk = useRef<{ back: View[]; ahead: View[]; at: View; jump: boolean }>({ back: [], ahead: [], at: view, jump: false });
  useEffect(() => {
    const w = walk.current;
    if (view === w.at) return;
    if (!w.jump) (w.back.push(w.at), (w.ahead = []));
    w.jump = false;
    w.at = view;
  }, [view]);
  useEffect(() => {
    const side = (e: MouseEvent) => e.button === 3 || e.button === 4;
    // the web view must not take these as its own "back"
    const hold = (e: MouseEvent) => side(e) && e.preventDefault();
    const go = (e: MouseEvent) => {
      if (!side(e)) return;
      e.preventDefault();
      if (document.querySelector('[aria-modal="true"]')) {
        // "back" closes the window on top, as Esc does
        if (e.button === 3) document.activeElement?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
        return;
      }
      const w = walk.current;
      const [from, to] = e.button === 3 ? [w.back, w.ahead] : [w.ahead, w.back];
      const next = from.pop();
      if (!next) return;
      to.push(w.at);
      w.jump = true;
      setView(next);
    };
    window.addEventListener("mousedown", hold);
    window.addEventListener("mouseup", go);
    return () => {
      window.removeEventListener("mousedown", hold);
      window.removeEventListener("mouseup", go);
    };
  }, [setView]);
  const railRef = useRef<HTMLElement>(null);
  const [ind, setInd] = useState<{ y: number; h: number } | null>(null);
  const [indReady, setIndReady] = useState(false);
  const [search, setSearch] = useState({ text: "", n: 0 });
  const [preset, setPreset] = useState<{ category: number | null; sub: number | null; n: number } | undefined>(undefined);
  const [game, setGame] = useState<GameInstall | null | undefined>(undefined);
  const [installed, setInstalled] = useState<InstalledMod[] | null>(null);
  const [foreign, setForeign] = useState<ForeignAddon[]>([]);
  const [contents, setContents] = useState<AddonContent[]>([]);
  const ownRemoteIds = useMemo(() => (installed ?? []).map((m) => m.remote_id).filter((id): id is string => !!id), [installed]);
  const { groups, known } = useForeignMods(foreign, ownRemoteIds);
  const groupsRef = useRef(groups);
  groupsRef.current = groups;
  const [launching, setLaunching] = useState(false);
  const [friendsNews, setFriendsNews] = useState<News | null>(null);
  const [last, setLast] = useState<LastAction | null>(null);
  const [profiles, setProfiles] = useState<Profile[] | null>(null);
  const [open, setOpen] = useState<Mod | null>(null);
  const [busy, setBusy] = useState(false);
  const [activity, setActivity] = useState<ActivityState | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [maximized, setMaximized] = useState(false);
  // the first start shows what the manager is; it never comes back once closed
  const [feedbackOpen, setFeedbackOpen] = useState(false);
  const [section, setSection] = useState<Section>("general");
  const [queue, setQueue] = useState<QueueRow[]>([]);
  // bumped when an update ends, so the history on the downloads page is read again
  const [historyKey, setHistoryKey] = useState(0);
  const prevStates = useRef<Map<number, string>>(new Map());
  const compat = useCompat();
  const [fullReport, setModReport] = useState<UpdateReport | null>(null);
  const pins = usePins();
  const modReport = useMemo(() => fullReport && withoutPinned(fullReport, pins), [fullReport, pins]);
  const [checkingMods, setCheckingMods] = useState(false);
  const autoChecked = useRef(false);
  const [updatePct, setUpdatePct] = useState<number | null>(null);
  /** The player hid the curtain while the new version is being installed. */
  const [updateHidden, setUpdateHidden] = useState(false);
  // version being installed on its own: shown as a progress toast, the banner is hidden when the rail is narrow
  const [installing, setInstalling] = useState<string | null>(null);
  const [running, setRunning] = useState(false);
  // something changed in the mods since the game was last started
  const [pending, setPending] = useState(false);
  const [confirm, setConfirm] = useState<ConfirmState | null>(null);
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const [unread, setUnread] = useState(0);
  const [launched, setLaunched] = useState(() => {
    try {
      return localStorage.getItem("guddion.launched") === "1";
    } catch {
      return false;
    }
  });
  const [onboardHidden, setOnboardHidden] = useState(() => {
    try {
      return localStorage.getItem("guddion.onboarding.hidden") === "1";
    } catch {
      return false;
    }
  });
  const hideOnboarding = () => {
    setOnboardHidden(true);
    try {
      localStorage.setItem("guddion.onboarding.hidden", "1");
    } catch {
      /* the hint just comes back next time */
    }
  };
  const markChanged = useCallback(() => setPending(true), []);

  // Is the game running? Asked every few seconds, less often while the window is not in use
  // (the game is likely in front of it) and at once when it is back; changes made meanwhile apply on the next start.
  useEffect(() => {
    if (!isTauri) return;
    let alive = true;
    let last = 0;
    const poll = () => {
      last = Date.now();
      void call<boolean>("game_running").then((r) => alive && setRunning(r), () => {});
    };
    poll();
    const id = setInterval(() => (document.hasFocus() || Date.now() - last >= 11_000) && poll(), 4000);
    window.addEventListener("focus", poll);
    return () => {
      alive = false;
      clearInterval(id);
      window.removeEventListener("focus", poll);
    };
  }, []);
  const wasRunning = useRef(false);
  useEffect(() => {
    // a fresh start picks up every change made before it
    if (running && !wasRunning.current) setPending(false);
    wasRunning.current = running;
  }, [running]);

  // Toasts vanish; the bell keeps the last ones.
  const historyId = useRef(0);
  useEffect(() => {
    if (!activity || activity.kind === "progress" || (activity.kind === "ok" && activity.quiet)) return;
    const item: HistoryItem = { id: ++historyId.current, at: Date.now(), kind: activity.kind, text: activity.text, sub: activity.kind === "ok" ? activity.sub : undefined };
    setHistory((h) => [...h.slice(-29), item]);
    setUnread((n) => n + 1);
  }, [activity]);

  const [loaded, setLoaded] = useState(false);
  // the first-steps card is for a newcomer: a library that already has mods at start never sees it
  const newcomerChecked = useRef(false);
  useEffect(() => {
    if (!loaded || installed === null || newcomerChecked.current) return;
    newcomerChecked.current = true;
    if (installed.length + foreign.length > 0) hideOnboarding();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once, when the library is first read
  }, [loaded, installed, foreign]);
  const refresh = useCallback(async () => {
    // Each list is shown as soon as it is read: the database behind some of them starts on first use,
    // and the folder scan must not wait for it.
    await Promise.all([
      call<InstalledMod[]>("list_installed").catch(() => null).then(setInstalled),
      call<ForeignAddon[]>("list_foreign_addons").catch(() => []).then(setForeign),
      call<AddonContent[]>("describe_installed").catch(() => []).then(setContents),
      call<LastAction | null>("last_action").catch(() => null).then(setLast),
      call<Profile[]>("list_profiles").catch(() => null).then(setProfiles),
    ]);
    setLoaded(true);
  }, []);

  // installed, but gameinfo.gi is gone: Steam can put it back
  const [filesMissing, setFilesMissing] = useState(false);
  const detectGame = useCallback(
    () =>
      call<GameInstall | null>("detect_game").then(
        (g) => {
          setGame(g);
          setFilesMissing(false);
        },
        (e) => {
          setGame(null);
          setFilesMissing(String(e).includes("game_files_missing"));
        },
      ),
    [],
  );
  useEffect(() => {
    if (!filesMissing) return;
    // Steam is bringing the file back: look again until it is there, then reread the mods
    const timer = window.setInterval(() => void detectGame().then(refresh), 4000);
    return () => window.clearInterval(timer);
  }, [filesMissing, detectGame]);

  useEffect(() => {
    void detectGame();
    void refresh();
  }, [detectGame, refresh]);

  // Will the game load the mods? A game patch can reset gameinfo.gi. Asked at start, when the window comes back
  // to the front (Steam patches the game meanwhile), after the game closes and after every change in the library.
  const [blocked, setBlocked] = useState<Finding | null>(null);
  /** The kind of trouble whose notice the player closed; "Play" still warns about it. */
  const [blockedHidden, setBlockedHidden] = useState("");
  /** The builds page should open with the "new build" window. */
  const [newBuild, setNewBuild] = useState(false);
  const onNewStarted = useCallback(() => setNewBuild(false), []);
  /** The player asked for the app update that was only a badge. */
  const [curtainAsked, setCurtainAsked] = useState(false);
  const checkBlocked = useCallback(async () => {
    const f = game ? await call<Finding | null>("mods_blocked").catch(() => null) : null;
    setBlocked(f ?? null);
    return f ?? null;
  }, [game]);
  useEffect(() => {
    void checkBlocked();
    const onFocus = () => void checkBlocked();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [checkBlocked, installed, foreign, running]);

  // Startup check: silent on failure (offline, blocked GitHub, no source configured).
  useEffect(() => {
    void (async () => {
      try {
        const s = await call<{ check_updates: boolean }>("get_settings");
        if (!s.check_updates) return;
        const info = await call<UpdateInfo | null>("check_update");
        setUpdate(info);
        // installed right away: at startup there is no work to interrupt. A dev build never replaces itself.
        if (!info || import.meta.env.DEV) return;
        if (await call<boolean>("is_installed")) void installUpdate(info.version);
        else setActivity({ kind: "ok", text: t("update.available", { version: info.version }), sub: t("update.portable") });
      } catch {
        /* the settings screen has a manual check that reports errors */
      }
    })();
  }, []);

  const checkUpdate = async () => {
    const info = await call<UpdateInfo | null>("check_update");
    setUpdate(info);
    return info;
  };

  async function installUpdate(version?: string) {
    setUpdatePct(-1);
    setUpdateHidden(false);
    if (version) setInstalling(version);
    const unlisten = isTauri
      ? await listen<{ downloaded: number; total: number | null }>("update-progress", (ev) => {
          const { downloaded, total } = ev.payload;
          setUpdatePct(total ? Math.min(100, Math.round((downloaded / total) * 100)) : -1);
        })
      : () => {};
    try {
      await call("install_update"); // the app restarts on success
    } catch (e) {
      setActivity({ kind: "error", text: humanizeError(t, e) });
      setUpdatePct(null);
      setInstalling(null);
    } finally {
      unlisten();
    }
  }

  const checkMods = useCallback(async (manual: boolean) => {
    setCheckingMods(true);
    try {
      const r = withoutSkipped(await call<UpdateReport>("check_mod_updates"));
      setModReport(r);
      if (manual && r.updates.length === 0) setActivity({ kind: "ok", text: t("library.upToDate", { count: r.checked }), quiet: true });
      return r;
    } catch (e) {
      if (manual) setActivity({ kind: "error", text: humanizeError(t, e) });
      return null;
    } finally {
      setCheckingMods(false);
    }
  }, [t]);

  // Once per launch, as soon as we know there is something installed.
  useEffect(() => {
    if (installed && installed.length > 0 && !autoChecked.current) {
      autoChecked.current = true;
      void checkMods(false);
    }
  }, [installed, checkMods]);

  useBackground({
    installed,
    busy: busy || running,
    check: async () => {
      const r = await checkMods(false);
      return r && withoutPinned(r, pins);
    },
    onUpdated: (names) => {
      setActivity({ kind: "ok", text: t("library.bulkUpdated", { count: names.length }), sub: names.join(", ") });
      void refresh().then(() => checkMods(false));
      setHistoryKey((k) => k + 1);
    },
    onReturned: () => {
      setActivity({ kind: "ok", text: t("background.returned"), sub: t("background.returnedSub") });
      void checkBlocked();
      void refresh();
      setHistoryKey((k) => k + 1);
    },
  });

  // the site learns what is installed, when the player is signed in there
  useLibrarySync(game ? installed : null, foreign, modReport);

  /** The mod page offers several files (or a new one that may be just a variant): the person picks. `modId` is set for this manager's mods. */
  const [versionsOf, setVersionsOf] = useState<{ id: number; name: string } | null>(null);
  const [pick, setPick] = useState<{ remoteId: string; modId?: number; name: string; files: ModFile[] } | null>(null);

  async function updateForeign(remoteId: string, name: string, fileId?: string) {
    setPick(null);
    if (!fileId) {
      const details = await run(() => call<ModDetails>("mod_details", { id: remoteId }));
      if (!details) return;
      const files = details.files.filter((f) => /\.(zip|7z|rar|vpk)$/i.test(f.name));
      if (files.length === 0) {
        setActivity({ kind: "error", text: t("library.noUpdateFile") });
        return;
      }
      if (files.length > 1) {
        setPick({ remoteId, name, files });
        return;
      }
    }
    setActivity({ kind: "progress", text: t("activity.downloading", { name }), pct: null });
    const unlisten = isTauri
      ? await listen<ProgressEvent>("install-progress", (ev) => {
          const p = ev.payload;
          if (p.stage === "install") setActivity({ kind: "progress", text: t("activity.installing", { name }), pct: null });
          else setActivity({ kind: "progress", text: t("activity.downloading", { name }), pct: p.total ? Math.round((p.downloaded / p.total) * 100) : null });
        })
      : () => {};
    const res = await run(() => call<InstallResult>("update_foreign", { remoteId, fileId: fileId ?? null, name }));
    unlisten();
    setHistoryKey((k) => k + 1);
    if (res) {
      setActivity({ kind: "ok", text: t("library.updated", { name: res.name }), sub: res.overlaps.length > 0 ? t("activity.overlaps", { count: new Set(res.overlaps.map((o) => o.with_addon)).size }) : undefined });
      markChanged();
    } else {
      setActivity((a) => (a?.kind === "progress" ? null : a));
    }
  }

  /** Updates every selected mod that has an update, one after another; a mod that needs a choice of file is left for a single update. */
  async function bulkUpdate(ownIds: number[], foreignMods: { id: string; name: string }[]) {
    const total = ownIds.length + foreignMods.length;
    let done = 0;
    const failed: string[] = [];
    const needChoice: string[] = [];
    const updated: number[] = [];
    const say = (name: string) => setActivity({ kind: "progress", text: t("library.bulkUpdating", { name, n: done + failed.length + needChoice.length + 1, total }), pct: null });
    setBusy(true);
    try {
      for (const id of ownIds) {
        const name = installed?.find((m) => m.id === id)?.name ?? "";
        say(name);
        try {
          await call("update_mod", { id });
          done++;
          updated.push(id);
        } catch (e) {
          (String(e).includes("choose_file") ? needChoice : failed).push(name);
        }
      }
      for (const m of foreignMods) {
        say(m.name);
        try {
          const details = await call<ModDetails>("mod_details", { id: m.id });
          if (details.files.filter((f) => /\.(zip|7z|rar|vpk)$/i.test(f.name)).length !== 1) {
            needChoice.push(m.name);
            continue;
          }
          await call("update_foreign", { remoteId: m.id, fileId: null, name: m.name });
          done++;
        } catch {
          failed.push(m.name);
        }
      }
    } finally {
      setBusy(false);
      void refresh();
    }
    setHistoryKey((k) => k + 1);
    const sub = [needChoice.length > 0 && t("library.bulkUpdateChoice", { list: needChoice.join(", ") }), failed.length > 0 && t("library.bulkUpdateFailed", { list: failed.join(", ") })].filter(Boolean).join(" ");
    setActivity({ kind: done > 0 ? "ok" : "error", text: t("library.bulkUpdated", { count: done }), sub: sub || undefined });
    setModReport((r) => (r ? { ...r, updates: r.updates.filter((u) => !updated.includes(u.mod_id)) } : r));
    markChanged();
  }

  async function updateMod(id: number, fileId?: string) {
    setPick(null);
    const name = installed?.find((m) => m.id === id)?.name ?? "";
    const offer = modReport?.updates.find((u) => u.mod_id === id);
    if (!fileId && offer && offer.choices.length > 0) {
      setPick({ remoteId: "", modId: id, name, files: offer.choices });
      return;
    }
    const res = await withProgress(name, () => call<InstallResult>("update_mod", { id, fileId: fileId ?? null }));
    if (res) {
      setActivity({ kind: "ok", text: t("library.updated", { name: res.name }), sub: overlapNote(res) });
      setModReport((r) => (r ? { ...r, updates: r.updates.filter((u) => u.mod_id !== id) } : r));
      markChanged();
    }
  }

  const overlapNote = (r: InstallResult) => (r.overlaps.length > 0 ? t("activity.overlaps", { count: new Set(r.overlaps.map((o) => o.with_addon)).size }) : undefined);

  /** Runs a replacement of a mod's files and shows how it goes. */
  async function withProgress<T>(name: string, change: () => Promise<T>) {
    setActivity({ kind: "progress", text: t("activity.downloading", { name }), pct: null });
    const unlisten = isTauri
      ? await listen<ProgressEvent>("install-progress", (ev) => {
          const p = ev.payload;
          if (p.stage === "install") setActivity({ kind: "progress", text: t("activity.installing", { name }), pct: null });
          else setActivity({ kind: "progress", text: t("activity.downloading", { name }), pct: p.total ? Math.round((p.downloaded / p.total) * 100) : null });
        })
      : () => {};
    const res = await run(change);
    unlisten();
    setHistoryKey((k) => k + 1);
    if (!res) setActivity((a) => (a?.kind === "progress" ? null : a));
    return res;
  }

  /** Puts another version of a mod in place; later updates are offered again once the author uploads something newer. */
  const switchVersion = (mod: { id: number; name: string }, v: ModVersion, newest: string | null) => {
    setVersionsOf(null);
    const go = async () => {
      const res = await withProgress(mod.name, () => call<InstallResult>("switch_version", { id: mod.id, fileId: v.file?.id ?? null, copy: v.copy }));
      if (!res) return;
      if (newest) skipUpdate({ mod_id: mod.id, newest_file_id: newest });
      setModReport((r) => (r ? { ...r, updates: r.updates.filter((u) => u.mod_id !== mod.id) } : r));
      setActivity({ kind: "ok", text: t("versions.done", { name: res.name }), sub: [t("versions.doneNote"), overlapNote(res)].filter(Boolean).join(" ") });
      markChanged();
    };
    if (v.copy || !v.file || v.file.av_clean) return void go();
    setConfirm({ title: t("confirm.flaggedTitle"), text: t("confirm.flaggedText"), confirm: t("confirm.flaggedYes"), danger: true, onConfirm: () => void go() });
  };

  // The queue lives in the backend; we reload it on every change event and patch progress in place.
  const loadQueue = useCallback(async () => {
    const rows = await call<QueueRow[]>("list_queue").catch(() => null);
    if (!rows) return;
    for (const r of rows) {
      const before = prevStates.current.get(r.id);
      if (!before || before === r.state) continue;
      if (r.state === "done") {
        setActivity({
          kind: "ok",
          text: t("activity.done", { name: r.name }),
          sub: (r.overlaps ?? 0) > 0 ? t("activity.overlaps", { count: r.overlaps }) : t("activity.doneNext"),
          action: { label: t("activity.toLibrary"), run: () => setView("library") },
          quiet: true,
        });
        void refresh();
        markChanged();
      } else if (r.state === "failed") {
        setActivity({ kind: "error", text: `${r.name}: ${humanizeError(t, r.error ?? "")}` });
      }
    }
    prevStates.current = new Map(rows.map((r) => [r.id, r.state]));
    setQueue(rows);
  }, [t, refresh, markChanged, setView]);

  useEffect(() => {
    void loadQueue();
    if (!isTauri) return;
    const subs = [
      listen("queue-changed", () => void loadQueue()),
      listen<{ id: number; downloaded: number; total: number | null }>("queue-progress", (ev) => {
        const { id, downloaded, total } = ev.payload;
        setQueue((rows) => rows.map((r) => (r.id === id ? { ...r, downloaded, total: total ?? r.total } : r)));
      }),
    ];
    return () => subs.forEach((p) => void p.then((off) => off()));
  }, [loadQueue]);

  const queueCall = (cmd: string, id?: number) =>
    void run(async () => {
      await call(cmd, id === undefined ? undefined : { id });
      await loadQueue();
    });
  const activeDownloads = queue.filter((r) => ["queued", "downloading", "paused", "installing"].includes(r.state));
  const queuedModIds = useMemo(() => new Set(activeDownloads.map((r) => r.remote_id)), [activeDownloads]);

  // for the cards of the catalog: how far each download is, and the switch of what is already here
  const queueNow = new Map(activeDownloads.map((r) => [r.remote_id, { state: r.state as string, pct: r.total ? Math.min(100, Math.round((r.downloaded / r.total) * 100)) : null }]));
  const ownMods = new Map((installed ?? []).flatMap((m) => (m.remote_id && (m.source ?? "gamebanana") === "gamebanana" ? [[m.remote_id, { id: m.id, enabled: m.enabled }] as const] : [])));

  // mods installed by this app and by other managers: the catalog marks and can hide both
  const parcels = useMail();
  const invites = useInvites();
  const installedIds = useMemo(() => new Set([...(installed ?? []).map((m) => m.remote_id), ...foreign.map((f) => f.remote_id)].filter((x): x is string => !!x)), [installed, foreign]);

  async function run<T>(fn: () => Promise<T>): Promise<T | undefined> {
    setBusy(true);
    try {
      return await fn();
    } catch (e) {
      setActivity({ kind: "error", text: humanizeError(t, e) });
      return undefined;
    } finally {
      setBusy(false);
      void refresh();
    }
  }

  async function install(mod: Mod, fileId: string) {
    const ok = await run(async () => {
      await call("enqueue_install", { modId: mod.id, fileId });
      return true;
    });
    if (ok) {
      setActivity({ kind: "ok", text: t("downloads.added", { name: mod.name }), quiet: true });
      setOpen(null);
      void loadQueue();
    }
  }

  /** A file the catalog's virus check did not clear is installed only after a second, informed yes. */
  const installFile = (mod: Mod, fileId: string, flagged: boolean) =>
    flagged ? setConfirm({ title: t("confirm.flaggedTitle"), text: t("confirm.flaggedText"), confirm: t("confirm.flaggedYes"), danger: true, onConfirm: () => void install(mod, fileId) }) : void install(mod, fileId);

  /** The file of a mod that can be installed without asking: the one its build names, or the only one. Checked by the catalog either way. */
  const onlyFile = async (id: string, wanted?: string) => {
    const files = (await call<ModDetails>("mod_details", { id })).files.filter((f) => isInstallable(f.name));
    const named = files.find((f) => f.id === wanted);
    if (named) return named.av_clean ? named.id : null;
    return files.length === 1 && files[0].av_clean ? files[0].id : null;
  };
  async function quickInstall(mod: Mod) {
    setBusy(true);
    const file = await onlyFile(mod.id).catch(() => null);
    setBusy(false);
    // several files, a warning or no answer: the mod's own window explains it
    if (file) await install(mod, file);
    else setOpen(mod);
  }
  const installMissing = (p: Profile) =>
    void run(async () => {
      // a mod that came from a file cannot be downloaded again
      const missing = p.mods.filter((m) => !m.installed && m.source === "gamebanana");
      const choose: typeof missing = [];
      let added = 0;
      for (const m of missing) {
        if (queuedModIds.has(m.remote_id)) continue;
        const file = await onlyFile(m.remote_id, m.file_id).catch(() => null);
        if (!file) {
          choose.push(m);
          continue;
        }
        await call("enqueue_install", { modId: m.remote_id, fileId: file });
        added++;
      }
      await loadQueue();
      const c = choose[0];
      if (c) setOpen({ source: c.source, id: c.remote_id, name: c.name, author: null, category: null, thumbnail: null, version: c.version, likes: 0, views: 0, updated_at: 0, page_url: pageOf(c.remote_id) });
      say(t("profiles.missingQueued", { count: added }), choose.length > 0 ? t("library.bulkUpdateChoice", { list: choose.map((m) => m.name).join(", ") }) : undefined);
    });

  const say = (text: string, sub?: string) => setActivity({ kind: "ok", text, sub });

  /** Runs file changes and returns the way back for all of them together, however many mods they touch. */
  async function undoable(kinds: string[], change: () => Promise<void>, after?: () => Promise<void>) {
    const from = await call<number>("journal_mark");
    await change();
    const to = await call<number>("journal_mark");
    return {
      label: t("activity.undo"),
      run: () =>
        void run(async () => {
          await call("undo_range", { from, to, kinds });
          await after?.();
          markChanged();
          say(t("library.undone"));
        }),
    };
  }

  const launch = useLaunch(profiles);
  /** Launch settings to go back to when the switch of a build is undone. */
  const launchBefore = useRef<GamePrefs | null>(null);
  const rememberLaunch = (id: number) => call<GamePrefs>("get_game_prefs").then((p) => launch.set(id, p));

  async function createProfile(name: string, withLaunch: boolean): Promise<boolean> {
    const done = await run(async () => {
      const id = await call<number>("create_profile", { name });
      if (withLaunch) await rememberLaunch(id);
      return true;
    });
    if (done) say(t("profiles.created", { name: name.trim() }));
    return !!done;
  }
  const setBuildLaunch = (p: Profile, remember: boolean) =>
    void run(async () => {
      if (remember) await rememberLaunch(p.id);
      else launch.set(p.id, null);
      say(t(remember ? "launch.remembered" : "launch.forgotten", { name: p.name }));
    });

  async function renameProfile(id: number, name: string): Promise<boolean> {
    return !!(await run(async () => {
      await call("rename_profile", { id, name });
      return true;
    }));
  }

  /** Installs files one after another: a bad one does not stop the rest, and the message says which failed and why. */
  async function installPaths(paths: string[]) {
    const done: string[] = [];
    const failed: string[] = [];
    for (const [i, path] of paths.entries()) {
      if (paths.length > 1) setActivity({ kind: "progress", text: t("library.fileProgress", { n: i + 1, total: paths.length, name: baseName(path) }), pct: Math.round((i / paths.length) * 100) });
      try {
        done.push((await call<InstallResult>("install_local", { path })).name);
        markChanged();
      } catch (e) {
        failed.push(`${baseName(path)}: ${humanizeError(t, e)}`);
      }
    }
    if (failed.length) setActivity({ kind: "error", text: [done.length > 0 && t("library.filesDone", { count: done.length }), t("library.filesFailed", { list: failed.join(" ") })].filter(Boolean).join(" ") });
    else say(done.length === 1 ? t("activity.done", { name: done[0] }) : t("library.filesDone", { count: done.length }));
  }
  const installFromFile = () =>
    void run(async () => {
      let paths = ["mock.vpk"];
      if (isTauri) {
        const { open } = await import("@tauri-apps/plugin-dialog");
        paths = (await open({ multiple: true, filters: [{ name: "Mod", extensions: ["vpk", "zip", "7z", "rar"] }] })) ?? [];
      }
      if (paths.length) await installPaths(paths);
    });
  // mod files dropped anywhere on the window; Minecraft and the background picture take their own drops
  const [dropping, setDropping] = useState(false);
  useFileDrop((e) => {
    if (e.type === "over") return;
    if (e.type !== "drop") return setDropping(e.type === "enter" && gameId === "deadlock" && e.paths.some(isModFile));
    setDropping(false);
    if (gameId !== "deadlock") return;
    const files = e.paths.filter(isModFile);
    if (!files.length) {
      if (!e.paths.some(isPicture)) setActivity({ kind: "error", text: t("library.dropWrong") });
    } else if (!game) setActivity({ kind: "error", text: t("errors.game_not_found") });
    else if (busy) setActivity({ kind: "error", text: t("library.dropBusy") });
    else void run(() => installPaths(files));
  });

  const [dmmOpen, setDmmOpen] = useState(false);
  const importDmm = (p: DmmPreview, choice: DmmChoice) =>
    void run(async () => {
      let r = { mods: 0, builds: [] as string[] };
      const back = await undoable(["dmm"], async () => {
        if (choice.mods || choice.builds) r = await call<typeof r>("dmm_import", { mods: choice.mods, builds: choice.builds });
      });
      const crosshairs = choice.crosshairs ? saveCrosshairs(p.crosshairs.map((c, i) => ({ name: i ? `DMM ${i + 1}` : "DMM", c }))) : 0;
      if (choice.randomizer) randomSkins.set((s) => ({ ...s, pool: [...new Set([...s.pool, ...p.randomizer])] }));
      if (r.mods > 0) markChanged();
      const favs = choice.favorites ? await addFavIds(p.favorites) : 0;
      const sub = [r.builds.length > 0 && t("dmm.doneBuilds", { list: r.builds.join(", ") }), favs > 0 && t("dmm.doneFavs", { n: favs }), crosshairs > 0 && t("dmm.doneCrosshairs", { n: crosshairs })].filter(Boolean).join(" ");
      setActivity({ kind: "ok", text: t("dmm.done", { n: r.mods }), sub: sub || undefined, action: r.mods > 0 ? back : undefined });
    });

  const doApplyProfile = (p: Profile, prefs: GamePrefs | null) =>
    void run(async () => {
      const was = profiles?.find((x) => x.active)?.id ?? null;
      let r: ApplyResult = { enabled: 0, disabled: 0, missing: [] };
      let before: GamePrefs | null = null;
      const back = await undoable(
        ["profile"],
        async () => {
          r = await call<ApplyResult>("apply_profile", { id: p.id });
        },
        async () => {
          await call("set_active_profile", { id: was });
          if (before) await call("save_game_prefs", { prefs: before });
          launchBefore.current = null;
        },
      );
      markChanged();
      launchBefore.current = null;
      let failed = false;
      if (prefs) {
        // the mods are switched already: a failure here must not hide that
        try {
          const now = await call<GamePrefs>("get_game_prefs");
          // settings remembered by an older version do not say anything about autoexec.cfg: keep what is set
          await call("save_game_prefs", { prefs: { exec_autoexec: now.exec_autoexec, ...prefs } });
          before = now;
          launchBefore.current = now;
        } catch {
          failed = true;
        }
      }
      const sub = [r.missing.length > 0 && t("profiles.appliedMissing", { count: r.missing.length }), failed && t("launch.failed")].filter(Boolean).join(" ");
      setActivity({
        kind: "ok",
        text: t("profiles.applied", { name: p.name, on: r.enabled, off: r.disabled }),
        sub: sub || undefined,
        action: back,
        more: r.missing.length > 0 ? { label: t("profiles.installMissingShort"), run: () => installMissing(p) } : undefined,
      });
    });
  const applyProfile = (p: Profile, prefs: GamePrefs | null = launch.of(p.id)) => {
    const on = p.mods.filter((m) => m.installed && m.enabled).length;
    const missing = p.mods.filter((m) => !m.installed).length;
    setConfirm({
      title: t("confirm.applyTitle", { name: p.name }),
      text: t("confirm.applyText"),
      details: [
        t("confirm.applyOn", { count: on }),
        t("confirm.applyOff"),
        ...(missing > 0 ? [t("confirm.applyMissing", { count: missing })] : []),
        ...(prefs ? [t("confirm.applyLaunch", { list: launchLabels(prefs, (k) => t(k)).join(", ") })] : []),
      ],
      confirm: t("profiles.apply"),
      onConfirm: () => doApplyProfile(p, prefs),
    });
  };
  const applyLoose = (l: LooseLaunch) => {
    const p = profiles?.find((x) => x.id === l.build);
    if (p) return applyProfile(p, l.prefs);
    void run(async () => {
      await call("save_game_prefs", { prefs: l.prefs });
      say(t("launch.applied", { name: l.name }));
    });
  };
  const removeLoose = (l: LooseLaunch) => setConfirm({ title: t("launch.removeTitle", { name: l.name }), confirm: t("profiles.removeYes"), danger: true, onConfirm: () => launch.removeLoose(l.id) });

  const doUpdateProfile = (p: Profile) =>
    void run(async () => {
      const was = profiles?.find((x) => x.active)?.id ?? null;
      await call("update_profile_from_current", { id: p.id });
      setActivity({
        kind: "ok",
        text: t("profiles.updated", { name: p.name }),
        action: {
          label: t("activity.undo"),
          run: () =>
            void run(async () => {
              await call("restore_profile", { id: p.id, mods: p.mods });
              await call("set_active_profile", { id: was });
              say(t("profiles.restored", { name: p.name }));
            }),
        },
      });
    });
  // a build that is not in use would be replaced by a different set: ask first
  const updateProfile = (p: Profile) => (p.active ? doUpdateProfile(p) : setConfirm({ title: t("confirm.overwriteTitle", { name: p.name }), text: t("confirm.overwriteText"), confirm: t("confirm.overwriteYes"), danger: true, onConfirm: () => doUpdateProfile(p) }));

  const deleteProfile = (id: number) => {
    const p = profiles?.find((x) => x.id === id);
    setConfirm({ title: t("confirm.deleteProfileTitle", { name: p?.name ?? "" }), text: t("confirm.deleteProfileText"), confirm: t("profiles.removeYes"), danger: true, onConfirm: () => void run(async () => {
      await call("delete_profile", { id });
      launch.set(id, null);
    }) });
  };

  const exportProfile = (p: Profile) =>
    void run(async () => {
      let path: string | null = "mock.json";
      if (isTauri) {
        const { save } = await import("@tauri-apps/plugin-dialog");
        path = await save({ title: t("profiles.exportTitle"), defaultPath: `${p.name}.json`, filters: [{ name: "Profile", extensions: ["json"] }] });
      }
      if (!path) return;
      await call("export_profile", { id: p.id, path });
      say(t("profiles.exported"));
    });

  const copyProfileCode = (p: Profile) =>
    void run(async () => {
      const code = await call<string>("profile_code", { id: p.id });
      await navigator.clipboard.writeText(code);
      say(t("profiles.codeCopied", { name: p.name }));
    });

  /** Names the new build and what was left out of it. */
  const sayImported = async (r: ImportedBuild) => {
    const build = (await call<Profile[]>("list_profiles")).find((p) => p.id === r.id);
    const notes = [
      r.skipped.length > 0 && t("profiles.importSkipped", { list: r.skipped.join(", ") }),
      r.variants.length > 0 && t("profiles.importVariants", { list: r.variants.join(", ") }),
      r.settings && t("profiles.importSettings"),
    ].filter(Boolean);
    const missing = build?.mods.some((m) => !m.installed && m.source === "gamebanana");
    setActivity({
      kind: "ok",
      text: t("profiles.imported", { name: build?.name ?? "" }),
      sub: notes.join(" ") || undefined,
      action: build && missing ? { label: t("profiles.installMissingShort"), run: () => installMissing(build) } : undefined,
    });
  };

  const importProfileCode = async (code: string): Promise<boolean> => {
    const r = await run(() => call<ImportedBuild>("import_profile_code", { code }));
    if (!r) return false;
    await sayImported(r);
    return true;
  };

  const importProfile = () =>
    void run(async () => {
      let path: string | null = "mock.json";
      if (isTauri) {
        const { open } = await import("@tauri-apps/plugin-dialog");
        const picked = await open({ multiple: false, filters: [{ name: "Profile", extensions: ["json"] }] });
        path = typeof picked === "string" ? picked : null;
      }
      if (!path) return;
      await sayImported(await call<ImportedBuild>("import_profile", { path }));
    });

  // The mod stays in the list, and the message offers the way back.
  const saySwitched = (name: string, enabled: boolean, back: () => void) => setActivity({ kind: "ok", text: t(enabled ? "library.switchedOn" : "library.switchedOff", { name }), action: { label: t("activity.undo"), run: back }, quiet: true });
  /** A switch in the list of a build: the build is saved with it, and the build in use is followed by the game. */
  const switchInBuild = async (p: Profile, m: Profile["mods"][number], enabled: boolean) => {
    await run(async () => {
      await call("restore_profile", { id: p.id, mods: p.mods.map((x) => (x.source === m.source && x.remote_id === m.remote_id ? { ...x, enabled } : x)) });
      await refresh();
    });
    const here = p.active ? installed?.find((i) => i.source === m.source && i.remote_id === m.remote_id) : undefined;
    if (here && here.enabled !== enabled) toggle(here.id, enabled);
  };
  const toggle = (id: number, enabled: boolean) =>
    void run(async () => {
      await call("set_mod_enabled", { id, enabled });
      markChanged();
      saySwitched(installed?.find((m) => m.id === id)?.name ?? "", enabled, () => toggle(id, !enabled));
    });
  const toggleForeign = (g: ForeignGroup, enabled: boolean) =>
    void run(async () => {
      const set = (names: string[], on: boolean) => call("set_foreign_enabled", { files: names, id: g.id, enabled: on });
      await set(g.files.map((f) => f.name), enabled);
      markChanged();
      // switching renames the files, so the way back looks the mod up again
      saySwitched(groupTitle(g, known, t), enabled, () => {
        const now = groupsRef.current.find((x) => x.key === g.key);
        if (now) toggleForeign(now, !enabled);
      });
    });
  // Several mods at once: one request at a time, one summary at the end.
  const bulkToggle = (ids: number[], gs: ForeignGroup[], enabled: boolean) =>
    void run(async () => {
      const failed: string[] = [];
      const action = await undoable(["toggle", "foreign"], async () => {
        for (const id of ids) await call("set_mod_enabled", { id, enabled }).catch(() => failed.push(installed?.find((m) => m.id === id)?.name ?? ""));
        for (const g of gs) await call("set_foreign_enabled", { files: g.files.map((f) => f.name), id: g.id, enabled }).catch(() => failed.push(groupTitle(g, known, t)));
      });
      markChanged();
      const done = ids.length + gs.length - failed.length;
      const sub = failed.length > 0 ? t("library.bulkSwitchFailed", { list: failed.join(", ") }) : undefined;
      if (done > 0) setActivity({ kind: "ok", text: t(enabled ? "library.bulkOn" : "library.bulkOff", { count: done }), sub, action });
      else if (sub) setActivity({ kind: "error", text: sub });
    });
  // mods switched off because of a patch are remembered until they are switched on again or removed
  const [parked, setParked] = useState(readParked);
  const keepParked = (ids: number[]) => {
    writeParked(ids);
    setParked(ids);
  };
  const parkAndDisable = (ids: number[]) => {
    keepParked([...new Set([...parked, ...ids])]);
    bulkToggle(ids, [], false);
  };
  useEffect(() => {
    if (!installed) return;
    const still = readParked().filter((id) => installed.some((m) => m.id === id && !m.enabled));
    if (still.length !== readParked().length) keepParked(still);
  }, [installed]);
  /** Takes the new file where there is one and switches the mod on. A mod that could not be updated stays off. */
  async function returnParked(ids: number[]) {
    const needChoice: string[] = [];
    const failed: string[] = [];
    let done = 0;
    setBusy(true);
    try {
      for (const id of ids) {
        const name = installed?.find((m) => m.id === id)?.name ?? "";
        setActivity({ kind: "progress", text: t("library.bulkUpdating", { name, n: done + failed.length + needChoice.length + 1, total: ids.length }), pct: null });
        try {
          if (modReport?.updates.some((u) => u.mod_id === id)) {
            await call("update_mod", { id });
            setModReport((r) => (r ? { ...r, updates: r.updates.filter((u) => u.mod_id !== id) } : r));
          }
          await call("set_mod_enabled", { id, enabled: true });
          done++;
        } catch (e) {
          (String(e).includes("choose_file") ? needChoice : failed).push(name);
        }
      }
    } finally {
      setBusy(false);
      void refresh();
    }
    markChanged();
    setHistoryKey((k) => k + 1);
    const sub = [needChoice.length > 0 && t("library.bulkUpdateChoice", { list: needChoice.join(", ") }), failed.length > 0 && t("library.bulkUpdateFailed", { list: failed.join(", ") })].filter(Boolean).join(" ");
    setActivity({ kind: done > 0 ? "ok" : "error", text: t("library.bulkOn", { count: done }), sub: sub || undefined });
  }
  // Switches mods for the "find the broken mod" search. The lists are read again each time: switching renames files.
  const bisect = useBisect(async (on, off) => {
    const failed: string[] = [];
    setBusy(true);
    try {
      const own = await call<InstalledMod[]>("list_installed");
      const others = groupForeign(await call<ForeignAddon[]>("list_foreign_addons"));
      for (const [keys, enabled] of [[off, false], [on, true]] as const)
        for (const key of keys) {
          const m = own.find((x) => `mod:${x.id}` === key);
          const g = others.find((x) => `group:${x.key}` === key);
          try {
            if (m && m.enabled !== enabled) await call("set_mod_enabled", { id: m.id, enabled });
            else if (g && groupState(g) !== (enabled ? "on" : "off")) await call("set_foreign_enabled", { files: g.files.map((f) => f.name), id: g.id, enabled });
          } catch {
            failed.push(key);
          }
        }
      markChanged();
    } catch (e) {
      setActivity({ kind: "error", text: humanizeError(t, e) });
      return [...on, ...off];
    } finally {
      setBusy(false);
      void refresh();
    }
    return failed;
  });
  const bulkRemove = (ids: number[], others = 0) => {
    const names = ids.map((id) => installed?.find((m) => m.id === id)?.name ?? "");
    setConfirm({
      title: t("confirm.removeManyTitle", { count: ids.length }),
      text: t("confirm.removeText"),
      details: [...names.slice(0, 8), ...(names.length > 8 ? [t("confirm.andMore", { count: names.length - 8 })] : []), ...(others > 0 ? [t("confirm.othersStay", { count: others })] : [])],
      confirm: t("library.removeYes"),
      danger: true,
      onConfirm: () =>
        void run(async () => {
          const failed: string[] = [];
          const action = await undoable(["uninstall"], async () => {
            for (const [i, id] of ids.entries()) await call("uninstall_mod", { id }).catch(() => failed.push(names[i] ?? ""));
          });
          markChanged();
          const sub = failed.length > 0 ? t("library.bulkRemoveFailed", { list: failed.join(", ") }) : undefined;
          if (failed.length < ids.length) setActivity({ kind: "ok", text: t("library.bulkRemoved", { count: ids.length - failed.length }), sub, action });
          else if (sub) setActivity({ kind: "error", text: sub });
        }),
    });
  };
  /** Puts the mods folder back into gameinfo.gi; true when the game will load the mods again. */
  const unblock = async () => {
    const done = await run(async () => {
      await call("apply_fix", { fix: "patch_gameinfo", items: [] });
      return true;
    });
    if (!done) return false;
    if (await checkBlocked()) {
      setActivity({ kind: "error", text: t("blocked.failed") });
      return false;
    }
    setActivity({ kind: "ok", text: t("blocked.fixed") });
    return true;
  };
  /** Puts one of the chosen skins on every hero. A failure must not keep the game from starting. */
  const shuffleSkins = async () => {
    const { on, off } = drawSkins(skinsByHero(installed ?? [], groups, known, contents, t), randomSkins.get().pool);
    const set = (s: Skin, enabled: boolean) => (s.own != null ? call("set_mod_enabled", { id: s.own, enabled }) : call("set_foreign_enabled", { files: s.foreign!.files.map((f) => f.name), id: s.foreign!.id, enabled }));
    let failed = 0;
    for (const s of off) await set(s, false).catch(() => failed++);
    for (const s of on) await set(s, true).catch(() => failed++);
    if (on.length + off.length > 0) await refresh();
    return failed;
  };
  /** One start with every mod out; the launcher puts them back once the game is up. */
  const launchVanilla = async () => {
    setLaunching(true);
    try {
      await call<string>("launch_vanilla");
      setLaunched(true);
      setActivity({ kind: "ok", text: t("game.vanillaStarted"), sub: t("game.vanillaSub") });
    } catch (e) {
      setActivity({ kind: "error", text: humanizeError(t, e) });
    } finally {
      setTimeout(() => setLaunching(false), 4000);
    }
  };
  useEffect(() => {
    if (!isTauri) return;
    const off = listen<{ started: boolean; restored: boolean }>("vanilla-ended", ({ payload: p }) =>
      setActivity(p.restored ? { kind: "ok", text: t(p.started ? "game.vanillaBack" : "game.vanillaNoStart"), quiet: p.started } : { kind: "error", text: t("game.vanillaFailed") }),
    );
    return () => void off.then((f) => f());
  }, [t]);
  /** «Repaired mods: 2. Waiting for the author: 1.», or nothing when there is nothing to say. */
  const autoFixLine = (r: AutoFix) => {
    const count = (files: string[]) => {
      const names = new Set(files.map(shortName));
      const has = (list: { name: string }[]) => list.some((f) => names.has(shortName(f.name)));
      return (installed ?? []).filter((m) => has(m.files)).length + groups.filter((g) => has(g.files)).length;
    };
    const fixed = count(r.fixed);
    const stuck = count(r.stuck);
    return [fixed > 0 && t("fixes.compat.autoFixed", { count: fixed }), stuck > 0 && t("fixes.compat.autoStuck", { count: stuck })].filter(Boolean).join(" ");
  };
  useSquadPlays(true, (name) => setActivity({ kind: "ok", text: t("squad.chat.friendPlays", { name }), action: { label: t("squad.chat.open"), run: () => setView("friends") } }), (name, mod) =>
    setActivity({ kind: "ok", text: t("squad.gift.got", { name, mod: mod.name || mod.id }), action: { label: t("squad.chat.install"), run: () => void call("enqueue_install", { modId: mod.id, fileId: mod.fileId }).catch((e) => setActivity({ kind: "error", text: humanizeError(t, e) })) } }),
  );
  useRoulette(running, t, (text) => {
    setActivity({ kind: "ok", text });
    void refresh();
  });
  const launchGame = async (anyway = false, asked = false) => {
    const problem = anyway ? null : await checkBlocked();
    if (problem) {
      const fixable = problem.fix === "patch_gameinfo";
      setConfirm({
        title: t(`fixes.${problem.kind}.title`),
        text: t(`fixes.${problem.kind}.text`),
        confirm: fixable ? t("blocked.fixPlay") : t("blocked.open"),
        onConfirm: () => (fixable ? void unblock().then((ok) => (ok ? launchGame(true) : undefined)) : setView("fixes")),
        alt: { label: t("blocked.anyway"), onClick: () => void launchGame(true) },
      });
      return;
    }
    setLaunching(true);
    const news = asked || running ? null : await squadNews();
    if (news) {
      setLaunching(false);
      setFriendsNews(news);
      return;
    }
    try {
      const failed = randomSkins.get().on && loaded && !running ? await shuffleSkins() : 0;
      // models the game update broke are repaired first; a failure never holds the launch back
      const repaired = autoFix.on() && !running ? await compat.fix().then(autoFixLine, () => t("fixes.compat.autoFailed")) : "";
      const args = await call<string>("launch_game");
      tellSquad();
      setPending(false);
      setLaunched(true);
      try {
        localStorage.setItem("guddion.launched", "1");
      } catch {
        /* only the first-run hint depends on it */
      }
      setActivity({ kind: "ok", text: args ? t("game.started", { args }) : t("game.startedPlain"), sub: [repaired, failed > 0 ? t("skins.randomFailed") : ""].filter(Boolean).join(" ") || undefined });
    } catch (e) {
      setActivity({ kind: "error", text: humanizeError(t, e) });
    } finally {
      setTimeout(() => setLaunching(false), 4000); // Steam needs a moment; stops double clicks
    }
  };
  /** One mod goes at once: the message names the builds that had it and brings it back. */
  const remove = (id: number) => {
    const m = installed?.find((x) => x.id === id);
    const had = (profiles ?? []).filter((p) => p.mods.some((x) => x.remote_id === m?.remote_id && x.source === (m?.source ?? "gamebanana"))).map((p) => `«${p.name}»`);
    void run(async () => {
      const undo = await undoable(["uninstall"], () => call("uninstall_mod", { id }));
      markChanged();
      setActivity({ kind: "ok", text: t("library.removed", { name: m?.name ?? "" }), sub: m?.remote_id && had.length > 0 ? t("library.removedFrom", { list: had.join(", ") }) : undefined, action: { ...undo, label: t("library.bringBack") } });
    });
  };
  const reorder = (ids: number[]) =>
    void run(async () => {
      const action = await undoable(["reorder"], () => call("reorder_mods", { order: ids }));
      markChanged();
      setActivity({ kind: "ok", text: t("library.reordered"), action, quiet: true });
    });
  const undo = () =>
    void run(async () => {
      await call("undo_last");
      if (last?.kind === "profile" && launchBefore.current) await call("save_game_prefs", { prefs: launchBefore.current });
      launchBefore.current = null;
      markChanged();
      setActivity({ kind: "ok", text: t("library.undone") });
    });

  // Minecraft has its own two pages; settings and downloads are the same for both games
  const mcShown = HAS_MINECRAFT && gameId === "minecraft" && !["settings", "performance", "fixes", "crosshair", "moments", "downloads"].includes(view);
  // a new page starts from its top
  useLayoutEffect(() => {
    document.querySelectorAll(".page, .main").forEach((n) => (n.scrollTop = 0));
  }, [view, gameId, mcPage]);

  const [indApart, setIndApart] = useState(false);
  useLayoutEffect(() => {
    const place = () => {
      const el = railRef.current?.querySelector<HTMLElement>('[aria-current="page"]');
      // the soft corner above the tab and the round corner of the page share the room between them; with little room both shrink,
      // and a tab that starts above the page (a banner is shown) stands apart from it as a plain pill
      const page = document.querySelector<HTMLElement>(".page");
      const room = el && page && railRef.current ? el.offsetTop - (page.getBoundingClientRect().top - railRef.current.getBoundingClientRect().top) : 72;
      const corner = Math.min(28, room / 2);
      railRef.current?.style.setProperty("--ind-corner", `${corner}px`);
      if (page) page.style.borderTopLeftRadius = el && room >= 0 ? `${Math.min(36, room - corner)}px` : "";
      setIndApart(room < 0);
      setInd(el ? { y: el.offsetTop, h: el.offsetHeight } : null);
      if (el) requestAnimationFrame(() => requestAnimationFrame(() => setIndReady(true)));
    };
    place();
    window.addEventListener("resize", place);
    // anything that moves the items (update banner, badges, fullscreen, the rail opening) must move the highlight too
    const ro = new ResizeObserver(place);
    const rail = railRef.current;
    const page = document.querySelector(".page");
    if (page) ro.observe(page);
    if (rail) {
      ro.observe(rail);
      rail.querySelectorAll(".rail-item, .rail-games, .rail-logo, .rail-faces-box").forEach((n) => ro.observe(n));
    }
    return () => {
      window.removeEventListener("resize", place);
      ro.disconnect();
    };
  }, [view, gameId, mcPage, look.rail, !!update, maximized]);
  // mods built for an older game build that a patch may have broken (hidden once the user dismisses the notice)
  const patchBuild = game?.build_id ?? null;
  const riskyMods = findSuspects(installed, contents, patchBuild, modReport).filter((x) => x.risk !== "low");
  const patchAcked = usePatchAcked(patchBuild);
  const patchBadge = patchAcked ? 0 : riskyMods.length;
  useEffect(() => {
    if (patchBuild) void fetchBroken(patchBuild).catch(() => {});
  }, [patchBuild]);
  const sharing = shareHealth.use();
  useEffect(() => {
    // fails quietly when the player is not signed in or the site does not know this yet
    if (sharing && patchBuild && installed && compat.report) void tellBroken(patchBuild, installed, compat.report).catch(() => {});
  }, [sharing, patchBuild, compat.report]);
  // what was on is noted at the first start on a new game build, to be brought back in one click
  useEffect(() => {
    if (!patchBuild || !installed || installed.length === 0) return;
    if (!snapshots.get().some((s) => s.build === patchBuild)) takeSnapshot(installed, groups, patchBuild, true);
  }, [patchBuild, !installed]);
  // the first launcher start on a new game build repairs on its own and says what it did
  const patchFixing = useRef(false);
  useEffect(() => {
    if (!patchBuild || running || !installed || patchFixing.current) return;
    const KEY = "kae.fixedBuild";
    const seen = localStorage.getItem(KEY);
    if (seen === patchBuild) return;
    if (!seen || !autoFix.on()) return localStorage.setItem(KEY, patchBuild);
    patchFixing.current = true;
    compat
      .fix()
      .then(
        (r) => {
          localStorage.setItem(KEY, patchBuild);
          const line = autoFixLine(r);
          if (line) setActivity({ kind: "ok", text: t("fixes.compat.afterPatch"), sub: line });
        },
        () => {}, // tried again at the next start
      )
      .finally(() => (patchFixing.current = false));
  }, [patchBuild, running, !installed]);

  // ---- what the mods need, in one line on the home page and in the library
  const [hiddenReport, setHiddenReport] = useState<UpdateReport | null>(null);
  const [patchSeen, setPatchSeen] = useState(() => localStorage.getItem("kae.seenPatch"));
  const returning = readyToReturn(installed, patchBuild, modReport, parked);
  const ownUpdates = modReport && hiddenReport !== modReport ? (installed ?? []).filter((m) => modReport.updates.some((u) => u.mod_id === m.id) && !returning.includes(m)) : [];
  // another manager's mods only have a hint of an update, so they never raise the line by themselves
  const foreignUpdates = ownUpdates.length > 0 ? groups.filter((g) => g.id && newerOnCatalog(g, known[g.id])) : [];
  const staleMods = patchBuild && patchSeen !== patchBuild && !patchAcked ? (installed ?? []).filter((m) => m.enabled && m.game_build && m.game_build !== patchBuild) : [];
  // switched-off mods are repaired once they are on, so they ask for nothing
  const needsCamera = (files: { name: string }[]) => !files.every((f) => /\.disabled$/i.test(f.name)) && camStateOf(compat.report, files.map((f) => f.name))?.state === "needs";
  const camKeys = [...(installed ?? []).filter((m) => needsCamera(m.files)).map((m) => `mod-${m.id}`), ...groups.filter((g) => needsCamera(g.files)).map((g) => g.key)];
  const canRepair = compat.report?.findings.some(isFixable) ?? false;
  const attention: AttentionInfo | null =
    ownUpdates.length + staleMods.length + returning.length === 0 && !canRepair
      ? null
      : {
          count: new Set([...ownUpdates, ...staleMods, ...returning].map((m) => `mod-${m.id}`).concat(foreignUpdates.map((g) => g.key), canRepair ? camKeys : [])).size,
          updates: [...ownUpdates.map((m) => m.name), ...foreignUpdates.map((g) => groupTitle(g, known, t))],
          stale: staleMods.length,
          risky: staleMods.length > 0 ? riskyMods.length : 0,
          returning: returning.length,
          returningNeedsUpdate: returning.some((m) => modReport?.updates.some((u) => u.mod_id === m.id)),
          onReturn: () => void returnParked(returning.map((m) => m.id)),
          cameras: camKeys.length,
          canRepair,
          repairing: compat.scanning || compat.repairing,
          busy,
          gameRunning: running,
          onUpdate: () => (ownUpdates.length === 1 && foreignUpdates.length === 0 ? void updateMod(ownUpdates[0].id) : void bulkUpdate(ownUpdates.map((m) => m.id), foreignUpdates.map((g) => ({ id: g.id!, name: groupTitle(g, known, t) })))),
          onRepair: () => void compat.repair(),
          onReview: () => setView("fixes"),
          onDisableRisky: () => parkAndDisable(riskyMods.map((x) => x.mod.id)),
          onDismiss: () => {
            keepParked(parked.filter((id) => !returning.some((m) => m.id === id)));
            setHiddenReport(modReport);
            if (patchBuild) {
              localStorage.setItem("kae.seenPatch", patchBuild);
              setPatchSeen(patchBuild);
            }
          },
        };

  /** What the window of an installed mod offers instead of "Install". */
  const manageOf = (m: Mod) => {
    const own = installed?.find((x) => x.remote_id === m.id);
    const g = own ? undefined : groups.find((x) => x.id === m.id);
    if (!own && !g) return undefined;
    const state = own ? (own.enabled ? "on" : "off") : groupState(g!);
    const update = own ? modReport?.updates.some((u) => u.mod_id === own.id) : !!newerOnCatalog(g!, known[m.id]);
    return {
      state,
      onToggle: () => (own ? toggle(own.id, state !== "on") : toggleForeign(g!, state !== "on")),
      onUpdate: update && !running ? () => (setOpen(null), own ? void updateMod(own.id) : void updateForeign(m.id, m.name)) : undefined,
      onLibrary: () => (setOpen(null), setView("library")),
    } as const;
  };

  const order: View[] = ["home", "catalog", "library", "profiles", "skins", "stats", "friends", "settings"];
  // pages that live under another rail item: profiles under the library, performance under diagnostics
  const railOf = (v: View): View | null => (v === "performance" || v === "fixes" || v === "crosshair" || v === "moments" ? "settings" : v === "community" ? "profiles" : v === "album" || v === "city" || v === "creeps" ? "skins" : v === "downloads" ? null : v);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        // the library has its own search box, so the top one is hidden there
        const box = document.querySelector<HTMLInputElement>("input[data-page-search]");
        if (box) {
          box.focus();
          box.select();
        } else if (!document.querySelector('[aria-modal="true"], .view.mc')) {
          setView("catalog");
          window.setTimeout(() => document.querySelector<HTMLInputElement>("input[data-page-search]")?.focus(), 320);
        }
      } else if (e.altKey && !e.ctrlKey && /^[1-9]$/.test(e.key)) {
        e.preventDefault();
        const next = order[Number(e.key) - 1];
        if (next) setView(next);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `order` is a constant list
  }, []);
  const tabBar = (ids: readonly View[], label: (id: View) => React.ReactNode, aria: string) => (
    <div className="tabs" role="tablist" aria-label={aria}>
      {ids.map((id) => (
        <button key={id} type="button" role="tab" aria-selected={view === id} className={`tab ${view === id ? "tab-on" : ""}`} onClick={() => setView(id)}>
          {label(id)}
        </button>
      ))}
    </div>
  );
  // settings, the checks, performance, the crosshair and the clips share one rail item; builds and profiles share another
  const setup = (page: React.ReactNode) => (
    <div className="setup">
      <SetupNav view={view as "settings" | SetupPage} section={section} badge={patchBadge} onSection={(x) => (setSection(x), view === "settings" || setView("settings"))} onPage={setView} />
      <div className="setup-page">{page}</div>
    </div>
  );
  const buildTabs = tabBar(["profiles", "community"], (id) => t(`nav.${id}`), t("nav.profilesAll"));
  const navName = (id: View) => (id === "profiles" ? t("nav.profilesAll") : t(`nav.${id}`));
  const hint = (id: View) => `${navName(id)}  ·  Alt+${order.indexOf(id) + 1}`;
  // the first-steps card on the home page has the main button then
  const firstSteps = view === "home" && !onboardHidden && !!game && loaded && !launched;
  const activeProfile = profiles?.find((x) => x.active);
  // while the broken mod is being looked for, the mods differ on purpose
  const changed = !bisect.search && drifted(activeProfile, installed);
  // one message at a time, the most pressing first: the game ignores mods, a search is running, a new version of the app, what the mods need
  const blockedShown = !!blocked && blockedHidden !== blocked.kind && gameId === "deadlock" && view !== "fixes";
  const searchShown = !!bisect.search && gameId === "deadlock" && view !== "fixes";
  const appUpdate = !!update && !(updateHidden && installing);
  const curtain = appUpdate && (curtainAsked || (!blockedShown && !searchShown));
  const quietAttention = blockedShown || searchShown || curtain ? null : attention;
  const current = activeDownloads.find((r) => r.state === "downloading") ?? activeDownloads[0];
  const currentPct = current?.total ? Math.min(100, Math.round((current.downloaded / current.total) * 100)) : null;

  return (
    <div className={`shell ${maximized ? "maximized" : ""}`}>
      <div className="grain" aria-hidden="true" />
      <nav ref={railRef} className={`rail ${look.rail === "open" ? "rail-open" : "rail-closed"}`} aria-label={t("app.name")}>
        <span className={`rail-ind ${indApart ? "rail-ind-apart" : ""} ${indReady ? "rail-ind-ready" : ""}`} aria-hidden="true" style={ind ? { transform: `translateY(${ind.y}px)`, height: ind.h, opacity: 1 } : { opacity: 0 }} />
        {/* the logo opens and closes the panel */}
        <button
          type="button"
          className="rail-logo"
          data-tip={look.rail === "open" ? t("nav.collapse") : t("nav.expand")}
          aria-label={look.rail === "open" ? t("nav.collapse") : t("nav.expand")}
          aria-expanded={look.rail === "open"}
          onClick={() => setAppearance({ rail: look.rail === "open" ? "closed" : "open" })}
        >
          {/* two words of the same width: the letters are spread edge to edge */}
          {["KAE", "MODS"].map((w) => (
            <span key={w} className="rail-word" aria-hidden="true">
              {[...w].map((c, i) => (
                <span key={i}>{c}</span>
              ))}
            </span>
          ))}
        </button>
        <div className="rail-spacer" data-tauri-drag-region />
        {HAS_MINECRAFT && gameId === "minecraft" ? (
          (
            [
              ["instances", "library"],
              ["browse", "catalog"],
            ] as const
          ).map(([id, icon]) => (
            <button key={id} className="rail-item" data-tip={t(`mc.${id}`)} aria-current={mcShown && mcPage === id ? "page" : undefined} aria-label={t(`mc.${id}`)} onClick={() => (setView("home"), id !== mcPage && crossfade(() => setMcPage(id)))}>
              <Icon name={icon} />
              <span className="rail-label">{t(`mc.${id}`)}</span>
            </button>
          ))
        ) : (
          // three groups: what you play with, you, your friends
          (
            [
              ["mods", [["home", "home", 0], ["catalog", "catalog", 0], ["library", "library", modReport?.updates.length ?? 0], ["profiles", "layers", 0]]],
              ["player", [["skins", "skins", 0], ["stats", "trend", 0]]],
              ["friends", [["friends", "team", parcels + invites]]],
            ] as const
          ).map(([group, items]) => (
            <Fragment key={group}>
              <span className="rail-group" aria-hidden="true">{t(`nav.group_${group}`)}</span>
              {items.map(([id, icon, badge]) => (
                <button key={id} className="rail-item" data-tip={hint(id)} aria-current={railOf(view) === id ? "page" : undefined} aria-label={navName(id)} aria-keyshortcuts={`Alt+${order.indexOf(id) + 1}`} onClick={() => (gameId !== "deadlock" && chooseGame("deadlock"), setView(id))}>
                  <Icon name={icon} />
                  <span className="rail-label">{navName(id)}</span>
                  {badge > 0 && <span className="rail-badge">{badge}</span>}
                </button>
              ))}
              {group === "friends" && <RailFriends onOpen={() => (teamMode.set("friends"), setView("friends"))} />}
            </Fragment>
          ))
        )}
        <div className="rail-spacer" data-tauri-drag-region />
        <button className="rail-item" data-tip={hint("settings")} aria-current={railOf(view) === "settings" ? "page" : undefined} aria-label={t("nav.settings")} onClick={() => setView(patchBadge > 0 ? "fixes" : "settings")}>
          <Icon name="settings" />
          <span className="rail-label">{t("nav.settings")}</span>
          {patchBadge > 0 && <span className="rail-badge">{patchBadge}</span>}
        </button>
        <div className="rail-games" role="group" aria-label={t("games.title")}>
          <button className="game-btn" aria-current={gameId === "deadlock" ? "true" : undefined} data-tip="Deadlock" aria-label="Deadlock" onClick={() => (gameId === "deadlock" ? setView("home") : crossfade(() => (chooseGame("deadlock"), setViewRaw("home"))))}>
            <img src={gameMark} alt="" />
            <span className={`dot ${game === null ? "off" : ""}`} aria-hidden="true" />
            <span className="game-name">Deadlock</span>
          </button>
          {HAS_MINECRAFT ? (
            <button className="game-btn" aria-current={gameId === "minecraft" ? "true" : undefined} data-tip="Minecraft" aria-label="Minecraft" onClick={() => gameId !== "minecraft" && guardUnsaved(() => crossfade(() => (chooseGame("minecraft"), setViewRaw("home"))))}>
              <span className="mc-mark" aria-hidden="true" />
              <span className="game-name">Minecraft</span>
            </button>
          ) : (
            // the Deadlock edition has no second game: the partner channel takes its place
            <button className="game-btn game-partner" data-tip="SleepNews" aria-label={`SleepNews: ${t("partner.open")}`} onClick={() => void openExternal(PARTNER_URL)}>
              <img src={partnerLogo} alt="" />
              <span className="game-name">SleepNews</span>
            </button>
          )}
        </div>
      </nav>

      <div className="stage">
        <header className="topbar" data-tauri-drag-region>
          <div className="spacer" data-tauri-drag-region />
          <div className="status" data-tauri-drag-region>
            <div className="top-tools">
              <DownloadsPop rows={activeDownloads} pct={current ? currentPct : null} on={view === "downloads"} onPause={(id) => queueCall("pause_download", id)} onResume={(id) => queueCall("resume_download", id)} onCancel={(id) => queueCall("cancel_download", id)} onAll={() => setView("downloads")} />
              {appUpdate && !curtain && (
                <button className="btn-icon" aria-label={t("update.available", { version: update?.version })} title={t("update.available", { version: update?.version })} onClick={() => setCurtainAsked(true)}>
                  <Icon name="refresh" size={18} />
                  <span className="top-badge top-dot" aria-hidden="true" />
                </button>
              )}
              <History todo={attention} items={history} unread={unread} onOpen={() => setUnread(0)} onClear={() => setHistory([])} />
            </div>
            {gameId === "deadlock" && <TopFriends onOpen={() => (teamMode.set("friends"), setView("friends"))} />}
            <TopAccount onOpen={() => setView("settings")} onFeedback={() => setFeedbackOpen(true)} onError={(text) => setActivity({ kind: "error", text })} />
            {gameId === "deadlock" && (
              <div className="top-play">
                {profiles && profiles.length > 0 && (
                  <Select
                    className="select-profile"
                    prefix={t("profiles.switch")}
                    label={t("profiles.switch")}
                    value={activeProfile ? String(activeProfile.id) : ""}
                    onChange={(v) => {
                      const p = profiles.find((x) => String(x.id) === v);
                      if (p && !p.active) applyProfile(p);
                    }}
                    actions={[
                      ...(activeProfile && changed
                        ? [
                            { label: t("profiles.saveChanges"), icon: "check" as const, onClick: () => updateProfile(activeProfile) },
                            { label: t("profiles.dropChanges"), icon: "undo" as const, onClick: () => applyProfile(activeProfile) },
                          ]
                        : []),
                      { label: t("profiles.makeOwn"), onClick: () => (setNewBuild(true), setView("profiles")) },
                    ]}
                    options={[...(activeProfile ? [] : [{ value: "", label: t("profiles.pick") }]), ...profiles.map((p) => ({ value: String(p.id), label: p.name, note: p.active && changed ? t("profiles.changed") : undefined }))]}
                  />
                )}
                {filesMissing ? (
                  <button className="btn btn-play" onClick={() => void call("verify_game_files").catch(() => undefined)} title={t("game.filesMissingHint")}>
                    <Icon name="play" />
                    {t("game.verify")}
                  </button>
                ) : (
                  <button
                    className={`btn btn-play ${firstSteps ? "btn-play-calm" : ""}`}
                    disabled={!game || launching || running}
                    aria-busy={launching}
                    onClick={() => void launchGame()}
                    title={!game ? t("game.notFoundHint") : pending && !running ? t("game.pending") : t("game.playHint")}
                  >
                    <Icon name="play" />
                    {!game ? t("game.notFound") : running ? t("game.running") : launching ? t("game.starting") : t("game.play")}
                    {pending && !running && game && <span className="play-dot" role="status" aria-label={t("game.pending")} />}
                  </button>
                )}
                {!filesMissing && game && (
                  <MoreMenu label={t("game.moreStarts")} className="btn-icon play-more" disabled={launching || running} items={[{ label: t("game.playVanilla"), onClick: () => void launchVanilla() }]}>
                    <Icon name="down" size={16} />
                  </MoreMenu>
                )}
              </div>
            )}
          </div>
          {isTauri && <WindowControls onMaximizedChange={setMaximized} />}
        </header>

      <Leave ms={320}>{curtain && update && <UpdateBanner info={update} progress={updatePct} onInstall={() => void installUpdate(update.version)} onDismiss={() => (setCurtainAsked(false), installing ? setUpdateHidden(true) : setUpdate(null))} />}</Leave>

      <div className={`page ${wallpaper ? "page-wall" : ""}`}>
      {wallpaper && (
          <div className="wallpaper" aria-hidden="true" style={{ backgroundImage: `url(${wallpaper})` }}>
            {/* the shipped animated background, unless the player chose a picture or turned motion off */}
            {wallVideo && look.theme === "deadlock" && !ownWallpaper && look.motion !== "off" && <video className="wallpaper-video" src={wallVideo} poster={wallpaper} autoPlay loop muted playsInline preload="auto" />}
          </div>
        )}
      <main className="main" tabIndex={-1}>
        <Leave ms={260}>
        {blockedShown && blocked ? (
          <div className="fold"><div className="fold-in"><div className="notice notice-row" role="alert">
            <div>
              <b>{t(`fixes.${blocked.kind}.title`)}</b>
              <span>{t(`fixes.${blocked.kind}.text`)}</span>
            </div>
            <button className="btn btn-primary" disabled={busy} onClick={() => (blocked.fix === "patch_gameinfo" ? void unblock() : setView("fixes"))}>
              {blocked.fix === "patch_gameinfo" ? t("fixes.fix_patch_gameinfo") : t("blocked.open")}
            </button>
            <button type="button" className="notice-close" aria-label={t("library.dismiss")} title={t("library.dismiss")} onClick={() => setBlockedHidden(blocked.kind)}>
              <Icon name="close" size={14} />
            </button>
          </div></div></div>
        ) : searchShown && bisect.search ? (
          <div className="fold"><div className="fold-in"><div className="notice notice-row search-strip" role="status">
            <div>
              <b>{t(over(bisect.search) ? "fixes.bisect.stripDone" : "fixes.bisect.strip", { step: bisect.search.step })}</b>
              {!over(bisect.search) && <span>{t("fixes.bisect.stripText")}</span>}
            </div>
            <button className="btn btn-primary" onClick={() => setView("fixes")}>
              {t(over(bisect.search) ? "fixes.bisect.see" : "fixes.bisect.goOn")}
            </button>
            {!over(bisect.search) && (
              <button className="btn" disabled={busy || bisect.working} onClick={() => void bisect.finish()}>
                {t("fixes.bisect.cancel")}
              </button>
            )}
          </div></div></div>
        ) : null}
        </Leave>
        <ErrorBoundary key={mcShown ? "mc" : view}>
        {mcShown ? (
          <Minecraft page={mcPage} onGo={(p) => crossfade(() => setMcPage(p))} />
        ) : view === "home" ? (
          <Home
            contents={contents}
            onImportOwn={() => setDmmOpen(true)}
            onInvite={(text) => {
              const squad = squadLink(text);
              if (squad) return (openSquad(squad), setView("friends"));
              void importProfileCode(text);
            }}
            build={activeProfile ? {
              name: activeProfile.name,
              changed,
              ...buildDiff(activeProfile, installed),
              onSave: () => updateProfile(activeProfile),
            } : null}
            friends={<HomeFriends onOpen={() => (teamMode.set("friends"), setView("friends"))} />}
            filesMissing={filesMissing}
            installed={installed}
            groups={groups}
            known={known}
            report={modReport}
            busy={busy}
            loaded={loaded}
            attention={quietAttention}
            queuedIds={queuedModIds}
            onInstall={(m) => void quickInstall(m)}
            onOpen={setOpen}
            onToggle={toggle}
            onToggleForeign={toggleForeign}
            onUpdate={(id) => void updateMod(id)}
            onGo={setView}
            game={game}
            launched={launched}
            onBrowse={(category, sub) => {
              setPreset((x) => ({ category, sub, n: (x?.n ?? 0) + 1 }));
              setView("catalog");
            }}
            showOnboarding={!onboardHidden}
            onHideOnboarding={hideOnboarding}
            onPlay={() => void launchGame()}
          />
        ) : view === "catalog" ? (
          <Catalog installedIds={installedIds} queued={queueNow} own={ownMods} onToggle={toggle} busy={busy} onOpen={setOpen} onInstall={(m) => void quickInstall(m)} search={search} preset={preset} onGoSettings={() => setView("settings")} />
        ) : view === "downloads" ? (
          <Downloads
            rows={queue}
            onPause={(id) => queueCall("pause_download", id)}
            onResume={(id) => queueCall("resume_download", id)}
            onCancel={(id) => queueCall("cancel_download", id)}
            onRemove={(id) => queueCall("remove_download", id)}
            onPauseAll={() => queueCall("pause_all_downloads")}
            onResumeAll={() => queueCall("resume_all_downloads")}
            onClear={() => queueCall("clear_finished_downloads")}
            onGoCatalog={() => setView("catalog")}
            historyKey={historyKey}
          />
        ) : view === "settings" ? (
          setup(<Settings
            tab={section}
            game={game}
            onCheckUpdate={checkUpdate}
            onDirty={onSettingsDirty}
            onSaved={() => {
              void detectGame();
              void refresh();
            }}
          >{section === SECTIONS[0] && <MovePc />}</Settings>)
        ) : view === "skins" || view === "friends" ? (
          <Suspense fallback={null}><Skins key={view} team={view === "friends"} mods={installed} groups={groups} known={known} contents={contents} gameFound={!!game} onToggle={toggle} onToggleForeign={toggleForeign} onAlbum={() => setView("album")} onCity={() => setView("city")} onCreeps={() => setView("creeps")} onGoCatalog={() => setView("catalog")} onFind={(text) => { setSearch((x) => ({ text, n: x.n + 1 })); setView("catalog"); }} onChanged={() => (markChanged(), void refresh())} /></Suspense>
        ) : view === "city" ? (
          <Suspense fallback={null}><><City onBack={() => setView("skins")} /><OwnFiles /></></Suspense>
        ) : view === "creeps" ? (
          <Suspense fallback={null}><Creeps mods={installed} foreign={foreign} onBack={() => setView("skins")} onInstallFile={installFromFile} onChanged={() => { markChanged(); void refresh(); }} /></Suspense>
        ) : view === "album" ? (
          <Suspense fallback={null}><Album mods={installed} foreign={foreign} groups={groups} known={known} contents={contents} queue={queue} installedIds={installedIds} queuedIds={queuedModIds} onOpen={setOpen} onFind={(text) => { setSearch((x) => ({ text, n: x.n + 1 })); setView("catalog"); }} onBack={() => setView("skins")} onChanged={() => { markChanged(); void refresh(); void loadQueue(); }} onSay={(text, failed) => setActivity(failed?.length ? { kind: "error", text: failed.join("; ") } : { kind: "ok", text })} /></Suspense>
        ) : view === "stats" ? (
          <Stats onFind={(text) => { setSearch((x) => ({ text, n: x.n + 1 })); setView("catalog"); }} />
        ) : view === "crosshair" ? (
          setup(<CrosshairPage gameFound={!!game} gameRunning={running} />)
        ) : view === "moments" ? (
          setup(<MomentsPage gameFound={!!game} gameRunning={running} onModInstalled={() => (markChanged(), void refresh())} />)
        ) : view === "performance" ? (
          setup(<><Performance /><HeavyMods mods={installed} busy={busy} onOff={(ids) => bulkToggle(ids, [], false)} /></>)
        ) : view === "fixes" ? (
          setup(
          <Fixes
            onSwitch={bulkToggle}
            onRemove={bulkRemove}
            game={game}
            compat={compat}
            mods={installed}
            contents={contents}
            report={modReport}
            checking={checkingMods}
            busy={busy}
            onCheckUpdates={() => void checkMods(true)}
            onUpdate={(id) => void updateMod(id)}
            onUpdateMany={(ids) => void bulkUpdate(ids, [])}
            onDisable={parkAndDisable}
            gameRunning={running}
            onPlay={() => void launchGame()}
            bisect={bisect}
            groups={groups}
            known={known}
            onChanged={() => {
              void refresh();
            }}
          />
          )
        ) : view === "community" ? (
          <>
          <Community tabs={buildTabs} builds={profiles} request={publish} onRequestDone={() => setPublish(null)} onInstalled={() => void refresh()} />
          <Collections profiles={profiles} busy={busy} onImportCode={importProfileCode} />
          </>
        ) : view === "profiles" ? (
          <>
          <Profiles
            tabs={buildTabs}
            installed={installed}
            profiles={profiles}
            busy={busy}
            launch={launch}
            onInstallMissing={installMissing}
            changed={changed}
            startNew={newBuild}
            onStarted={onNewStarted}
            onLaunch={setBuildLaunch}
            onApplyLoose={applyLoose}
            onRemoveLoose={removeLoose}
            onCreate={createProfile}
            onApply={(p) => applyProfile(p)}
            onUpdate={updateProfile}
            onPublish={(p, packId) => {
              setPublish({ profileId: p.id, title: p.name, packId });
              setView("community");
            }}
            onRename={renameProfile}
            onDelete={deleteProfile}
            onGoLibrary={() => setView("library")}
            onExport={exportProfile}
            onImport={importProfile}
            onCopyCode={copyProfileCode}
            onSwitch={(p, m, on) => void switchInBuild(p, m, on)}
            onImportCode={importProfileCode}
            onOpen={setOpen}
            onAlbum={() => setView("album")}
          />
          </>
        ) : (
          <Library
            mods={installed}
            groups={groups}
            known={known}
            contents={contents}
            last={last}
            busy={busy}
            onToggle={toggle}
            onToggleForeign={toggleForeign}
            onRemove={remove}
            onUndo={undo}
            onImportDmm={() => setDmmOpen(true)}
            onInstallFile={installFromFile}
            onReorder={reorder}
            onOpen={setOpen}
            attention={quietAttention}
            report={modReport}
            checking={checkingMods}
            onCheck={() => {
              void checkMods(true);
              if (game) void compat.scan();
            }}
            onUpdate={(id) => void updateMod(id)}
            onVersions={(id, name) => setVersionsOf({ id, name })}
            onUpdateForeign={(id, name) => void updateForeign(id, name)}
            onBulkUpdate={(ids, foreignMods) => void bulkUpdate(ids, foreignMods)}
            onGoCatalog={() => setView("catalog")}
            compat={compat}
            gameFound={!!game}
            gameRunning={running}
            onBulkToggle={bulkToggle}
            onBulkRemove={bulkRemove}
          />
        )}
        </ErrorBoundary>
      </main>
      </div>

      </div>

      <TooltipLayer />
      <Leave>
        {dropping && (
          <div className="drop-veil" role="status">
            <div>
              <Icon name="downloads" size={34} />
              <b>{t("library.dropTitle")}</b>
              <span>{t("library.dropText")}</span>
            </div>
          </div>
        )}
      </Leave>
      <Leave>{dmmOpen && <DmmImport onClose={() => setDmmOpen(false)} onImport={importDmm} />}</Leave>
      <Leave>{feedbackOpen && <Feedback build={game?.build_id ?? null} onClose={() => setFeedbackOpen(false)} />}</Leave>
      {gameId === "deadlock" && view === "catalog" && <Compare installed={installedIds} busy={busy} onInstall={(m) => void quickInstall(m)} onOpen={setOpen} />}
      {open && <ModDrawer mod={open} installed={installedIds.has(open.id)} queued={queuedModIds.has(open.id)} busy={busy} has={(id) => installedIds.has(id)} onOpen={setOpen} onClose={() => setOpen(null)} onInstall={installFile} manage={manageOf(open)} />}
      <Leave>{versionsOf && <VersionDialog mod={versionsOf} locked={running} onPick={(v, newest) => switchVersion(versionsOf, v, newest)} onClose={() => setVersionsOf(null)} />}</Leave>
      <Leave>
      {pick && (
        <>
          <div className="scrim" onClick={() => setPick(null)} />
          <div className="modal-wrap" onClick={() => setPick(null)}>
            <Dialog className="pick" label={t("library.pickTitle", { name: pick.name })} onClose={() => setPick(null)}>
              <h2 className="pick-title">{t("library.pickTitle", { name: pick.name })}</h2>
              <p className="note">{t(pick.modId != null ? "library.pickOwnText" : "library.pickText")}</p>
              <ul className="pick-list">
                {pick.files.map((f) => (
                  <li key={f.id}>
                    <button className="btn" onClick={() => void (pick.modId != null ? updateMod(pick.modId, f.id) : updateForeign(pick.remoteId, pick.name, f.id))}>
                      <span className="pick-name">{f.name}</span>
                      <span className="pick-size">{formatBytes(f.size)}</span>
                    </button>
                  </li>
                ))}
              </ul>
              {pick.modId != null && (
                <button
                  className="btn btn-quiet"
                  onClick={() => {
                    const offer = modReport?.updates.find((u) => u.mod_id === pick.modId);
                    if (offer) skipUpdate(offer);
                    setModReport((r) => (r ? { ...r, updates: r.updates.filter((u) => u.mod_id !== pick.modId) } : r));
                    setPick(null);
                  }}
                >
                  {t("library.pickKeep")}
                </button>
              )}
              <button className="btn btn-quiet" onClick={() => setPick(null)}>
                {t("library.cancel")}
              </button>
            </Dialog>
          </div>
        </>
      )}
      </Leave>
      <Activity state={installing && !update ? { kind: "progress", text: t("update.auto", { version: installing }), pct: updatePct != null && updatePct >= 0 ? updatePct : null } : activity} onDismiss={() => setActivity(null)} />
      {confirm && <Confirm state={confirm} onCancel={() => setConfirm(null)} />}
      <SquadGate
        news={friendsNews}
        onClose={() => setFriendsNews(null)}
        onPlay={() => {
          setFriendsNews(null);
          void launchGame(true, true);
        }}
        onChanged={() => (markChanged(), void refresh())}
      />
      <LinkInstall
        onSquad={(id) => {
          openSquad(id);
          if (gameId !== "deadlock") chooseGame("deadlock");
          setView("friends");
        }}
        onInstalled={() => void refresh()} onFile={installFile} />
    </div>
  );
}
