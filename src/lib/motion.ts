import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { flushSync } from "react-dom";

export const still = () => document.documentElement.dataset.motion === "off" || window.matchMedia("(prefers-reduced-motion: reduce)").matches;

/** Changes the page through the browser's cross-fade when it has one. */
export function crossfade(change: () => void) {
  const doc = document as Document & { startViewTransition?: (cb: () => void) => unknown };
  if (!doc.startViewTransition || still() || document.hidden) return change();
  let done = false;
  const run = () => {
    if (done) return;
    done = true;
    flushSync(change);
  };
  doc.startViewTransition(run);
  // a window that is not being drawn never runs the callback; do not leave the page stuck
  window.setTimeout(run, 220);
}

/** Busy for at least `ms`: a check that ends at once must not blink. */
export function useSteadyBusy(busy: boolean, ms = 700) {
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (!busy) return;
    setHeld(true);
    const from = Date.now();
    return () => void window.setTimeout(() => setHeld(false), Math.max(0, ms - (Date.now() - from)));
  }, [busy, ms]);
  return busy || held;
}

/** Rows of a list glide to their new places when it is sorted or filtered. Each child needs `data-flip`. */
export function useFlip(list: RefObject<HTMLElement | null>, order: string, skip?: RefObject<boolean>) {
  const before = useRef<Map<string, number> | null>(null);
  useLayoutEffect(() => {
    const rows = [...(list.current?.children ?? [])] as HTMLElement[];
    const now = new Map(rows.map((r) => [r.dataset.flip ?? "", r.offsetTop]));
    const old = before.current;
    before.current = now;
    // the rows were put in place by hand: they are already where they belong
    if (skip?.current) {
      skip.current = false;
      return;
    }
    if (!old || still()) return;
    for (const r of rows) {
      const was = old.get(r.dataset.flip ?? "");
      const dy = was === undefined ? 0 : was - r.offsetTop;
      if (was === undefined) r.animate([{ opacity: 0, transform: "scale(0.985)" }, { opacity: 1, transform: "none" }], { duration: 260, easing: "cubic-bezier(0.22, 1, 0.36, 1)" });
      else if (dy) r.animate([{ transform: `translateY(${dy}px)` }, { transform: "none" }], { duration: 380, easing: "cubic-bezier(0.22, 1, 0.36, 1)" });
    }
  }, [list, order]);
}

/** Keeps an element mounted for `ms` after `open` turns false, so it can play its closing animation first. */
export function useExit(open: boolean, ms = 180) {
  const [mounted, setMounted] = useState(open);
  useEffect(() => {
    if (open) {
      setMounted(true);
      return;
    }
    const id = setTimeout(() => setMounted(false), ms);
    return () => clearTimeout(id);
  }, [open, ms]);
  return { mounted: open || mounted, closing: !open && mounted };
}
