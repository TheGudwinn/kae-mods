/** Before the game starts: friends' looks that are not here yet, with one button to put them on and play. */
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Leave from "../../components/Leave";
import { formatBytes } from "../../lib/format";
import type { Inspect } from "../../lib/looks";
import { heroByCode, toDownload } from "../party/apply";
import { fresh, type Choice, type Squad } from "./model";
import { current, dress, inspect, picks, refreshMine, settle, settled, signedIn, squads, useJob } from "./squad";
import "../party/party.css";

export type News = { squad: Squad; list: Choice[] };

/** What friends have changed. The start of the game waits for the site no longer than this. */
export async function squadNews(): Promise<News | null> {
  const id = current.get();
  if (!id) return null;
  const ask = async (): Promise<News | null> => {
    if (!(await signedIn())) return null;
    const squad = await squads.get(id);
    // friends see what the player goes into this match with; the start does not wait for it
    void refreshMine(squad).catch((e) => console.error("squad looks", e));
    const list = fresh(squad, picks.get(), settled.get());
    return list.length ? { squad, list } : null;
  };
  return Promise.race([
    ask().catch((e) => {
      // sent away or deleted: not asked about again
      if (String(e).includes("not_found")) current.set(null);
      return null;
    }),
    new Promise<null>((done) => setTimeout(() => done(null), 3000)),
  ]);
}

export default function SquadGate({ news, onClose, onPlay, onChanged }: { news: News | null; onClose: () => void; onPlay: () => void; onChanged: () => void }) {
  return (
    <Leave top>
      {news && (
        <>
          <div className="scrim" />
          <div className="modal-wrap">
            <Gate news={news} onClose={onClose} onPlay={onPlay} onChanged={onChanged} />
          </div>
        </>
      )}
    </Leave>
  );
}

function Gate({ news: { squad, list }, onClose, onPlay, onChanged }: { news: News; onClose: () => void; onPlay: () => void; onChanged: () => void }) {
  const { t } = useTranslation();
  const job = useJob();
  const [states, setStates] = useState<Record<string, Inspect>>({});
  const [failed, setFailed] = useState(false);
  // closed while it works: the looks still go on, the game does not start by itself
  const closed = useRef(false);
  const close = () => {
    closed.current = true;
    onClose();
  };
  useEffect(() => {
    let stale = false;
    void (async () => {
      for (const c of list) {
        const s = await inspect(c.shared.look).catch(() => null);
        if (stale) return;
        if (s) setStates((x) => ({ ...x, [c.hero]: s }));
      }
    })();
    return () => {
      stale = true;
    };
  }, [list]);

  const size = toDownload(Object.values(states).flatMap((s) => s.mods)).reduce((n, m) => n + (m.size ?? 0), 0);
  const wear = async () => {
    const good = await dress(squad, list, t, onChanged);
    if (closed.current) return;
    if (good) onPlay();
    else setFailed(true);
  };
  const title = t("squad.gateTitle", { count: list.length });
  return (
    <Dialog label={title} className="confirm pt-window" onClose={close}>
      <h2>{title}</h2>
      <ul className="sq-news">
        {list.map((c) => (
          <li key={c.hero}>
            <b>{c.member.name}</b> · {heroByCode(c.hero)!.name}
            {states[c.hero]?.mods.some((m) => m.nsfw) && " · 18+"}
          </li>
        ))}
      </ul>
      <p className="note" role="status">
        {job.step || (size ? t("squad.gateSize", { size: formatBytes(size) }) : t("squad.gateText"))}
      </p>
      {failed && job.errors.length > 0 && (
        <ul className="pt-errors" role="alert">
          {job.errors.map((e) => (
            <li key={e}>{e}</li>
          ))}
        </ul>
      )}
      <div className="confirm-actions">
        <button
          type="button"
          className="btn"
          disabled={!!job.step}
          onClick={() => {
            settle(squad, list);
            onPlay();
          }}
        >
          {t("squad.gateSkip")}
        </button>
        {!failed && (
          <button type="button" className="btn btn-primary" disabled={!!job.step} onClick={() => void wear()}>
            {t("squad.gateYes")}
          </button>
        )}
      </div>
    </Dialog>
  );
}
