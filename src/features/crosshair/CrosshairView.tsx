import { rgbCss } from "./color";
import type { Crosshair } from "../../lib/crosshair";

/** A drawing of the crosshair. Close to the game, but not a copy of how it draws: spread is not shown. */
export default function CrosshairView({ c, scale = 1, size = 120 }: { c: Crosshair; scale?: number; size?: number }) {
  const half = size / 2 / scale;
  const pips = [0, 90, 180, 270];
  const o = c.outline_gap + c.outline;
  const dotO = c.dot_outline_gap + c.dot_outline;
  return (
    <svg className="ch-view" width={size} height={size} viewBox={`${-half} ${-half} ${half * 2} ${half * 2}`} aria-hidden="true">
      {c.outline > 0 &&
        pips.map((a) => (
          <path
            key={a}
            transform={`rotate(${a})`}
            fill={rgbCss(c.outline_color)}
            fillOpacity={c.outline_opacity}
            fillRule="evenodd"
            d={box(c.gap - o, c.width + o * 2, c.height + o * 2) + box(c.gap - c.outline_gap, c.width + c.outline_gap * 2, c.height + c.outline_gap * 2)}
          />
        ))}
      {pips.map((a) => (
        <path key={a} transform={`rotate(${a})`} fill={rgbCss(c.color)} fillOpacity={c.opacity} d={box(c.gap, c.width, c.height)} />
      ))}
      {c.dot_outline > 0 && c.dot_size > 0 && <circle r={c.dot_size / 2 + dotO - c.dot_outline / 2} fill="none" stroke={rgbCss(c.outline_color)} strokeWidth={c.dot_outline} strokeOpacity={c.dot_outline_opacity} />}
      <circle r={c.dot_size / 2} fill={rgbCss(c.color)} fillOpacity={c.dot_opacity} />
    </svg>
  );
}

/** A bar pointing up from the centre, `from` away from it. */
const box = (from: number, w: number, h: number) => `M${-w / 2} ${-from}h${w}v${-h}h${-w}z`;
