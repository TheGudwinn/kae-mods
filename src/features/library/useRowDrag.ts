import { useEffect, useRef, useState, type RefObject } from "react";
import { still } from "../../lib/motion";

type Drag = { key: string; el: HTMLElement; rows: HTMLElement[]; from: number; to: number; startY: number; scroll: HTMLElement | null; startScroll: number; y: number; frame: number };

/** Moves a row of the list by its handle. Rows that can be moved carry `data-own`; `onDrop` gets the new place among them. */
export function useRowDrag(list: RefObject<HTMLElement | null>, onDrop: (key: string, to: number) => void) {
  const [dragging, setDragging] = useState<string | null>(null);
  const drag = useRef<Drag | null>(null);

  const place = () => {
    const d = drag.current;
    if (!d) return;
    const dy = d.y - d.startY + (d.scroll ? d.scroll.scrollTop - d.startScroll : 0);
    d.el.style.transform = `translateY(${dy}px)`;
    const top = d.el.offsetTop + dy;
    const bottom = top + d.el.offsetHeight;
    // a neighbour gives way once the dragged row covers half of it
    d.to = d.rows.filter((r) => r !== d.el && (r.offsetTop < d.el.offsetTop ? r.offsetTop + r.offsetHeight / 2 < top : r.offsetTop + r.offsetHeight / 2 < bottom)).length;
    const step = d.el.offsetHeight + (d.rows[1] ? Math.max(0, d.rows[1].offsetTop - d.rows[0].offsetTop - d.rows[0].offsetHeight) : 0);
    d.rows.forEach((r, i) => {
      if (r !== d.el) r.style.transform = i > d.from && i <= d.to ? `translateY(${-step}px)` : i < d.from && i >= d.to ? `translateY(${step}px)` : "";
    });
  };
  const tick = () => {
    const d = drag.current;
    if (!d) return;
    const box = d.scroll?.getBoundingClientRect();
    if (box && d.scroll) {
      const by = d.y < box.top + 60 ? -10 : d.y > box.bottom - 60 ? 10 : 0;
      if (by) {
        d.scroll.scrollBy(0, by);
        place();
      }
    }
    d.frame = requestAnimationFrame(tick);
  };
  const end = (drop: boolean) => {
    const d = drag.current;
    if (!d) return;
    drag.current = null;
    cancelAnimationFrame(d.frame);
    d.rows.forEach((r) => {
      r.style.transform = "";
      r.style.transition = "";
    });
    setDragging(null);
    if (drop && d.to !== d.from) onDrop(d.key, d.to);
  };
  const endRef = useRef(end);
  endRef.current = end;
  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && endRef.current(false);
    window.addEventListener("keydown", esc);
    return () => {
      window.removeEventListener("keydown", esc);
      endRef.current(false);
    };
  }, []);

  const handle = (key: string) => ({
    onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
      const el = e.currentTarget.closest<HTMLElement>("li");
      if (e.button !== 0 || !el || !list.current) return;
      const rows = [...list.current.querySelectorAll<HTMLElement>("li[data-own]")];
      const from = rows.indexOf(el);
      if (from < 0) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      const scroll = el.closest<HTMLElement>(".main");
      rows.forEach((r) => r !== el && !still() && (r.style.transition = "transform 180ms cubic-bezier(0.22, 1, 0.36, 1)"));
      drag.current = { key, el, rows, from, to: from, startY: e.clientY, scroll, startScroll: scroll?.scrollTop ?? 0, y: e.clientY, frame: 0 };
      drag.current.frame = requestAnimationFrame(tick);
      setDragging(key);
    },
    onPointerMove: (e: React.PointerEvent) => {
      if (!drag.current) return;
      drag.current.y = e.clientY;
      place();
    },
    onPointerUp: () => end(true),
    onPointerCancel: () => end(false),
  });
  return { dragging, handle };
}
