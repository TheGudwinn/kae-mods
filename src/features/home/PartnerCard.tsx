import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { openExternal } from "../../lib/open";
import logo from "../../assets/partner/sleepnews.png";

/** The partner channel. The link is known once the first post has arrived; until then there is no button. */
export default function PartnerCard({ url }: { url?: string }) {
  const { t } = useTranslation();
  return (
    <div className="panel partner-card">
      <img src={logo} alt="SleepNews" width={153} height={60} />
      <div>
        <b>{t("partner.title")}</b>
        <span>{t("partner.text")}</span>
      </div>
      {url && (
        <button className="btn btn-sm" onClick={() => void openExternal(url)}>
          {t("partner.open")} <Icon name="external" size={12} />
        </button>
      )}
    </div>
  );
}
