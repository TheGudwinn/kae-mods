// Mods picked to be looked at side by side: kept while the launcher runs.
import { useSyncExternalStore } from "react";
import type { Mod } from "../../lib/api";

export const LIMIT = 3;
type State = { list: Mod[]; marking: boolean; open: boolean };
let state: State = { list: [], marking: false, open: false };
const heard = new Set<() => void>();
const set = (next: Partial<State>) => {
  state = { ...state, ...next };
  heard.forEach((f) => f());
};

export const compare = {
  use: () => useSyncExternalStore((f) => (heard.add(f), () => void heard.delete(f)), () => state),
  toggle: (m: Mod) => {
    const has = state.list.some((x) => x.id === m.id);
    if (has) set({ list: state.list.filter((x) => x.id !== m.id) });
    else if (state.list.length < LIMIT) set({ list: [...state.list, m] });
  },
  marking: (on: boolean) => set(on ? { marking: true } : { marking: false, list: [] }),
  open: (open: boolean) => set({ open }),
};
