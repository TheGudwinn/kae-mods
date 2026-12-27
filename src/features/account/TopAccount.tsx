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

  if (me) {
    return (
      <MoreMenu
        label={`${me.name}. ${t("account.menu")}`}
        className="top-acct top-me"
        items={[
          { label: t("nav.settings"), onClick: onOpen },
          { label: t("nav.feedback"), onClick: onFeedback },
          { label: t("account.signOut"), onClick: () => void signOut() },
        ]}
      >
        <span className="top-ava" aria-hidden="true">{me.avatar ? <img src={me.avatar} alt="" /> : me.name.slice(0, 1).toUpperCase()}</span>
      </MoreMenu>
    );
  }
  // a guest keeps the way to write to us next to the sign-in
  const feedback = (
    <button type="button" className="btn-icon top-fb" aria-label={t("nav.feedback")} title={t("nav.feedback")} onClick={onFeedback}>
      <Icon name="chat" size={18} />
    </button>
  );
  if (code) {
    return (
      <>
        {feedback}
      <span className="top-acct top-wait" role="status" title={t("account.waitHint")}>
        <span className="top-code">{code}</span>
        <span className="top-name">{t("account.waitShort")}</span>
      </span>
      </>
    );
  }
  return (
    <>
    {feedback}
    <button className="top-acct top-in" onClick={() => void signIn()} title={t("account.hint")} disabled={busy} aria-busy={busy}>
      <svg viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true">
        <path d="M12 2a10 10 0 0 0-9.9 8.6l5.3 2.2a2.8 2.8 0 0 1 1.6-.5h.1l2.4-3.4v-.1a3.8 3.8 0 1 1 3.8 3.8h-.1l-3.4 2.5a2.8 2.8 0 0 1-5.5.7l-3.8-1.6A10 10 0 1 0 12 2Zm-3.6 15.2-1.2-.5a2.1 2.1 0 1 0 1.1-2.8l1.3.5a1.5 1.5 0 1 1-1.2 2.8Zm9.5-6.4a2.5 2.5 0 1 0-2.5-2.5 2.5 2.5 0 0 0 2.5 2.5Z" />
      </svg>
      <span className="top-name">{t(busy ? "account.opening" : "community.signIn")}</span>
    </button>
    </>
  );
}
