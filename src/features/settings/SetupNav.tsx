// Settings and the pages that belong to them: one list on the left.
import { useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { HAS_MINECRAFT } from "../../lib/edition";

export const SECTIONS = ["general", "game", "network", "updates", "apps"] as const;
export type Section = (typeof SECTIONS)[number];
export type SetupPage = "performance" | "fixes" | "crosshair" | "moments";

type Props = { view: "settings" | SetupPage; section: Section; badge: number; onSection: (s: Section) => void; onPage: (p: SetupPage) => void };

export default function SetupNav({ view, section, badge, onSection, onPage }: Props) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const row = (key: string, label: string, on: boolean, go: () => void, count = 0) => (
    <button key={key} type="button" className="setup-item" aria-current={on ? "page" : undefined} onClick={() => (setOpen(false), go())}>
      {label}
      {count > 0 && <span className="tab-badge">{count}</span>}
    </button>
  );
  const sect = (s: Section) => row(s, t(`settings.sections.${s === "apps" && !HAS_MINECRAFT ? "discord" : s}.title`), view === "settings" && section === s, () => onSection(s));
  const page = (p: SetupPage, count = 0) => row(p, t(`nav.${p}`), view === p, () => onPage(p), count);
  return (
    <nav className="setup-nav" aria-label={t("nav.settings")} data-open={open || undefined}>
      <button type="button" className="btn setup-all" aria-expanded={open} onClick={() => setOpen((x) => !x)}>
        <Icon name="sidebar" size={16} />
        {t("settings.all")}
      </button>
      <div className="setup-list block">
        <h4>{t("settings.groupApp")}</h4>
        {sect("general")}
        {sect("updates")}
        {sect("network")}
        {sect("apps")}
        <h4>{t("settings.groupGame")}</h4>
        {sect("game")}
        {page("performance")}
        {page("crosshair")}
        {page("moments")}
        {page("fixes", badge)}
      </div>
    </nav>
  );
}
