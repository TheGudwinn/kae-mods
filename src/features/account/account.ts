// The kaemods.cc account, shared by the builds page and the settings, and the sync of installed mods.
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type ForeignAddon, type InstalledMod, type UpdateReport } from "../../lib/api";
import { isSound } from "../../lib/openmod";

export interface Author { id: number; name: string; avatar: string | null }

const CHANGED = "kae-account";
export const accountChanged = () => window.dispatchEvent(new Event(CHANGED));

export function useSiteAccount(onError: (e: unknown) => void) {
  const { i18n } = useTranslation();
  const [me, setMe] = useState<Author | null>(null);
  const [code, setCode] = useState<string | null>(null);
  const [busy, setBusy] = useState(false); // the site is being asked for a code
  const waiting = useRef(0);

  useEffect(() => {
    const read = () => void call<Author | null>("account_status").then(setMe, () => {});
    read();
    window.addEventListener(CHANGED, read);
    return () => {
      waiting.current++;
      window.removeEventListener(CHANGED, read);
    };
  }, []);

  const signIn = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const link = await call<{ secret: string; code: string }>("account_link", { lang: i18n.language });
      setCode(link.code);
      setBusy(false);
      const run = ++waiting.current;
      let done = false;
      for (let i = 0; i < 150 && run === waiting.current; i++) {
        await new Promise((r) => setTimeout(r, 2000));
        if (await call<Author | null>("account_poll", { secret: link.secret })) {
          accountChanged();
          done = true;
          break;
        }
      }
      if (!done && run === waiting.current) onError("site:link_expired");
    } catch (e) {
      onError(e);
    }
    setBusy(false);
    setCode(null);
  };

  const signOut = async () => {
    await call("account_logout").catch(() => {});
    setMe(null);
    accountChanged();
  };

  const forget = useCallback(() => setMe(null), []);
  return { me, code, busy, signIn, signOut, forget };
}

/** Catalog numbers of what is installed, here and by other managers. Sounds stay out: the site knows only mods. */
export function syncList(installed: InstalledMod[], foreign: ForeignAddon[], report: UpdateReport | null) {
  const state = new Map<string, boolean>();
  const add = (id: string | null | undefined, on: boolean) => {
    if (id && !isSound(id)) state.set(id, on || state.get(id) === true);
  };
  for (const m of installed) if (!m.source || m.source === "gamebanana") add(m.remote_id, m.enabled);
  for (const f of foreign) add(f.remote_id, f.enabled);
  const outdated = new Set(report?.updates.map((u) => u.mod_id));
  const ids = [...state.keys()].sort();
  return {
    on: ids.filter((id) => state.get(id)),
    off: ids.filter((id) => !state.get(id)),
    update: installed.filter((m) => outdated.has(m.id) && m.remote_id && !isSound(m.remote_id)).map((m) => m.remote_id as string).sort(),
  };
}

/** Sends the list once per launch and after every change. `installed` is null until it is known. */
export function useLibrarySync(installed: InstalledMod[] | null, foreign: ForeignAddon[], report: UpdateReport | null) {
  const [account, setAccount] = useState(0);
  useEffect(() => {
    const bump = () => setAccount((n) => n + 1);
    window.addEventListener(CHANGED, bump);
    return () => window.removeEventListener(CHANGED, bump);
  }, []);
  const list = installed ? JSON.stringify(syncList(installed, foreign, report)) : null;
  useEffect(() => {
    if (!list) return;
    // several changes in a row go as one; offline it is sent with the next change or launch
    const id = setTimeout(() => void call("sync_library", { list: JSON.parse(list) }).catch(() => {}), 2000);
    return () => clearTimeout(id);
  }, [list, account]);
}
