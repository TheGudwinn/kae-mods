// What is known about the Steam friends, shared by the friends page and the top panel.
import { useSyncExternalStore } from "react";
import { call } from "../../lib/api";

export interface Found { id: number; name: string; avatar: string | null; builds: number }
export interface Friends { found: Found[]; others: { id: number; name: string; avatar?: string | null }[] }
export interface Build { id: string; title: string; heroes: string[]; modCount: number; likes: number; installs: number; cover: string | null }
export interface Invitation { squad: string; name: string; count: number; from: { id: number; name: string; avatar: string | null } }

// `on` is null until the site answered. The search is kept while the launcher runs: the site allows a limited number a day.
export interface State { me: number; on: boolean | null; friends: Friends | null; busy: boolean; error: unknown; invites: Invitation[] }

const EMPTY: State = { me: 0, on: null, friends: null, busy: false, error: null, invites: [] };
let state = EMPTY;
const heard = new Set<() => void>();
const set = (next: Partial<State>) => {
  state = { ...state, ...next };
  heard.forEach((f) => f());
};

/** Runs one request for the account `me`; an answer that comes after the account changed is dropped. */
async function act(me: number, work: () => Promise<Partial<State>>) {
  if (state.me !== me) state = { ...EMPTY, me };
  set({ busy: true, error: null });
  try {
    const next = await work();
    if (state.me === me) set({ ...next, busy: false });
  } catch (error) {
    if (state.me === me) set({ busy: false, error });
  }
}

const ask = <T>(method: string, path: string, body?: unknown) => call<T>("friends_api", { method, path: `/api/friends/${path}`, body: body ?? null });
export const friendBuilds = (id: number) => ask<{ builds: Build[] }>("GET", `${id}/`).then((r) => r.builds);
export const inviteFriend = (friend: number, squad: string) => ask<unknown>("POST", "invite/", { friend, squad });

/** Who invites the player now. A failure keeps what was known. */
export function loadInvites(me: number) {
  void ask<{ invites: Invitation[] }>("GET", "invites/").then(
    (r) => state.me === me && set({ invites: r.invites }),
    (e) => console.error("invites", e),
  );
}

export async function answerInvite(squad: string, accept: boolean) {
  await ask("POST", "invites/", { squad, accept });
  set({ invites: state.invites.filter((i) => i.squad !== squad) });
}

const search = () => call<Friends>("friends_find");

/** Asks once per account; `again` searches anew. */
export function loadFriends(me: number, again = false) {
  if (!again && state.me === me && (state.busy || state.on !== null || state.error)) return;
  void act(me, async () => {
    const on = again || (await call<boolean>("friends_on"));
    if (on) loadInvites(me);
    return { on, friends: on ? await search() : null };
  });
}

export const turnFriends = (me: number, on: boolean) =>
  act(me, async () => {
    await call("set_friends_on", { on });
    if (on) loadInvites(me);
    else set({ invites: [] });
    return { on, friends: on ? await search() : null };
  });

export const useFriends = () =>
  useSyncExternalStore(
    (f) => (heard.add(f), () => void heard.delete(f)),
    () => state,
  );
