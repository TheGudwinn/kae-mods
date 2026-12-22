import { useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useExit } from "../lib/motion";

/** `top`: a window opened from inside a page is drawn over the whole app, the top bar included.
 *  Keeps what was inside on screen for a moment after it is taken away, so it can leave smoothly (`.is-leaving` in design.css). */
export default function Leave({ children, ms = 220, top = false }: { children: ReactNode; ms?: number; top?: boolean }) {
  const shown = !!children;
  const last = useRef<ReactNode>(null);
  if (shown) last.current = children;
  const { mounted, closing } = useExit(shown, ms);
  if (!mounted) return null;
  const box = (
    <div className={`leave ${closing ? "is-leaving" : ""}`} inert={closing}>
      {last.current}
    </div>
  );
  return top ? createPortal(box, document.querySelector(".shell") ?? document.body) : box;
}

/** A part of the page that opens and closes by height instead of jumping. */
export function Fold({ open, children, className = "" }: { open: boolean; children: ReactNode; className?: string }) {
  return (
    <Leave ms={260}>
      {open && (
        <div className={`fold ${className}`}>
          <div className="fold-in">{children}</div>
        </div>
      )}
    </Leave>
  );
}
