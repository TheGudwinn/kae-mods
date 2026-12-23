// A kaemods: link comes from any web page, so only mod numbers, a file number and a short name pass.
export interface LinkRequest {
  ids: string[];
  name: string;
  /** Set by a GameBanana 1-click link: the one file of the one mod to install. */
  fileId?: string;
}

// GameBanana 1-click: kaemods:https://gamebanana.com/mmdl/<file>,Mod,<mod>. The address itself is never
// downloaded from: the file is looked up by its number on the mod's page.
const ONE_CLICK = /^kaemods:https:\/\/gamebanana\.com\/mmdl\/(\d{1,9})(?:\?[^,]*)?,Mod,(\d{1,9})$/i;

export function parseLink(raw: string): LinkRequest | null {
  const click = ONE_CLICK.exec(raw.trim());
  if (click) return { ids: [click[2]], name: "", fileId: click[1] };
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return null;
  }
  if (url.protocol !== "kaemods:" || url.host !== "install") return null;
  const ids = [...new Set((url.searchParams.get("ids") ?? "").split(",").filter((x) => /^\d{1,9}$/.test(x)))].slice(0, 60);
  const name = (url.searchParams.get("name") ?? "").replace(/\p{Cc}/gu, "").trim().slice(0, 80);
  return ids.length ? { ids, name } : null;
}
