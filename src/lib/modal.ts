import { useEffect, useRef, useState, type RefObject } from "react";

/** Stay usable while a window is open: messages with "undo", menus of the window itself, the tooltip, the dev comments. */
const KEEP = ".activity, .select-menu, .tip, #kae-dev-comments, script, style";
const FOCUSABLE = "button:not(:disabled), input:not(:disabled), textarea:not(:disabled), a[href], select:not(:disabled), [tabindex]:not([tabindex='-1'])";

const holds = new Map<HTMLElement, number>();
const stack: object[] = [];

/** Everything outside the window stops taking focus and clicks. Windows can lie on top of each other, so the marks are counted. */
function isolate(dialog: HTMLElement) {
  const mine: HTMLElement[] = [];
  for (let el: HTMLElement | null = dialog; el && el !== document.body; el = el.parentElement) {
    for (const s of el.parentElement?.children ?? []) {
      if (s === el || !(s instanceof HTMLElement) || s.matches(KEEP)) continue;
      const n = holds.get(s) ?? 0;
      if (n === 0 && s.inert) continue; // somebody else's mark, not ours to take off
      holds.set(s, n + 1);
      s.inert = true;
      mine.push(s);
    }
  }
  return () => {
    for (const s of mine) {
      const n = (holds.get(s) ?? 1) - 1;
      if (n > 0) holds.set(s, n);
      else {
        holds.delete(s);
        s.inert = false;
      }
    }
  };
}

/**
 * What every window owes the keyboard: focus moves in and cannot leave, Escape closes the top window only,
 * and at the end focus goes back to what opened it (or to the page, when that is gone).
 * Mark the element that should get focus first with `data-first`.
 */
export function useModal(dialog: RefObject<HTMLElement | null>, onEscape: () => void) {
  // read while rendering: `autoFocus` moves the focus before any effect runs
  const [opener] = useState(() => document.activeElement as HTMLElement | null);
  const escape = useRef(onEscape);
  escape.current = onEscape;
  useEffect(() => {
    const el = dialog.current;
    if (!el) return;
    const release = isolate(el);
    const me = {};
    stack.push(me);
    if (!el.contains(document.activeElement)) (el.querySelector<HTMLElement>("[data-first]:not(:disabled)") ?? el.querySelector<HTMLElement>(FOCUSABLE))?.focus({ preventScroll: true });
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || stack[stack.length - 1] !== me) return;
      e.preventDefault();
      escape.current();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      stack.splice(stack.indexOf(me), 1);
      release();
      // focus moved on by itself, for example into the next window
      if (document.activeElement && document.activeElement !== document.body && !el.contains(document.activeElement)) return;
      opener?.focus({ preventScroll: true });
      if (document.activeElement !== opener && stack.length === 0) document.querySelector<HTMLElement>("main.main")?.focus({ preventScroll: true });
    };
  }, [dialog, opener]);
}
