/** The launcher's own colour editor: a field of saturation and brightness, a hue strip, the code and ready colours. */
import { useState, type KeyboardEvent, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";

const READY = ["#ffffff", "#8b8e96", "#1b1c20", "#ff3027", "#ff8a00", "#ffd400", "#35d64a", "#00d9c0", "#1f8fff", "#3a48ff", "#b345ff", "#ff2d8a"];

type Hsv = [number, number, number];

function toHsv(hex: string): Hsv {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const max = Math.max(r, g, b);
  const d = max - Math.min(r, g, b);
  const h = !d ? 0 : max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return [h * 60, max ? d / max : 0, max];
}

function toHex([h, s, v]: Hsv): string {
  const part = (n: number) => {
    const k = (n + h / 60) % 6;
    return Math.round(255 * v * (1 - s * Math.max(0, Math.min(k, 4 - k, 1))))
      .toString(16)
      .padStart(2, "0");
  };
  return `#${part(5)}${part(3)}${part(1)}`;
}

const unit = (v: number) => Math.min(1, Math.max(0, v));
type Dropper = { open(): Promise<{ sRGBHex: string }> };

export default function ColorEditor({ value, used, onChange }: { value: string; used: string[]; onChange: (hex: string) => void }) {
  const { t } = useTranslation();
  // kept apart from the code: a grey or a black has no hue of its own, and the strip must not jump
  const [hsv, setHsv] = useState(() => toHsv(value));
  const [typed, setTyped] = useState<string | null>(null);
  if (toHex(hsv) !== value) setHsv(toHsv(value));
  const [h, s, v] = hsv;
  const dropper = (window as unknown as { EyeDropper?: new () => Dropper }).EyeDropper;

  const set = (next: Hsv) => {
    setHsv(next);
    onChange(toHex(next));
  };
  /** Follows the pointer while it is held; `to` gets its place inside the element, 0..1 both ways. */
  const drag = (to: (x: number, y: number) => void) => {
    const at = (e: PointerEvent<HTMLElement>) => {
      const box = e.currentTarget.getBoundingClientRect();
      to(unit((e.clientX - box.left) / box.width), unit((e.clientY - box.top) / box.height));
    };
    return {
      onPointerDown: (e: PointerEvent<HTMLElement>) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        at(e);
      },
      onPointerMove: (e: PointerEvent<HTMLElement>) => e.currentTarget.hasPointerCapture(e.pointerId) && at(e),
    };
  };
  const arrows = (to: (dx: number, dy: number) => void) => (e: KeyboardEvent) => {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, 1], ArrowDown: [0, -1] }[e.key];
    if (!by) return;
    e.preventDefault();
    const step = e.shiftKey ? 10 : 2;
    to(by[0] * step, by[1] * step);
  };
  const swatches = (label: string, list: string[]) => (
    <div className="ce-swatches" role="group" aria-label={label}>
      {list.map((c) => (
        <button key={c} type="button" className="ce-swatch" style={{ background: c }} aria-label={c} aria-pressed={c === value} title={c} onClick={() => onChange(c)} />
      ))}
    </div>
  );

  return (
    <div className="ce">
      <div
        className="ce-field"
        tabIndex={0}
        role="slider"
        aria-label={t("creeps.editorField")}
        aria-valuetext={value}
        aria-valuenow={Math.round(v * 100)}
        style={{ backgroundColor: `hsl(${h} 100% 50%)` }}
        {...drag((x, y) => set([h, x, 1 - y]))}
        onKeyDown={arrows((dx, dy) => set([h, unit(s + dx / 100), unit(v + dy / 100)]))}
      >
        <i style={{ left: `${s * 100}%`, top: `${(1 - v) * 100}%`, background: value }} />
      </div>
      <div
        className="ce-hue"
        tabIndex={0}
        role="slider"
        aria-label={t("creeps.editorHue")}
        aria-valuemin={0}
        aria-valuemax={360}
        aria-valuenow={Math.round(h)}
        {...drag((x) => set([Math.min(359.9, x * 360), s, v]))}
        onKeyDown={arrows((dx, dy) => set([(h + (dx + dy) * 1.8 + 360) % 360, s, v]))}
      >
        <i style={{ left: `${(h / 360) * 100}%`, background: `hsl(${h} 100% 50%)` }} />
      </div>
      <div className="ce-row">
        <input
          className="field ce-code"
          aria-label={t("creeps.editorCode")}
          spellCheck={false}
          maxLength={7}
          value={typed ?? value}
          onChange={(e) => {
            const text = e.target.value.trim().toLowerCase();
            setTyped(text);
            const hex = text.startsWith("#") ? text : `#${text}`;
            if (/^#[0-9a-f]{6}$/.test(hex)) onChange(hex);
          }}
          onBlur={() => setTyped(null)}
        />
        {dropper && (
          <button type="button" className="btn btn-sm" onClick={() => void new dropper().open().then((r) => onChange(r.sRGBHex.toLowerCase()), () => {})}>
            {t("creeps.editorPick")}
          </button>
        )}
      </div>
      {swatches(t("creeps.editorReady"), READY)}
      {used.length > 0 && (
        <>
          <p className="ce-label">{t("creeps.editorUsed")}</p>
          {swatches(t("creeps.editorUsed"), used)}
        </>
      )}
    </div>
  );
}
