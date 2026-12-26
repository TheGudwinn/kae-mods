// A kaemods: link comes from any web page, so only mod and sound numbers, a file number and a short name pass.
export interface LinkRequest {
  ids: string[];
  name: string;
  /** Set by a GameBanana 1-click link: the one file of the one mod or sound to install. */
  fileId?: string;
}

/** kaemods://squad?id=…: a squad the player is already in; nothing is joined by a link. */
export function squadLink(raw: string): string | null {
  return /^kaemods:\/\/squad\/?\?id=([\w-]{1,20})$/.exec(raw.trim())?.[1] ?? null;
}

// GameBanana 1-click: kaemods:https://gamebanana.com/mmdl/<file>,Mod,<mod> or …,Sound,<sound>. The address itself is never
// downloaded from: the file is looked up by its number on the mod's page.
const ONE_CLICK = /^kaemods:https:\/\/gamebanana\.com\/mmdl\/(\d{1,9})(?:\?[^,]*)?,(Mod|Sound),(\d{1,9})$/i;

export function parseLink(raw: string): LinkRequest | null {
  const click = ONE_CLICK.exec(raw.trim());
  if (click) return { ids: [click[2].toLowerCase() === "sound" ? `s${click[3]}` : click[3]], name: "", fileId: click[1] };
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return null;
  }
  if (url.protocol !== "kaemods:" || url.host !== "install") return null;
  const ids = [...new Set((url.searchParams.get("ids") ?? "").split(",").filter((x) => /^s?\d{1,9}$/.test(x)))].slice(0, 60);
  const name = (url.searchParams.get("name") ?? "").replace(/\p{Cc}/gu, "").trim().slice(0, 80);
  return ids.length ? { ids, name } : null;
}
