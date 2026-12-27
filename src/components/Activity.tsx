import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "./Icons";
import { useExit } from "../lib/motion";

export type ActivityState =
  | { kind: "progress"; text: string; pct: number | null }
  | { kind: "ok"; text: string; sub?: string; /** What can be done next, offered in the message itself. */ action?: { label: string; run: () => void }; /** A second thing to do, after the main one. */ more?: { label: string; run: () => void }; /** Seen elsewhere (the row, the downloads page), so the bell does not keep it. */ quiet?: boolean }
  | { kind: "error"; text: string };

/** Good news leaves by itself (the bell keeps it); errors and progress stay. */
const SHOWN_MS = 7000;
/** Longer when it holds the way back. */
const SHOWN_ACTION_MS = 12000;

export default function Activity({ state, onDismiss }: { state: ActivityState | null; onDismiss: () => void }) {
  const { t } = useTranslation();
  // keep the last message on screen while the toast slides out
  const last = useRef(state);
  if (state) last.current = state;
  // a hidden progress message stays hidden until the work it speaks of ends
  const [muted, setMuted] = useState<string | null>(null);
  const hidden = state?.kind === "progress" && state.text === muted;
  const { mounted, closing } = useExit(!!state && !hidden, 220);
  const shown = last.current;
  const [held, setHeld] = useState(false);
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;
  useEffect(() => {
    if (state?.kind !== "ok" || held) return;
    const id = window.setTimeout(() => dismiss.current(), state.action ? SHOWN_ACTION_MS : SHOWN_MS);
    return () => window.clearTimeout(id);
  }, [state, held]);
  useEffect(() => {
    if (!state) setHeld(false);
    if (state?.kind !== "progress") setMuted(null);
  }, [state]);
  if (!mounted || !shown) return null;
  const now = shown;
  const actions = now.kind === "ok" ? [now.more, now.action].filter((a) => a !== undefined) : [];
  const cls = `${now.kind === "error" ? "activity activity-err" : now.kind === "ok" ? "activity activity-ok" : "activity"} ${closing ? "is-closing" : ""}`;
  return (
    <div className={cls} role={now.kind === "error" ? "alert" : "status"} onMouseEnter={() => setHeld(true)} onMouseLeave={() => setHeld(false)} onFocus={() => setHeld(true)} onBlur={() => setHeld(false)}>
      <div className="activity-row">
        {now.kind !== "progress" && (
          <span className="activity-sign" aria-hidden="true">
            <Icon name={now.kind === "ok" ? "check" : "close"} size={14} />
          </span>
        )}
        <div>
          <div className="activity-text">{now.text}</div>
          {now.kind === "ok" && now.sub && <div className="activity-sub">{now.sub}</div>}
        </div>
        {actions.map((action) => (
          <button
            key={action.label}
            className="btn btn-quiet"
            onClick={() => {
              onDismiss();
              action.run();
            }}
          >
            {action.label}
          </button>
        ))}
        <button className="btn-icon activity-close" aria-label={t("activity.dismiss")} title={t("activity.dismiss")} onClick={() => (now.kind === "progress" ? setMuted(now.text) : onDismiss())}>
          <Icon name="close" size={14} />
        </button>
      </div>
      {now.kind === "progress" && (
        <div className={`bar ${now.pct == null ? "indeterminate" : ""}`}>
          <i style={now.pct == null ? undefined : { width: `${now.pct}%` }} />
        </div>
      )}
    </div>
  );
}
