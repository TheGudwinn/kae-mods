import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

export type MenuItem = { label: string; onClick: () => void; disabled?: boolean; danger?: boolean };

/** A button that opens a short list of actions. Drawn in a portal, like the menu of Select, so cards cannot clip it. */
export default function MoreMenu({ label, items, children, className = "btn", disabled }: { label: string; items: MenuItem[]; children: React.ReactNode; className?: string; disabled?: boolean }) {
  const [open, setOpen] = useState(false);
  const [pos, setPos] = useState<React.CSSProperties | null>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLUListElement>(null);

  useLayoutEffect(() => {
    if (!open || !btn.current) return;
    const r = btn.current.getBoundingClientRect();
    const up = window.innerHeight - r.bottom < 260 && r.top > window.innerHeight - r.bottom;
    setPos({ left: Math.max(8, Math.min(r.left, window.innerWidth - 320)), ...(up ? { bottom: window.innerHeight - r.top + 6 } : { top: r.bottom + 6 }) });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    menu.current?.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus();
    const away = (e: Event) => {
      const n = e.target as Node;
      if (!menu.current?.contains(n) && !btn.current?.contains(n)) setOpen(false);
    };
    const shut = () => setOpen(false);
    document.addEventListener("pointerdown", away);
    window.addEventListener("scroll", away, true);
    window.addEventListener("resize", shut);
    return () => {
      document.removeEventListener("pointerdown", away);
      window.removeEventListener("scroll", away, true);
      window.removeEventListener("resize", shut);
    };
  }, [open, pos]);

  const onKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      setOpen(false);
      btn.current?.focus();
    } else if (e.key === "Tab") setOpen(false);
    else if (["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) {
      e.preventDefault();
      const all = [...(menu.current?.querySelectorAll<HTMLButtonElement>("button:not(:disabled)") ?? [])];
      const at = all.indexOf(document.activeElement as HTMLButtonElement);
      const next = e.key === "Home" ? 0 : e.key === "End" ? all.length - 1 : (at + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length;
      all[next]?.focus();
    }
  };

  return (
    <>
      <button ref={btn} type="button" className={className} aria-label={label} title={label} aria-haspopup="menu" aria-expanded={open} disabled={disabled} onClick={() => setOpen((x) => !x)}>
        {children}
      </button>
      {open &&
        pos &&
        createPortal(
          <ul ref={menu} className="select-menu more-menu" role="menu" aria-label={label} style={pos} onKeyDown={onKey}>
            {items.map((i) => (
              <li key={i.label} role="none">
                <button
                  type="button"
                  role="menuitem"
                  className={`select-opt ${i.danger ? "more-danger" : ""}`}
                  disabled={i.disabled}
                  onClick={() => {
                    setOpen(false);
                    btn.current?.focus();
                    i.onClick();
                  }}
                >
                  {i.label}
                </button>
              </li>
            ))}
          </ul>,
          document.body,
        )}
    </>
  );
}
