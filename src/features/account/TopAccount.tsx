// Top bar: sign in to kaemods.cc with Steam, then the player's avatar and name.
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import MoreMenu from "../../components/MoreMenu";
import { useSiteAccount } from "./account";
import "./account.css";

export default function TopAccount({ onOpen, onFeedback, onError }: { onOpen: () => void; onFeedback: () => void; onError: (text: string) => void }) {
  const { t } = useTranslation();
  const { me, code, busy, signIn, signOut } = useSiteAccount((e) => {
    const s = String(e).replace(/^Error: /, "");
    onError(t(`community.errors.${s.startsWith("site:") ? s.slice(5).split(":")[0] : "server"}`, { defaultValue: t("community.errors.server") }));
  });

  // one round button for everything about the account: who you are, writing to us, the settings
  if (!me && code) {
    return (
      <span className="top-acct top-wait" role="status" title={t("account.waitHint")}>
        <span className="top-code">{code}</span>
        <span className="top-name">{t("account.waitShort")}</span>
      </span>
    );
  }
  const items = [
    ...(me ? [] : [{ label: t("community.signIn"), disabled: busy, onClick: () => void signIn() }]),
    { label: t("nav.settings"), onClick: onOpen },
    { label: t("nav.feedback"), onClick: onFeedback },
    ...(me ? [{ label: t("account.signOut"), onClick: () => void signOut() }] : []),
  ];
  return (
    <MoreMenu label={me ? `${me.name}. ${t("account.menu")}` : t("account.menu")} className="top-acct top-me" items={items}>
      <span className="top-ava" aria-hidden="true">{me ? (me.avatar ? <img src={me.avatar} alt="" /> : me.name.slice(0, 1).toUpperCase()) : <Icon name="skins" size={18} />}</span>
    </MoreMenu>
  );
}
