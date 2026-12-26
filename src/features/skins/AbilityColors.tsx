import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import TintSliders from "./TintSliders";
import { NO_TINT, sameTint, shiftColor, tintOf, type Rgb, type Tint } from "./render/recolor";

type Row = Tint & { class: string; colors: Rgb[]; locked?: boolean };
type Names = { class: string; name: string; icon: string | null }[];

// changes that are not saved yet outlive a closed panel
let draft: { hero: string; tints: Record<string, Tint> } | null = null;

/** Colours of the hero's abilities. The model cannot show effects, so the colours themselves are shown. */
export default function AbilityColors({ hero, names, onSaved }: { hero: string; names: Names; onSaved: () => void }) {
  const { t } = useTranslation();
  const [rows, setRows] = useState<Row[] | null>(null);
  const [tints, setTints] = useState<Record<string, Tint>>({});
  const [kept, setKept] = useState<Record<string, Tint>>({});
  const [picked, setPicked] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let stale = false;
    call<Row[]>("ability_colors", { hero }).then(
      (list) => {
        if (stale) return;
        const now = Object.fromEntries((list ?? []).map((r) => [r.class, tintOf(r)]));
        setTints(draft?.hero === hero ? { ...now, ...draft.tints } : now);
        setKept(now);
        setRows(list ?? []);
      },
      (e) => {
        if (stale) return;
        setRows([]);
        setError(humanizeError(t, e));
      },
    );
    return () => {
      stale = true;
    };
  }, [hero, t]);

  if (!rows) return <p className="note vw-hint" role="status">{t("skins.color.reading")}</p>;
  const usable = rows.filter((r) => r.colors.length > 0 && !r.locked);
  const locked = rows.some((r) => r.locked);
  if (usable.length === 0) return <p className="note vw-hint" role={error ? "alert" : undefined}>{error || t(locked ? "skins.color.bannedFx" : "skins.color.noAbilities")}</p>;

  const of = (c: string) => tints[c] ?? NO_TINT;
  const targets = picked ? [picked] : usable.map((r) => r.class);
  const now = of(targets[0]);
  const mixed = targets.some((c) => !sameTint(of(c), now));
  const patch = (p: Partial<Tint>) => {
    const next = { ...tints, ...Object.fromEntries(targets.map((c) => [c, { ...of(c), ...p }])) };
    draft = { hero, tints: next };
    setTints(next);
  };
  const changed = usable.filter((r) => !sameTint(of(r.class), kept[r.class] ?? NO_TINT));

  const save = async () => {
    setSaving(true);
    setError("");
    const sent = tints;
    try {
      const r = await call<{ skipped: [string, string][] }>("ability_colors_save", { hero, abilities: changed.map((a) => ({ class: a.class, ...of(a.class) })) });
      setKept(sent);
      if (draft?.tints === sent) draft = null;
      if (r.skipped.length > 0) setError(t("skins.color.skippedFx", { count: r.skipped.length }));
      onSaved();
    } catch (e) {
      setError(humanizeError(t, e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <>
      <div className="fx-list" role="group" aria-label={t("skins.color.abilities")}>
        <button type="button" className="fx-item fx-all" aria-pressed={picked === ""} onClick={() => setPicked("")}>
          {t("skins.color.allAbilities")}
        </button>
        {rows.map((r, i) => {
          const known = names.find((n) => n.class === r.class);
          return (
            <button key={r.class} type="button" className="fx-item" aria-pressed={picked === r.class} disabled={r.colors.length === 0 || r.locked} title={r.locked ? t("skins.color.bannedFx") : undefined} onClick={() => setPicked(r.class)}>
              {known?.icon && <img src={known.icon} alt="" width={24} height={24} />}
              <span className="fx-name">{known?.name ?? t("skins.color.abilityN", { n: i + 1 })}</span>
              <span className="fx-colors" aria-hidden="true">
                {r.colors.map((c) => (
                  <i key={c.join()} style={{ background: `linear-gradient(rgb(${c.join()}) 50%, rgb(${shiftColor(c, of(r.class)).join()}) 50%)` }} />
                ))}
              </span>
            </button>
          );
        })}
      </div>
      <p className="note vw-hint">{t(mixed ? "skins.color.mixedFx" : "skins.color.hintFx")}</p>
      {locked && <p className="note vw-hint">{t("skins.color.bannedFx")}</p>}
      <TintSliders now={now} onChange={patch} />
      {error && (
        <p className="note vw-hint" role="alert">
          {error}
        </p>
      )}
      <div className="vw-color-foot">
        <button className="btn btn-sm" disabled={saving || targets.every((c) => sameTint(of(c), NO_TINT))} onClick={() => patch(NO_TINT)}>
          {t("skins.color.reset")}
        </button>
        <button className="btn btn-sm btn-primary" disabled={changed.length === 0 || saving} onClick={() => void save()}>
          {t(saving ? "skins.color.saving" : "skins.color.save")}
        </button>
      </div>
    </>
  );
}
