import { useTranslation } from "react-i18next";
import CatIcon from "../../components/CatIcon";
import Range from "../../components/Range";
import type { Mod } from "../../lib/api";
import { setSoundVolume, toggleSound, useSound } from "../../lib/sound";

/** Bars that belong to the sound's number: decoration that also shows how much has played. */
const bars = (id: string, n: number) => {
  const seed = Number(id.slice(1)) || 1;
  return Array.from({ length: n }, (_, i) => 22 + Math.round(Math.abs(Math.sin((seed % 997) * 0.37 + i * 1.9) * Math.cos(i * 0.61 + (seed % 13))) * 78));
};

/** Stands where a mod has its picture: a press plays the recording. */
export function SoundPic({ mod, url, count = 32, className = "" }: { mod: Mod; url: string; count?: number; className?: string }) {
  const { t } = useTranslation();
  const s = useSound();
  const mine = s.id === mod.id;
  const on = mine && (s.playing || s.loading);
  const part = mine && s.length ? s.time / s.length : 0;
  return (
    <button type="button" className={`snd-pic ${className} ${on ? "snd-on" : ""}`} aria-label={`${t(on ? "sound.pause" : "sound.play")}: ${mod.name}`} onClick={() => toggleSound(mod.id, url)}>
      <span className="snd-wave" aria-hidden="true">
        {bars(mod.id, count).map((h, i) => (
          <i key={i} className={(i + 0.5) / count <= part ? "on" : ""} style={{ height: `${h}%` }} />
        ))}
      </span>
      <span className={`snd-play ${mine && s.loading ? "snd-wait" : ""}`} aria-hidden="true">
        <svg viewBox="0 0 24 24" width="22" height="22" fill="currentColor">
          <path d={on ? "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z" : "M8 4.6v14.8c0 .8.9 1.3 1.6.8l11-7.4a1 1 0 0 0 0-1.6l-11-7.4c-.7-.5-1.6 0-1.6.8z"} />
        </svg>
      </span>
      {mod.nsfw && <em>18+</em>}
      {mine && s.failed && <span className="snd-fail" role="status">{t("sound.failed")}</span>}
    </button>
  );
}

/** One volume for every recording. */
export function SoundVolume() {
  const { t } = useTranslation();
  const { volume } = useSound();
  return (
    <label className="snd-vol" title={t("sound.volume")}>
      <CatIcon name="Sounds" />
      <Range min={0} max={100} step={1} value={volume} aria-label={t("sound.volume")} aria-valuetext={`${volume}%`} onChange={setSoundVolume} />
    </label>
  );
}
