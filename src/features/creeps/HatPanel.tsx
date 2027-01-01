/** What the chosen kind of trooper wears, and where on its head. */
import { useTranslation } from "react-i18next";
import Select from "../../components/Select";
import type { Hat, Place } from "./hat";
import { useThumbs } from "./thumbs";

export interface HatInfo {
  id: string;
  ru: string;
  en: string;
  author: string;
  license: string;
  place: Place;
}

// an empty picture, so that "nothing" lines up with the rest
export const BLANK = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";

const SLIDERS = [
  ["z", "up", -20, 20, 0.25],
  ["x", "forward", -20, 20, 0.25],
  ["y", "aside", -20, 20, 0.25],
  ["turn", "turn", -180, 180, 5],
  ["tilt", "tilt", -90, 90, 5],
  ["size", "size", 0.3, 3, 0.05],
] as const;

export const fresh = (id: string): Hat => ({ id, x: 0, y: 0, z: 0, turn: 0, tilt: 0, size: 1 });

interface Props {
  list: HatInfo[];
  value: Hat | undefined;
  disabled: boolean;
  onChange: (hat: Hat | undefined) => void;
}

export default function HatPanel({ list, value, disabled, onChange }: Props) {
  const { t, i18n } = useTranslation();
  const name = (h: HatInfo) => (i18n.language.startsWith("ru") ? h.ru : h.en);
  const info = list.find((h) => h.id === value?.id);
  const picture = useThumbs(list.map((h) => h.id));
  return (
    <>
      <h3 className="creeps-sub">{t("creeps.wear")}</h3>
      <Select
        className="creeps-wear"
        menuClass="creeps-wear-menu"
        label={t("creeps.wear")}
        disabled={disabled}
        value={value?.id ?? ""}
        options={[{ value: "", label: t("creeps.none"), icon: BLANK }, ...list.map((h) => ({ value: h.id, label: name(h), icon: picture(h.id) }))]}
        onChange={(id) => {
          if (id !== (value?.id ?? "")) onChange(id ? fresh(id) : undefined);
        }}
      />
      {value && info && (
        <div className="creeps-place">
          {SLIDERS.map(([key, label, min, max, step]) => (
            <label key={key}>
              <span>{t(`creeps.${label}`)}</span>
              <input type="range" min={min} max={max} step={step} value={value[key]} disabled={disabled} onChange={(e) => onChange({ ...value, [key]: Number(e.target.value) })} />
            </label>
          ))}
          <button type="button" className="btn btn-sm" disabled={disabled} onClick={() => onChange(fresh(value.id))}>
            {t("creeps.hatReset")}
          </button>
          <p className="note">{t("creeps.by", { author: info.author, license: info.license })}</p>
        </div>
      )}
    </>
  );
}
