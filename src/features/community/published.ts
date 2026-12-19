// Which local build went to the catalog as which entry, so it can be updated with one button.
const KEY = "kae.publishedBuilds";

export function publishedBuilds(): Record<number, string> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<number, string>;
  } catch {
    return {};
  }
}

export function rememberPublished(profileId: number, packId: string) {
  localStorage.setItem(KEY, JSON.stringify({ ...publishedBuilds(), [profileId]: packId }));
}

export function forgetPublished(packId: string) {
  localStorage.setItem(KEY, JSON.stringify(Object.fromEntries(Object.entries(publishedBuilds()).filter(([, v]) => v !== packId))));
}
