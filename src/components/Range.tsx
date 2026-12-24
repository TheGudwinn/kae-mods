import type { CSSProperties, InputHTMLAttributes } from "react";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "type" | "value" | "min" | "max" | "onChange"> & { value: number; min: number; max: number; onChange: (v: number) => void };

/** The one slider of the app: a thin track, filled up to the round handle. */
export default function Range({ value, min, max, onChange, className = "", style, ...rest }: Props) {
  const part = max > min ? Math.max(0, Math.min(1, (value - min) / (max - min))) : 0;
  return <input {...rest} type="range" className={`range ${className}`} min={min} max={max} value={value} style={{ ...style, "--part": part } as CSSProperties} onChange={(e) => onChange(Number(e.target.value))} />;
}
