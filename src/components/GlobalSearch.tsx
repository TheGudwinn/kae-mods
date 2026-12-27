// Top bar: one field for everything of the player's own; the catalog is one row below.
import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "./Icons";

export type Hit = { key: string; group: "library" | "heroes" | "builds" | "friends"; label: string; sub?: string; go: () => void };

type Props = {
  hits: Hit[];
  /** The library is open: the search starts narrowed to it, until the chip is removed. */
  inLibrary: boolean;
  onCatalog: (text: string) => void;
};

const PER_GROUP = 4;

export default function GlobalSearch({ hits, inLibrary, onCatalog }: Props) {
  const { t } = useTranslation();
  const [text, setText] = useState("");
  const [open, setOpen] = useState(false);
  const [wide, setWide] = useState(false); // the chip was removed
  const [at, setAt] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => setWide(false), [inLibrary]);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    document.addEventListener("pointerdown", away);
    return () => document.removeEventListener("pointerdown", away);
  }, [open]);

  const q = text.trim().toLowerCase();
  const scoped = inLibrary && !wide;
  const found = q
    ? (["library", "heroes", "builds", "friends"] as const)
        .filter((g) => !scoped || g === "library")
        .flatMap((g) => hits.filter((h) => h.group === g && h.label.toLowerCase().includes(q)).slice(0, scoped ? 8 : PER_GROUP))
    : [];
  const catalog: Hit[] = q ? [{ key: "catalog", group: "library", label: t("search.inCatalog", { text: text.trim() }), go: () => onCatalog(text.trim()) }] : [];
  const rows = [...found, ...catalog];
  const run = (h: Hit) => {
    setOpen(false);
    setText("");
    input.current?.blur();
    h.go();
  };

  return (
    <div className="gsearch" ref={box}>
      <label>
        <Icon name="search" size={16} />
        {scoped && (
          <button type="button" className="chip" onClick={() => (setWide(true), input.current?.focus())} title={t("search.everywhere")}>
            {t("search.inLibrary")} <Icon name="close" size={11} />
          </button>
        )}
        <input
          ref={input}
          id="gsearch"
          value={text}
          placeholder={t(scoped ? "search.hintLibrary" : "search.hint")}
          aria-label={t("search.hint")}
          role="combobox"
          aria-expanded={open && rows.length > 0}
          aria-controls="gsearch-list"
          autoComplete="off"
          onFocus={() => setOpen(true)}
          onChange={(e) => (setText(e.target.value), setOpen(true), setAt(0))}
          onKeyDown={(e) => {
            if (e.key === "Escape") (setOpen(false), setText(""), input.current?.blur());
            else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              setAt((x) => (rows.length ? (x + (e.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length : 0));
            } else if (e.key === "Enter" && rows[at]) run(rows[at]);
          }}
        />
        <kbd aria-hidden="true">Ctrl K</kbd>
      </label>
      {open && rows.length > 0 && (
        <ul id="gsearch-list" className="gsearch-pop" role="listbox">
          {rows.map((h, i) => (
            <li key={h.key} role="presentation">
              {h.key !== "catalog" && rows[i - 1]?.group !== h.group && <h4>{t(`search.group_${h.group}`)}</h4>}
              <button type="button" role="option" aria-selected={i === at} className={h.key === "catalog" ? "gsearch-cat" : ""} onPointerEnter={() => setAt(i)} onClick={() => run(h)}>
                <span>{h.label}</span>
                {h.sub && <small>{h.sub}</small>}
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
