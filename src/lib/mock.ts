// Development-only sample data so the UI can be previewed in a regular browser.
import { albumContents, albumInstalled, albumMod } from "../features/album/mock";
import { looksMock } from "./looks.mock";
import { squadMock } from "../features/squad/squad.mock";
import type { AddonContent, Content, InstalledMod, Mod, ModDetails, QueueRow, SettingsView } from "./api";

let creeps: unknown = {};
const city: Record<string, string | null> = {};

const img = "https://images.gamebanana.com/img/ss/mods/";
const mk = (id: number, name: string, author: string, category: string, likes: number, views: number, thumb: string): Mod => ({
  source: "gamebanana",
  id: String(id),
  name,
  author,
  category,
  thumbnail: thumb ? `${img}530-90_${thumb}` : null,
  version: "1.0",
  likes,
  views,
  updated_at: 1794371049,
  page_url: `https://gamebanana.com/mods/${id}`,
});

const MODS: Mod[] = [
  mk(650634, "QOL Lock [INSTANT SAVE/LOAD UPDATE]", "civo", "Quality of Life/Fixes", 307, 236549, "6995649268824.jpg"),
  mk(664041, "Enhanced QuickBuy", "northwind", "HUD", 211, 98211, ""),
  mk(671416, "Old Ability Icons Restored", "mara_k", "HUD", 154, 61804, ""),
  mk(698127, "Cynthia as Silver HUD", "lowtide", "Skins", 98, 40112, ""),
  mk(725413, "4:3 Stretched HUD Fix (Healthbar + Shop)", "pk4", "HUD", 76, 25560, ""),
  mk(694343, "Vindicta Minimal Scope Crosshair", "ashgrove", "Gameplay Modifications", 64, 19907, ""),
];

const INSTALLED: InstalledMod[] = [
  {
    id: 3,
    source: "gamebanana",
    name: "QOL Lock [INSTANT SAVE/LOAD UPDATE]",
    version: "4.0.5",
    remote_id: "650634",
    slot: 1,
    enabled: true,
    game_build: "26546669",
    files: [{ name: "ddmm3_pak01_dir.vpk", size: 10116149, present: true, enabled: true }],
  },
  {
    id: 7,
    source: "gamebanana",
    name: "Old Ability Icons Restored",
    version: "1.2",
    remote_id: "671416",
    slot: 2,
    enabled: true,
    game_build: "26401200",
    files: [{ name: "ddmm7_pak02_dir.vpk", size: 2318004, present: true, enabled: true }],
  },
  {
    id: 8,
    source: "gamebanana",
    name: "Vindicta Minimal Scope Crosshair",
    version: "1.0",
    remote_id: "694343",
    slot: 4,
    parked: true,
    enabled: false,
    game_build: "26546669",
    files: [{ name: "kae8_pak04_dir.vpk", size: 5_000_000, present: true, enabled: false }],
  },
];

let settings: SettingsView = {
  proxy: { mode: "system", kind: "http", host: "", port: 0, username: null, has_password: false },
  mirrors: ["https://gamebanana.com"],
  game_path: null,
  check_updates: true,
  update_endpoints: ["https://github.com/example/deadlock-mm/releases/latest/download/latest.json"],
};

const hud: Content = {
  total_files: 64,
  total_bytes: 10116149,
  kinds: [
    { kind: "interface", count: 58, bytes: 612_000 },
    { kind: "textures", count: 6, bytes: 9_504_149 },
  ],
  heroes: [],
  sample: ["panorama/layout/hud/hud_ability_bar.vxml_c", "panorama/styles/hud/ability_bar.vcss_c", "panorama/images/hud/lock.vtex_c"],
  folders: [["panorama", 58], ["materials", 6]],
};
const icons: Content = {
  total_files: 31,
  total_bytes: 2318004,
  kinds: [{ kind: "textures", count: 31, bytes: 2_318_004 }],
  heroes: [],
  sample: ["materials/hud/ability_icons/abrams_1.vtex_c", "materials/hud/ability_icons/haze_1.vtex_c"],
  folders: [["materials", 31]],
};
const skin = (name: string, code: string): Content => ({
  total_files: 412,
  total_bytes: 67_069_166,
  kinds: [
    { kind: "textures", count: 268, bytes: 51_000_000 },
    { kind: "models", count: 96, bytes: 14_200_000 },
    { kind: "effects", count: 48, bytes: 1_869_166 },
  ],
  heroes: [{ code, name, files: 380 }],
  sample: [`models/heroes_wip/${code}/${code}.vmdl_c`, `models/heroes_wip/${code}/${code}_arms.vmdl_c`, `materials/models/heroes_wip/${code}/body_color.vtex_c`],
  folders: [["materials", 268], ["models", 96], ["particles", 48]],
});
const CONTENTS: AddonContent[] = [
  { name: "ddmm3_pak01_dir.vpk", content: hud },
  { name: "ddmm7_pak02_dir.vpk", content: icons },
];

const QUEUE: QueueRow[] = [
  { id: 1, remote_id: "698127", name: "Cynthia as Silver HUD", file_name: "cynthia_silver_hud.zip", state: "downloading", downloaded: 14_300_000, total: 41_000_000, error: null, slot: null, overlaps: null },
  { id: 2, remote_id: "725413", name: "4:3 Stretched HUD Fix (Healthbar + Shop)", file_name: "hud43_fix.rar", state: "queued", downloaded: 0, total: 3_200_000, error: null, slot: null, overlaps: null },
  { id: 3, remote_id: "694343", name: "Vindicta Minimal Scope Crosshair", file_name: "vindicta_scope.7z", state: "paused", downloaded: 1_100_000, total: 5_000_000, error: null, slot: null, overlaps: null },
  { id: 4, remote_id: "664041", name: "Enhanced QuickBuy", file_name: "quickbuy.zip", state: "failed", downloaded: 0, total: 900_000, error: "cannot read archive: bad zip", slot: null, overlaps: null },
  { id: 5, remote_id: "650634", name: "QOL Lock [INSTANT SAVE/LOAD UPDATE]", file_name: "qollock_405.zip", state: "done", downloaded: 10_116_149, total: 10_116_149, error: null, slot: 1, overlaps: 1 },
];

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

let mockPatched = typeof location !== "undefined" && location.search.includes("patched");
let mockBroken = typeof location !== "undefined" && location.search.includes("broken"); // a game without gameinfo.gi: ?broken
const mockEmpty = typeof location !== "undefined" && location.search.includes("empty"); // a fresh install without mods: ?empty
const mockForeignState: Record<string, boolean> = {};
let mockPrefs = { novid: false, console: false, high_priority: false, api: "default", window: "default", extra: "", fps_max: 0, vsync: "default", show_fps: false, no_focus_sleep: false };
let mockBuilds = [
  {
    id: 1,
    name: "Рейтинг",
    active: true,
    mods: [
      { source: "gamebanana", remote_id: "650634", name: "QOL Lock [INSTANT SAVE/LOAD UPDATE]", version: "4.0.5", enabled: true, position: 0, installed: true },
      { source: "gamebanana", remote_id: "671416", name: "Old Ability Icons Restored", version: "1.2", enabled: false, position: 1, installed: true },
    ],
  },
  {
    id: 2,
    name: "Со скинами",
    active: false,
    mods: [
      { source: "gamebanana", remote_id: "650634", name: "QOL Lock [INSTANT SAVE/LOAD UPDATE]", version: "4.0.5", enabled: true, position: 0, installed: true },
      { source: "gamebanana", remote_id: "698127", name: "Cynthia as Silver HUD", version: "1.0", enabled: true, position: 1, installed: false },
    ],
  },
];
// "?many": fifty mods in a build and a dozen of builds
if (typeof location !== "undefined" && location.search.includes("many")) {
  const mods = Array.from({ length: 50 }, (_, i) => ({ ...mockBuilds[0].mods[i % mockBuilds[0].mods.length], remote_id: `9${i}`, name: `Мод номер ${i + 1}`, installed: i % 9 !== 0, enabled: i % 4 !== 0 }));
  mockBuilds = [...mockBuilds, ...Array.from({ length: 10 }, (_, i) => ({ id: 100 + i, name: i ? `Сборка ${i + 1}` : "Очень большая сборка с длинным названием для проверки", active: false, mods: mods.slice(0, i ? i * 5 : 50) }))];
}
// the undo journal of the preview: the state of the mods before every change
type Shot = { installed: typeof INSTALLED; foreign: Record<string, boolean>; kind: string };
const mockJournal: Shot[] = [];
const JOURNALED: Record<string, string> = { set_mod_enabled: "toggle", set_foreign_enabled: "foreign", uninstall_mod: "uninstall", reorder_mods: "reorder", apply_profile: "profile" };
let mockFriends = false;
let mockSigned = false;
let mockForeign = true; // design preview: another manager's set is in gameinfo.gi until the user presses Fix

const SOUNDS: Mod[] = ["Drifter Flow", "Silver Ult", "Headshot Bell"].map((name, i) => ({
  source: "gamebanana", id: `s${83198 + i}`, name, author: "northwind", category: i ? "Abilities" : "Killsounds", thumbnail: null, version: null, likes: 65 - i, views: 900, updated_at: 1_770_000_000,
  page_url: `https://gamebanana.com/sounds/${83198 + i}`, nsfw: i === 1, audio: "https://files.gamebanana.com/preview/sounds/drifter_flow_sample.mp3",
}));

INSTALLED.push(...albumInstalled());

export async function mockInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  await wait(120);
  const r = (v: unknown) => v as T;
  if (JOURNALED[cmd]) mockJournal.push({ installed: INSTALLED.map((m) => ({ ...m })), foreign: { ...mockForeignState }, kind: JOURNALED[cmd] });
  switch (cmd) {
    case "player_search":
      return r([1, 2, 3].map((i) => ({ account_id: 453454900 + i, personaname: `${args?.query}${i > 1 ? ` ${i}` : ""}` })));
    case "pack_api": {
      const author = { id: 1, name: "Player", avatar: null };
      const pack = { id: "p1", title: "Чистый HUD и скины", author, cover: null, heroes: ["Haze", "Bebop", "Mina"], modCount: 4, likes: 41, installs: 230, comments: 1 };
      if (!String(args?.path).startsWith("/api/packs/p1")) return r({ items: [pack], heroes: pack.heroes, hasMore: false });
      const mods = ["Enhanced QuickBuy", "Old Ability Icons Restored", "Cynthia as Silver HUD"].map((name, i) => ({ id: String(i + 1), fileId: null, name, version: "1.0", hero: null, category: "HUD", thumbnail: null as string | null }));
      mods.push({ id: "s81950", fileId: null, name: "Minecraft XP Trooper/Creep Killsound", version: "1.0", hero: null, category: "Killsound", thumbnail: null });
      return r({ ...pack, description: "Мой набор для ранговых игр: читаемый интерфейс и несколько скинов", mods, liked: false, mine: false, commentList: [{ id: 1, author, body: "Отличная сборка", createdAt: 1797800000, canDelete: false }] });
    }
    case "mc_instances":
      return r([
        { id: "a", name: "Выживание", mc_version: "1.21.4", loader: "fabric", loader_version: "0.16.9", memory_mb: 4096, memory_custom: false, java_path: null, extra_args: "", last_played: 1797900000, created: 1797000000, play_secs: 45200, debug_console: false },
        { id: "b", name: "Техника", mc_version: "1.20.1", loader: "forge", loader_version: "47.3.0", memory_mb: 6144, memory_custom: false, java_path: null, extra_args: "", last_played: 1797500000, created: 1796000000, play_secs: 8100, debug_console: false },
      ]);
    case "mc_config":
      return r({ has_curseforge_key: false, account_name: "Player", ms_name: null, ms_ready: false });
    case "mc_game_versions":
      return r([{ id: "1.21.4", kind: "release", released: "2026-12-03" }]);
    case "mc_search":
      return r({ total: 4, hits: ["Sodium", "Iris Shaders", "Lithium", "Mod Menu"].map((title, i) => ({ provider: "modrinth", id: String(i), slug: String(i), title, description: "Описание мода для предпросмотра", icon: null, downloads: 4200000 - i * 700000, author: "author", kind: "mod" })) });
    case "mc_root":
      return r({ path: "D:\\Games\\KaeMods\\minecraft", is_default: true });
    case "mc_system_memory":
      return r(16384);
    case "mc_covers":
      return r({});
    case "mc_running":
    case "mc_installed":
      return r([]);
    case "apply_fix":
      mockPatched = false;
      return r({ changed: 1 });
    case "mods_blocked": // design preview of a game patch: open the page with ?patched
      return r(mockPatched ? { kind: "gameinfo_unpatched", severity: "error", items: [], fix: "patch_gameinfo" } : null);
    case "launch_vanilla":
      return r("");
    case "game_running":
      return r(false);
    case "verify_game_files":
      mockBroken = false;
      return r(null);
    case "detect_game":
      if (mockBroken) throw "game_files_missing";
      return r({ root: "D:\\SteamLibrary\\steamapps\\common\\Deadlock", addons_dir: "", gameinfo: "", build_id: "26546669" });
    case "list_categories":
      if (args?.parent === 2) {
        const heroes = ["Abrams", "Apollo", "Bebop", "Billy", "Calico", "Celeste", "Doorman", "Drifter", "Dynamo", "Grey Talon", "Haze", "Holliday", "Infernus", "Ivy", "Kelvin", "Lady Geist", "Lash", "McGinnis", "Mina", "Mirage", "Mo & Krill", "Paige", "Paradox", "Pocket", "Seven", "Shiv", "Sinclair", "Victor", "Vindicta", "Viscous", "Vyper", "Warden", "Wraith", "Yamato"];
        return r(heroes.map((name, i) => ({ id: 100 + i, name, item_count: 200 - i * 4, has_children: false, icon: null })));
      }
      if (args?.sounds) return r([{ id: 6270, name: "Abilities", item_count: 3063, has_children: false, icon: null }, { id: 5843, name: "Killsounds", item_count: 88, has_children: false, icon: null }, { id: 5815, name: "Other/Misc", item_count: 888, has_children: false, icon: null }]);
      if (args?.parent === 1) return r([{ id: 201, name: "Crosshairs", item_count: 120, has_children: false, icon: null }, { id: 202, name: "Health bars", item_count: 90, has_children: false, icon: null }]);
      return r([
        { id: 1, name: "HUD", item_count: 865, has_children: true, icon: null },
        { id: 2, name: "Skins", item_count: 2210, has_children: true, icon: null },
        { id: 3, name: "Quality of Life/Fixes", item_count: 140, has_children: false, icon: null },
      ]);
    case "perf_fix_foreign":
      mockForeign = false;
      return r({ applied: null, name: null, settings: 0, foreign: false });
    case "perf_details":
      return r([["cl_ragdoll_limit", "10"], ["lb_ssss_samples", "7"]]);
    case "perf_state": {
      return r({
        ready: [["kae-frames", 11], ["kae-weak", 16], ["kae-fights", 6], ["kae-memory", 5], ["kae-picture", 10]].map(([id, settings]) => ({ id, name: id, settings, skipped: 0 })),
        presets: [
          { id: "own-1", name: "More frames", settings: 96, skipped: 0 },
          { id: "own-2", name: "Nice picture", settings: 41, skipped: 3 },
        ],
        status: { applied: null, name: null, settings: 0, foreign: mockForeign },
      });
    }
    case "search_mods":
      if ((args?.query as { sounds?: boolean } | undefined)?.sounds) return r({ items: SOUNDS, total: SOUNDS.length, page: 1, has_more: false, cached_at: null });
      return r({ items: MODS, total: 6062, page: 1, has_more: true, cached_at: null });
    case "mod_details": {
      const m = [...MODS, ...SOUNDS].find((x) => x.id === args?.id) ?? albumMod(args?.id, MODS) ?? MODS[0];
      const d: ModDetails = {
        summary: m,
        description_html: "<p>Sample description for the design preview.</p>",
        downloads: 202826,
        images: m.thumbnail ? [m.thumbnail] : [],
        files: [
          { id: "1", name: "qollock_405_16october.zip", size: 10116149, url: "", md5: "8901a2ab494ba23669b4f18533651830", av_clean: true },
          { id: "2", name: "alt_version.rar", size: 4412009, url: "", md5: null, av_clean: false },
        ],
        needs: m.id === MODS[0].id ? [{ id: MODS[1].id, name: MODS[1].name }, { id: MODS[2].id, name: MODS[2].name }] : [],
        cached_at: null,
      };
      return r(d);
    }
    case "list_installed":
      return r(mockEmpty ? [] : INSTALLED.map((m) => ({ ...m })));
    case "set_mod_enabled": {
      const m = INSTALLED.find((x) => x.id === args?.id);
      if (m) m.enabled = !!args?.enabled;
      return r(undefined);
    }
    case "uninstall_mod":
      INSTALLED.splice(0, INSTALLED.length, ...INSTALLED.filter((m) => m.id !== args?.id));
      return r(undefined);
    case "journal_mark":
      return r(mockJournal.length);
    case "undo_range": {
      if (mockJournal.length > Number(args?.to)) throw new Error("undo_newer");
      const was = mockJournal[Number(args?.from)];
      if (was) {
        INSTALLED.splice(0, INSTALLED.length, ...was.installed);
        for (const k of Object.keys(mockForeignState)) delete mockForeignState[k];
        Object.assign(mockForeignState, was.foreign);
        mockJournal.length = Number(args?.from);
      }
      return r(undefined);
    }
    case "set_active_profile":
      mockBuilds.forEach((b) => (b.active = b.id === args?.id));
      return r(undefined);
    case "restore_profile":
      mockBuilds.forEach((b) => b.id === args?.id && (b.mods = args?.mods as typeof b.mods));
      return r(undefined);
    case "update_profile_from_current":
      mockBuilds.forEach((b) => {
        b.active = b.id === args?.id;
        if (b.active) b.mods = INSTALLED.filter((m) => m.remote_id).map((m, i) => ({ source: "gamebanana", remote_id: m.remote_id!, name: m.name, version: m.version ?? "", enabled: m.enabled, position: i, installed: true }));
      });
      return r(undefined);
    case "set_foreign_enabled": {
      for (const n of args?.files as string[]) mockForeignState[n] = !!args?.enabled;
      return r(undefined);
    }
    case "get_game_prefs":
      return r(mockPrefs);
    case "save_game_prefs":
      mockPrefs = args?.prefs as typeof mockPrefs;
      return r(mockPrefs);
    case "create_profile":
      mockBuilds.push({ id: 10 + mockBuilds.length, name: String(args?.name), active: true, mods: [] });
      mockBuilds.forEach((b, i) => (b.active = i === mockBuilds.length - 1));
      return r(mockBuilds[mockBuilds.length - 1].id);
    case "delete_profile":
      mockBuilds = mockBuilds.filter((b) => b.id !== args?.id);
      return r(undefined);
    case "rename_profile":
      mockBuilds.forEach((b) => b.id === args?.id && (b.name = String(args?.name)));
      return r(undefined);
    case "list_history":
      return r([
        { at: 1797900000, kind: "install", name: "QOL Lock [INSTANT SAVE/LOAD UPDATE]", file: "qollock_405.zip", state: "done", detail: null },
        { at: 1797800000, kind: "update", name: "Enhanced QuickBuy", file: "quickbuy.zip", state: "failed", detail: "cannot read archive: bad zip" },
      ]);
    case "list_foreign_addons":
      return r((mockEmpty ? [] : [
        // One mod, several files, all switched off (id prefix): shown as a single entry.
        { name: "569650_pak06_dir.vpk", size: 67069166, entries: 412, error: null, content: skin("Vindicta", "hornet"), remote_id: "569650", enabled: false },
        { name: "569650_pak07_dir.vpk", size: 5_900_000, entries: 40, error: null, content: hud, remote_id: "569650", enabled: false },
        { name: "pak01_dir.vpk", size: 78026643, entries: 530, error: null, content: { ...skin("Haze", "haze"), total_files: 530 }, remote_id: "659083", enabled: true },
        { name: "pak05_dir.vpk", size: 27_900_000, entries: 90, error: null, content: hud, remote_id: null, enabled: true },
        { name: "broken_pak99_dir.vpk", size: 1024, entries: null, error: "bad vpk header", content: null, remote_id: null, enabled: false },
      ]).map((f) => ({ ...f, enabled: mockForeignState[f.name] ?? f.enabled })));
    case "presence_available":
      return r(true);
    case "fetch_content":
      if (args?.kind === "partner")
        return r(JSON.stringify([1, 2, 3].map((i) => ({ id: `p${i}`, date: `2026-12-2${3 - i}`, title: `Пример поста SleepNews №${i}: что нового в Deadlock`, text: "", tag: "SleepNews" }))));
      return r(
        args?.kind === "news"
          ? JSON.stringify([
              { id: "n1", date: "2026-11-20", title: "Патч изменил камеру героев", text: "Героев: 8 · предметов: 9", tag: "Патч", url: "https://kaemods.cc/ru/news/", image: "https://kaemods.cc/news/poster/street-brawl-hotfix-12-19-2026.webp" },
              { id: "n2", date: "2026-11-18", title: "Kae Mods 0.2: диагностика после патча", text: "", tag: "Kae Mods", url: "https://kaemods.cc/ru/news/kae-mods-0-2-1/", image: "https://kaemods.cc/news/poster/kae-mods-0-2-1.webp" },
            ])
          : JSON.stringify([]),
      );
    case "recolor_state":
      return r(((args?.textures as string[]) ?? []).map((texture) => ({ texture, hue: 0, saturation: 1, brightness: 1, writable: true })));
    case "recolor_save":
      return r({ changed: true, shown: ((args?.parts as { texture: string }[]) ?? []).map((p) => p.texture), skipped: [] });
    case "crosshair_state":
      return r({ current: null, cloud: true, dmm_leftover: false });
    case "moments_state":
      return r({ on: false, kills: true, deaths: false, assists: false, mod_ready: false, mod_old: false, status: { recording: false, hardware: true, sound: true, waiting: 0, no_log: false, error: null } });
    case "moments_clips":
      return r([]);
    case "changes_banned":
      return r(String(args?.addon ?? "").includes("pak07"));
    case "ability_colors":
      return r([[[20, 95, 255], [255, 0, 0], [40, 197, 229]], [[0, 84, 255], [234, 217, 178]], [], [[0, 127, 255], [255, 63, 204]]].map((colors, i) => ({ class: `ability_${i + 1}`, colors, hue: i === 1 ? 120 : 0, saturation: 1, brightness: 1 })));
    case "ability_colors_save":
      return r({ changed: true, shown: [], skipped: [] });
    case "ability_sounds":
      return r([["pak02_dir.vpk", "pak05_dir.vpk"], ["pak05_dir.vpk"], [], []].map((addons, i) => ({ class: `ability_${i + 1}`, count: i === 2 ? 0 : 5, addons, pick: i === 1 ? "game" : null })));
    case "ability_sounds_save":
      return r({ changed: true, shown: [], skipped: [] });
    case "creeps_state":
      return r({ off: null, addon: "pak07_dir.vpk", original: { friend: "#b345ff", enemy: "#ff3027" }, mine: creeps });
    case "creeps_save":
      creeps = args?.choices ?? {};
      return r({ changed: true, shown: [], skipped: [] });
    case "creeps_hats":
      return r([]);
    case "creeps_model":
      return Promise.reject("no_model");
    case "city_state":
      return r(
        ([["theatre", 582, 828], ["theatre", 400, 1376], ["theatre", 684, 520], ["theatre", 1142, 328], ["boards", 346, 560], ["boards", 346, 560], ["signs", 484, 484], ["banners", 880, 3936]] as const).map(([group, width, height], i) => {
          const id = `${group}-${i}`;
          const original = `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><rect width="100%" height="100%" fill="hsl(${i * 47} 25% 35%)"/></svg>`)}`;
          return { id, group, width, height, original, mine: city[id] ?? null };
        }),
      );
    case "city_save":
      for (const [id, data] of Object.entries((args?.pictures ?? {}) as Record<string, string | null>)) city[id] = data && `data:image/jpeg;base64,${data}`;
      return r({ changed: true, shown: [], skipped: [] });
    case "sync_recolors":
      return r({ changed: false, shown: [], skipped: [] });
    case "run_checks":
      return r([{ kind: "autoexec_camera", severity: "warn" as const, items: [] as string[], fix: null }]);
    case "scan_compat":
      return r({ findings: [{ kind: "sound_tags_old", severity: "warn", model: "models/heroes_wip/necro/necro.vmdl_c", mods: ["pak05_dir.vpk"] }], fixed: [{ file: "pak07_dir.vpk", models: ["models/heroes_staging/archer/archer.vmdl_c"] }], kept: [{ file: "pak02_dir.vpk", models: ["models/heroes_wip/ivy/ivy.vmdl_c"] }], off: [], stuck: [], parts: [{ file: "pak07_dir.vpk", part: "camera" as const, on: true }, { file: "pak07_dir.vpk", part: "sound" as const, on: true }], data: [{ file: "pak03_dir.vpk", path: "resource/localization/citadel_heroes/citadel_heroes_english.txt", kind: "text_old" as const, missing: 25, state: "needs" as const }, { file: "pak04_dir.vpk", path: "soundevents/ui.vsndevts_c", kind: "events_old" as const, missing: 3, state: "offered" as const }, { file: "pak05_dir.vpk", path: "panorama/layout/hud.vxml_c", kind: "hud_old" as const, missing: 4, state: "needs" as const }], details: { mods_scanned: 4, hero_models: 1, models_looked_into: 1, mods_unreadable: [], skipped: [] } });
    case "describe_installed":
      return r([...CONTENTS, ...albumContents()]);
    case "portable_code":
      return r({ code: "mp1:sample", without: ["Two files"] });
    case "import_profile_code":
    case "import_profile": {
      if (cmd === "import_profile_code" && !/^(kae1|mp1):/.test(String(args?.code ?? "").trim())) throw "not_a_profile:wrong code";
      const id = Math.max(0, ...mockBuilds.map((b) => b.id)) + 1;
      const mod = (remote_id: string, name: string, file_id?: string) => ({ source: "gamebanana", remote_id, name, version: "", enabled: true, position: 0, installed: false, file_id });
      mockBuilds.push({ id, name: "Ranked (Grimoire)", active: false, mods: [mod("300", "Blue skin", "3002"), mod("500", "Two files")] });
      return r({ id, skipped: ["From Nexus"], variants: [], settings: true });
    }
    case "list_profiles":
      return r(mockBuilds.map((b) => ({ ...b })));
    case "apply_profile":
      mockBuilds.forEach((b) => (b.active = b.id === args?.id));
      {
        const build = mockBuilds.find((b) => b.id === args?.id);
        INSTALLED.forEach((m) => m.remote_id && (m.enabled = !!build?.mods.find((e) => e.remote_id === m.remote_id)?.enabled));
      }
      return r({ enabled: 1, disabled: 1, missing: [] });
    case "player_matches":
      return r(Array.from({ length: 40 }, (_, i) => ({ match_id: 9000 + i, hero_id: [1, 2, 3, 4, 6][i % 5], start_time: 1766000000 - i * 3600, game_mode: 1, match_mode: i % 3 ? 4 : 1, player_team: 0, player_kills: 5 + (i % 7), player_deaths: 3 + (i % 5), player_assists: 8, net_worth: 20000 + i * 150, abandoned_time_s: null, match_duration_s: 1800 + i * 20, match_result: i % 3 === 0 ? 1 : 0, player_match_outcome: 0, ranked_display_badge: 63, ranked_delta: i % 3 ? 12 : -9 })));
    case "account_status":
      return r(mockSigned ? { id: 1, name: "Player", avatar: null } : null);
    case "friends_on":
      return r(mockFriends);
    case "set_friends_on":
      return r(void (mockFriends = !!args?.on));
    case "friends_find":
      return r({ found: [{ id: 2, name: "Ember", avatar: null, builds: 3 }, { id: 3, name: "Юрий", avatar: null, builds: 0 }], others: ["Alex", "Borealis", "Cleo", "Дима", "Echo", "Fern", "Glitch", "Honey"].map((name, i) => ({ id: 100 + i, name })) });
    case "friend_chat":
      return r(null);
    case "friends_api":
      if (String(args?.path).endsWith("invites/")) return r(args?.method === "GET" ? { invites: [{ squad: "s1", name: "Night", count: 2, from: { id: 2, name: "Ember", avatar: null } }] } : { id: "s1" });
      if (String(args?.path).endsWith("invite/")) return r({ ok: true });
      return r({ builds: [{ id: "b1", title: "Neon Night", heroes: ["Haze", "Lash"], modCount: 6, likes: 4, installs: 12, cover: null }, { id: "b2", title: "Calm sounds", heroes: [], modCount: 3, likes: 1, installs: 2, cover: null }] });
    case "move_save":
      return r(null);
    case "move_read":
      return r(JSON.stringify({ kind: "kae-move", local: {}, builds: [], autoexec: "" }));
    case "own_files":
      return r({ sounds: [["death", false], ["enemy", true], ["ally", false]], backgrounds: [["abrams", null], ["haze", null]] });
    case "own_save":
      return r({});
    case "autoexec_read":
      return r("fps_max 240\n");
    case "autoexec_write":
      return r(String(args?.text ?? ""));
    case "shared_mods":
      return r([{ id: "600001", fileId: null, name: "Demon Coat", version: "1.2" }]);
    case "squad_api":
      return r(squadMock(String(args?.method), String(args?.path), (args?.body ?? null) as Record<string, unknown> | null));
    case "account_link":
      if (location.search.includes("offline")) throw new Error("site:offline");
      return r({ secret: "s", code: "4443CS" });
    case "account_poll":
      mockSigned = true;
      return r({ id: 1, name: "Player", avatar: null });
    case "account_logout":
      mockSigned = false;
      return r(undefined);
    case "account_sync":
      return r(true);
    case "set_account_sync":
    case "sync_library":
      return r(undefined);
    case "get_settings":
      return r(settings);
    case "save_settings": {
      const inp = (args as { input: { proxy: { mode: string; kind: string; host: string; port: number; username: string | null; password: string | null }; mirrors: string[]; game_path: string | null } }).input;
      settings = {
        proxy: {
          mode: inp.proxy.mode as "system",
          kind: inp.proxy.kind as "http",
          host: inp.proxy.host,
          port: inp.proxy.port,
          username: inp.proxy.username,
          has_password: !!inp.proxy.password || (settings.proxy.has_password && inp.proxy.password === null),
        },
        mirrors: inp.mirrors.map((m) => m.trim()).filter(Boolean),
        game_path: inp.game_path,
        check_updates: (args as { input: { check_updates: boolean } }).input.check_updates,
        update_endpoints: (args as { input: { update_endpoints: string[] } }).input.update_endpoints.map((m) => m.trim()).filter(Boolean),
      };
      return r(settings);
    }
    case "run_diagnostics":
      return r([
        {
          url: "https://gamebanana.com",
          host: "gamebanana.com",
          verdict: "ok",
          steps: [
            { name: "dns", state: "ok", ms: 14, detail: "172.67.12.8, 104.21.4.3" },
            { name: "tcp", state: "ok", ms: 31, detail: "172.67.12.8:443" },
            { name: "http", state: "ok", ms: 212, detail: "200" },
          ],
        },
        {
          url: "https://api.github.com",
          host: "api.github.com",
          verdict: "tcp_failed",
          steps: [
            { name: "dns", state: "ok", ms: 22, detail: "140.82.121.6" },
            { name: "tcp", state: "failed", ms: 8001, detail: "timeout" },
          ],
        },
      ]);
    case "reorder_mods": {
      const ids = (args as { order: number[] }).order;
      const slots = INSTALLED.map((m) => m.slot).sort((a, b) => (a ?? 0) - (b ?? 0));
      const next = ids.map((id) => INSTALLED.find((m) => m.id === id)!);
      next.forEach((m, i) => (m.slot = slots[i]));
      INSTALLED.splice(0, INSTALLED.length, ...next);
      return r(undefined);
    }
    case "check_mod_updates":
      return r({ updates: [{ mod_id: 7, name: "Old Ability Icons Restored", installed_version: "1.2", latest_version: "1.3", file_name: "old_icons_v13.zip", newest_file_id: "1", choices: [] }], checked: 2, failed: 0, offline: false });
    case "try_skin":
      return new Promise((ok) => setTimeout(() => ok([{ addon: `try:${args?.run}:skin.vpk`, file: "skin.vpk", heroes: [{ code: "necro", name: "Graves", files: 12 }] }] as T), 900));
    case "mod_versions": {
      const f = (id: string, name: string, added: number, av_clean = true) => ({ id, name, size: 10116149, url: "", md5: null, av_clean, added });
      return r({
        newest_file_id: "3",
        offline: false,
        list: [
          { file: f("3", "old_icons_v13.zip", 1766000000), copy: null, version: "1.3", size: 10116149, at: 1766000000, archived: false, current: true },
          { file: f("2", "old_icons_v12_with_a_rather_long_name_from_the_author.zip", 1764000000), copy: "update-7-1", version: "1.2", size: 9116149, at: 1764000000, archived: true, current: false },
          { file: null, copy: "update-7-0", version: "1.1", size: 8116149, at: 1763000000, archived: false, current: false },
          { file: f("1", "old_icons_v10.rar", 1762000000, false), copy: null, version: null, size: 7116149, at: 1762000000, archived: true, current: false },
        ],
      });
    }
    case "switch_version":
    case "update_mod":
      return r({ name: "Old Ability Icons Restored", slot: 2, overlaps: [] });
    case "list_queue":
      return r(QUEUE);
    case "enqueue_install":
    case "pause_download":
    case "resume_download":
    case "cancel_download":
    case "remove_download":
    case "clear_finished_downloads":
    case "pause_all_downloads":
    case "resume_all_downloads":
      return r(1);
    case "mod_conflicts":
      return r([
        { winner: "ddmm3_pak01_dir.vpk", loser: "ddmm7_pak02_dir.vpk", count: 3, files: ["panorama/images/hud/abilities/icon_a_psd.vtex_c", "panorama/images/hud/abilities/icon_b_psd.vtex_c", "panorama/styles/hud.vcss_c"] },
        { winner: "ddmm3_pak01_dir.vpk", loser: "pak05_dir.vpk", count: 1, files: ["panorama/layout/hud.vxml_c"] },
      ].filter((c) => [c.winner, c.loser].every((n) => INSTALLED.find((m) => m.files[0].name === n)?.enabled ?? mockForeignState[n] ?? true)));
    case "library_stats":
      return r({ foreign: 3, disk_bytes: 12_434_153, conflicts: 1 });
    case "app_version":
      return r("0.1.0");
    case "check_update":
      return r({ version: "0.2.0", current: "0.1.0", notes: "Порядок модов, профили, настройки сети." });
    case "install_update":
      return r(undefined);
    case "last_action":
      return r({ kind: "install", mod_name: "Old Ability Icons Restored" });
    case "install_mod":
      return r({ mod_id: 9, name: "Sample", slot: 3, overlaps: [] });
    default:
      return r(cmd.startsWith("look") ? looksMock(cmd, args) : undefined);
  }
}
