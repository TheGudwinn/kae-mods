import { useRef, type ReactNode } from "react";
import { useModal } from "../lib/modal";

/** The box of a window: named, modal, holds the keyboard until it closes. The scrim and the wrap stay with the caller. */
export default function Dialog({ label, className, onClose, children, onClick }: { label: string; className: string; onClose: () => void; children: ReactNode; onClick?: () => void }) {
  const box = useRef<HTMLElement>(null);
  useModal(box, onClose);
  return (
    <section
      ref={box}
      className={className}
      role="dialog"
      aria-modal="true"
      aria-label={label}
      onClick={(e) => {
        e.stopPropagation();
        onClick?.();
      }}
    >
      {children}
    </section>
  );
}
