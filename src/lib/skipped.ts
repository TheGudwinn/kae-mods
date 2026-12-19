import type { ModUpdate, UpdateReport } from "./api";

/** "Keep the current file": remembered per mod until the page gets something newer. */
const KEY = "kae.skippedUpdates";

function load(): Record<string, string> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}") as Record<string, string>;
  } catch {
    return {};
  }
}

export function skipUpdate(u: ModUpdate) {
  localStorage.setItem(KEY, JSON.stringify({ ...load(), [u.mod_id]: u.newest_file_id }));
}

export function withoutSkipped(r: UpdateReport): UpdateReport {
  const skipped = load();
  return { ...r, updates: r.updates.filter((u) => skipped[u.mod_id] !== u.newest_file_id) };
}
