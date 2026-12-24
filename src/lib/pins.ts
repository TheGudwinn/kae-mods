import { useSyncExternalStore } from "react";
import type { UpdateReport } from "./api";

/** "Do not update": mods whose updates are not offered until the mark is taken off. */
const KEY = "kae.pinnedMods";

function read(): ReadonlySet<string> {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(KEY) ?? "[]");
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
  } catch {
    return new Set();
  }
}

let pins = read();
const listeners = new Set<() => void>();

/** Our own mods go by their id here, mods of other managers by their catalog id. */
export const ownPin = (id: number) => `own:${id}`;
export const foreignPin = (remoteId: string) => `other:${remoteId}`;

export const isPinned = (key: string) => pins.has(key);

export function setPinned(key: string, on: boolean) {
  const next = new Set(pins);
  if (on) next.add(key);
  else next.delete(key);
  pins = next;
  try {
    localStorage.setItem(KEY, JSON.stringify([...next]));
  } catch {
    /* holds until the launcher is closed */
  }
  listeners.forEach((l) => l());
}

const subscribe = (l: () => void) => {
  listeners.add(l);
  return () => void listeners.delete(l);
};

export const usePins = () => useSyncExternalStore(subscribe, () => pins);

export const withoutPinned = (r: UpdateReport, p: ReadonlySet<string>): UpdateReport => ({ ...r, updates: r.updates.filter((u) => !p.has(ownPin(u.mod_id))) });
