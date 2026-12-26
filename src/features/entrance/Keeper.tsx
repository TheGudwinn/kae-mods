/** Keeps the entrances in step with the mods: after a skin changes, the hero is pictured again out of sight. */
import { useCallback, useEffect, useState } from "react";
import { call } from "../../lib/api";
import HeroViewer, { type ViewerHandle } from "../skins/HeroViewer";
import { draw, titleFont } from "./draw";
import { save, whenSettled, type Kept, type Worn } from "./store";
import "./entrance.css";

/** Sent by `lib/compat` after the mods were looked through again. */
const SCANNED = "kae:mods-scanned";

export default function EntranceKeeper() {
  const [job, setJob] = useState<[Kept, Worn] | null>(null);
  const [handle, setHandle] = useState<ViewerHandle | null>(null);
  // a hero that could not be pictured is not tried again until the next start
  const [failed] = useState(() => new Set<string>());

  const look = useCallback(() => {
    void (async () => {
      try {
        await call("sync_entrance");
        const stale = (await call<[Kept, Worn][]>("entrance_stale")) ?? [];
        setJob((now) => now ?? stale.find(([k, w]) => !failed.has(`${k.hero}:${w.sign}`)) ?? null);
      } catch (e) {
        if (!String(e).includes("game_running")) console.error("entrance", e);
      }
    })();
  }, [failed]);

  useEffect(() => {
    look();
    window.addEventListener(SCANNED, look);
    return () => window.removeEventListener(SCANNED, look);
  }, [look]);

  useEffect(() => {
    if (!job || !handle) return;
    const [kept, worn] = job;
    let gone = false;
    void (async () => {
      try {
        if (!(await whenSettled(handle, kept.design.pose))) throw new Error("no_model");
        // the kept colours of the skin arrive a moment after the model
        await new Promise((done) => setTimeout(done, 1500));
        const cutout = handle.cutout();
        if (gone || !cutout) return;
        const family = titleFont();
        await document.fonts.load(`800 100px ${family}`).catch(() => []);
        await save({ ...kept, sign: worn.sign }, draw(kept.design, cutout, family));
      } catch (e) {
        // while the game runs nothing is written: the next look after it closes does this
        failed.add(`${kept.hero}:${worn.sign}`);
        if (String(e).includes("game_running")) window.setTimeout(() => failed.delete(`${kept.hero}:${worn.sign}`), 60_000);
        else console.error("entrance", kept.hero, e);
      }
      if (!gone) {
        setJob(null);
        setHandle(null);
        look();
      }
    })();
    return () => {
      gone = true;
    };
  }, [job, handle, failed, look]);

  if (!job) return null;
  const [kept, worn] = job;
  return (
    <div className="entrance-offstage" aria-hidden="true" inert>
      <HeroViewer key={kept.hero} hero={kept.hero} codes={kept.codes} addon={worn.addon} onHandle={setHandle} />
    </div>
  );
}
