import { useTranslation } from "react-i18next";
import type { InstalledMod } from "../../lib/api";
import { sizeOf } from "../../lib/cleanup";
import { formatBytes } from "../../lib/format";

/** A mod this large is worth a look when the game loads slowly or stutters. */
const HEAVY = 40 << 20;

/** The largest mods that are on. Size is what can be known from outside the game: it is memory and loading time. */
export default function HeavyMods({ mods, busy, onOff }: { mods: InstalledMod[] | null; busy: boolean; onOff: (ids: number[]) => void }) {
  const { t } = useTranslation();
  const on = (mods ?? []).filter((m) => m.enabled);
  const heavy = on.filter((m) => sizeOf([m]) >= HEAVY).sort((a, b) => sizeOf([b]) - sizeOf([a])).slice(0, 6);
  return (
    <section className="block">
      <h2 className="block-title">{t("performance.heavy.title")}</h2>
      <p className="note">{t("performance.heavy.text", { size: formatBytes(sizeOf(on)), count: on.length })}</p>
      {heavy.length === 0 && <p className="note">{t("performance.heavy.none")}</p>}
      <ul className="finds">
        {heavy.map((m) => (
          <li key={m.id} className="find find-info">
            <div className="find-main">
              <div className="find-title">{m.name}</div>
              <p className="find-text">{formatBytes(sizeOf([m]))}</p>
            </div>
            <button type="button" className="btn btn-sm" disabled={busy} onClick={() => onOff([m.id])}>
              {t("fixes.fix_disable")}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}
