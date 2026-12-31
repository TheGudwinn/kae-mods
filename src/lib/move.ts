import { call } from "./api.ts";

/** Settings of the launcher that mean the same on another computer. Numbers of installed mods do not. */
export const CARRIED = ["kae.favMods", "kae.favHeroes", "kae.crosshairs", "kae.nsfw", "kae.soundVolume", "kae.translate", "kae.autoFix", "kae.background", "kae.forYou"];

export type MoveFile = { kind: "kae-move"; local: Record<string, string>; builds: { name: string; code: string }[]; autoexec: string };

export function readMove(text: string): MoveFile {
  const f = JSON.parse(text) as Partial<MoveFile> | null;
  if (!f || f.kind !== "kae-move" || !f.local || !Array.isArray(f.builds)) throw new Error("not_a_move_file");
  const local = Object.fromEntries(Object.entries(f.local).filter(([k, v]) => CARRIED.includes(k) && typeof v === "string"));
  return { kind: "kae-move", local, builds: f.builds.filter((b) => typeof b?.code === "string" && typeof b?.name === "string"), autoexec: typeof f.autoexec === "string" ? f.autoexec : "" };
}

/** Everything a new computer needs: the builds, what is switched on now as one more build, the settings. */
export async function pack(nowName: string): Promise<MoveFile> {
  const builds: MoveFile["builds"] = [];
  const temp = await call<number>("create_profile", { name: nowName });
  try {
    for (const p of await call<{ id: number; name: string }[]>("list_profiles")) builds.push({ name: p.name, code: await call<string>("profile_code", { id: p.id }) });
  } finally {
    await call("delete_profile", { id: temp });
  }
  const local = Object.fromEntries(CARRIED.flatMap((k) => (localStorage.getItem(k) === null ? [] : [[k, localStorage.getItem(k)!]])));
  const autoexec = await call<string>("autoexec_read").catch(() => "");
  return { kind: "kae-move", local, builds, autoexec };
}

/** Puts a move file in place. Nothing is installed: the builds say which mods are missing. */
export async function unpack(file: MoveFile) {
  let builds = 0;
  for (const b of file.builds) builds += await call("import_profile_code", { code: b.code }).then(() => 1, () => 0);
  for (const [k, v] of Object.entries(file.local)) localStorage.setItem(k, v);
  let autoexec = true;
  if (file.autoexec.trim()) {
    const was = await call<string>("autoexec_read").catch(() => "");
    autoexec = await call("autoexec_write", { text: file.autoexec, was }).then(() => true, () => false);
  }
  return { builds, of: file.builds.length, autoexec };
}
