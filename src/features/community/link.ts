// A kaemods:// link comes from any web page, so only a list of mod numbers and a short name pass.
export interface LinkRequest {
  ids: string[];
  name: string;
}

export function parseLink(raw: string): LinkRequest | null {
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
