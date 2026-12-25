import { useEffect, useRef } from "react";
import { useTranslation } from "react-i18next";
import { call, isTauri, type InstalledMod, type ModDetails, type UpdateReport } from "./api";
import { stored } from "./stored";

type Background = { on: boolean; update: boolean };
/** Staying in the tray after the window is closed, and updating mods there. */
export const background = stored<Background>("kae.background", { on: false, update: false }, (v): v is Background => typeof (v as Background)?.on === "boolean" && typeof (v as Background)?.update === "boolean");

const EVERY = 3 * 60 * 60 * 1000;

type Work = {
  installed: InstalledMod[] | null;
  /** The game runs or something else is being changed. */
  busy: boolean;
  check: () => Promise<UpdateReport | null>;
  /** Told once per round, with the names of the mods that got a new version. */
  onUpdated: (names: string[]) => void;
  /** The mods were put back after a game patch. */
  onReturned: () => void;
};

/** Keeps the tray in step with the settings and does the quiet work while the window is hidden. */
export function useBackground(work: Work) {
  const { t, i18n } = useTranslation();
  const { on, update } = background.use();
  const now = useRef(work);
  now.current = work;

  useEffect(() => {
    if (isTauri) void call("set_background", { on, open: t("background.open"), quit: t("background.quit") }).catch((e) => console.error("tray", e));
  }, [on, t, i18n.language]);

  useEffect(() => {
    if (!isTauri) return;
    let off: (() => void) | undefined;
    let gone = false;
    void import("@tauri-apps/api/event").then(async ({ listen }) => {
      off = await listen("mods-returned", () => now.current.onReturned());
      if (gone) off();
    });
    return () => {
      gone = true;
      off?.();
    };
  }, []);

  useEffect(() => {
    if (!isTauri || !on || !update) return;
    let last = 0;
    let working = false;
    const round = async () => {
      if (working || Date.now() - last < EVERY || now.current.busy || !now.current.installed?.length) return;
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      if (await getCurrentWindow().isVisible()) return; // the player decides while looking at it
      working = true;
      last = Date.now();
      const done: string[] = [];
      try {
        const report = await now.current.check();
        for (const u of report?.updates ?? []) {
          const mod = now.current.installed?.find((m) => m.id === u.mod_id);
          // several files mean a choice only the player can make
          if (!mod?.remote_id || u.choices.length > 0 || now.current.busy) continue;
          try {
            const page = await call<ModDetails>("mod_details", { id: mod.remote_id });
            if (!page.files.find((f) => f.id === u.newest_file_id)?.av_clean) continue;
            await call("update_mod", { id: mod.id, fileId: u.newest_file_id });
            done.push(mod.name);
          } catch (e) {
            console.error("background update", mod.name, e);
          }
        }
      } finally {
        working = false;
        if (done.length > 0) now.current.onUpdated(done);
      }
    };
    const id = window.setInterval(() => void round(), 60_000);
    return () => window.clearInterval(id);
  }, [on, update]);
}
