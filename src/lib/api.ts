import { invoke } from "@tauri-apps/api/core";

export type GameInstall = { root: string; addons_dir: string; gameinfo: string; build_id: string | null };

export type Mod = {
  source: string;
  id: string;
  name: string;
  author: string | null;
  category: string | null;
  thumbnail: string | null;
  version: string | null;
  likes: number;
  views: number;
  updated_at: number;
  page_url: string;
  /** The catalog marks the mod as 18+. */
  nsfw?: boolean;
  /** A recording to listen to (sounds only). */
  audio?: string | null;
};
export type Page = { items: Mod[]; total: number; page: number; has_more: boolean; cached_at: number | null };
export type Category = { id: number; name: string; item_count: number; has_children: boolean; icon: string | null };
export type Sort = "default" | "newest" | "latest_modified" | "most_liked" | "most_viewed";

export type ModFile = { id: string; name: string; size: number; url: string; md5: string | null; av_clean: boolean };
export type ModDetails = {
  summary: Mod;
  description_html: string | null;
  downloads: number | null;
  images: string[];
  files: ModFile[];
  /** Earlier versions the author archived. */
  old_files?: ModFile[];
  /** Other mods the author says this one needs. */
  needs?: { id: string; name: string }[];
  cached_at: number | null;
};

export type Overlap = { path: string; with_addon: string; identical: boolean; other_disabled: boolean };
export type InstallResult = { mod_id: number; name: string; slot: number; overlaps: Overlap[] };
export type InstalledFile = { name: string; size: number; present: boolean; enabled: boolean };
export type InstalledMod = {
  id: number;
  source: string | null;
  name: string;
  version: string | null;
  remote_id: string | null;
  slot: number | null;
  /** Switched off and without a slot of its own: it gets one when switched on. */
  parked?: boolean;
  enabled: boolean;
  game_build: string | null;
  files: InstalledFile[];
};
export type ModUpdate = { mod_id: number; name: string; installed_version: string | null; latest_version: string | null; file_name: string; newest_file_id: string; choices: ModFile[] };
/** A version an installed mod can be switched to. `copy` names the kept files, which need no download. */
export type ModVersion = { file: ModFile | null; copy: string | null; version: string | null; size: number; at: number; archived: boolean; current: boolean };
export type ModVersions = { list: ModVersion[]; newest_file_id: string | null; offline: boolean };
export type UpdateReport = { updates: ModUpdate[]; checked: number; failed: number; offline: boolean };
export type ProfileMod = {
  source: string;
  remote_id: string;
  name: string;
  version: string | null;
  enabled: boolean;
  position: number;
  installed: boolean;
  /** The file the author of an imported build had. */
  file_id?: string;
};
/** What came of an import, and what the build held besides the mods taken over. */
export type ImportedBuild = { id: number; skipped: string[]; variants: string[]; settings: boolean };
export type Profile = { id: number; name: string; active: boolean; mods: ProfileMod[] };
export type ApplyResult = { enabled: number; disabled: number; missing: Omit<ProfileMod, "installed">[] };

export type KindKey = "models" | "textures" | "sounds" | "interface" | "effects" | "maps" | "scripts" | "other";
export type KindCount = { kind: KindKey; count: number; bytes: number };
export type HeroHit = { code: string; name: string; files: number };
/** A skin that is looked at before it is installed; `addon` is what the 3D viewer asks for. */
export type TrySkin = { addon: string; file: string; heroes: HeroHit[] };
/** What an addon contains, worked out from the file paths inside its VPK. */
export type Content = {
  total_files: number;
  total_bytes: number;
  kinds: KindCount[];
  heroes: HeroHit[];
  /** Heroes whose model the files replace (skins), unlike voice packs or particles that only name a hero. */
  model_heroes?: HeroHit[];
  sample: string[];
  folders: [string, number][];
};
export type AddonContent = { name: string; content: Content };
export type ForeignAddon = { name: string; size: number; entries: number | null; error: string | null; content: Content | null; remote_id: string | null; enabled: boolean; installed_at: number | null };
export type LastAction = { kind: string; mod_name: string | null };
export type ProgressEvent = { stage: "download" | "install"; downloaded: number; total: number | null };

/** Two enabled mods with different copies of the same files; names are file names in the addons folder. */
export type ConflictPair = { winner: string; loser: string; count: number; files: string[] };
export type LibraryStats = { foreign: number; disk_bytes: number; conflicts: number };
export type QueueState = "queued" | "downloading" | "paused" | "installing" | "done" | "failed" | "cancelled";
export type QueueRow = {
  id: number;
  remote_id: string;
  name: string;
  file_name: string;
  state: QueueState;
  downloaded: number;
  total: number | null;
  error: string | null;
  slot: number | null;
  overlaps: number | null;
};

export type HistoryEntry = { at: number; kind: "install" | "update"; name: string; file: string | null; state: "done" | "failed"; detail: string | null };

export type ProxyMode = "system" | "none" | "custom";
export type SettingsView = {
  proxy: { mode: ProxyMode; kind: "http" | "https" | "socks5"; host: string; port: number; username: string | null; has_password: boolean };
  mirrors: string[];
  game_path: string | null;
  check_updates: boolean;
  update_endpoints: string[];
};
export type UpdateInfo = { version: string; current: string; notes: string | null };
export type DiagStep = { name: "url" | "dns" | "tcp" | "http"; state: "ok" | "failed" | "skipped"; ms: number | null; detail: string | null };
export type Verdict = "ok" | "dns_failed" | "tcp_failed" | "tls_failed" | "proxy_failed" | "http_failed" | "bad_url";
export type HostReport = { url: string; host: string; steps: DiagStep[]; verdict: Verdict };

export type GamePrefs = {
  novid: boolean;
  console: boolean;
  high_priority: boolean;
  api: "default" | "dx11" | "vulkan";
  window: "default" | "windowed" | "fullscreen";
  extra: string;
  fps_max: number;
  vsync: "default" | "on" | "off";
  show_fps: boolean;
  no_focus_sleep: boolean;
  /** Absent in launch settings saved by older versions. */
  exec_autoexec?: boolean;
};
export type Finding = { kind: string; severity: "error" | "warn" | "info"; items: string[]; fix: "patch_gameinfo" | "disable" | "clean_temp" | "comment_autoexec" | null };

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Calls a Tauri command. In a plain browser (design preview) it falls back to sample data. */
export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) return invoke<T>(cmd, args);
  if (import.meta.env.DEV) {
    const { mockInvoke } = await import("./mock");
    return mockInvoke<T>(cmd, args);
  }
  throw new Error("Tauri runtime is not available");
}

export const isTauri = inTauri;
