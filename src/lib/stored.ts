import { useSyncExternalStore } from "react";

/** A value kept in this computer's storage and shared by every part of the page that shows it. */
export function stored<T>(key: string, initial: T, check: (v: unknown) => v is T) {
  let value = initial;
  try {
    const raw = JSON.parse(localStorage.getItem(key) ?? "null") as unknown;
    if (check(raw)) value = raw;
  } catch {
    /* storage blocked or damaged: start afresh */
  }
  const listeners = new Set<() => void>();
  const get = () => value;
  const set = (next: T | ((v: T) => T)) => {
    value = typeof next === "function" ? (next as (v: T) => T)(value) : next;
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      /* lasts until restart */
    }
    listeners.forEach((f) => f());
  };
  const subscribe = (f: () => void) => {
    listeners.add(f);
    return () => void listeners.delete(f);
  };
  return { get, set, use: () => useSyncExternalStore(subscribe, get) };
}
