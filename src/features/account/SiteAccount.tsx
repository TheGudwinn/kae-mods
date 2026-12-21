// Settings: sign in to keamods.ru and choose whether the site knows what is installed.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { accountChanged, useSiteAccount } from "./account";
import "./account.css";

export default function SiteAccount() {
  const { t } = useTranslation();
  const [error, setError] = useState<string | null>(null);
  const [sync, setSync] = useState(true);
  const fail = (e: unknown) => {
    const s = String(e).replace(/^Error: /, "");
    setError(t(`community.errors.${s.startsWith("site:") ? s.slice(5).split(":")[0] : "server"}`, { defaultValue: t("community.errors.server") }));
  };
  const { me, code, signIn, signOut } = useSiteAccount(fail);

  useEffect(() => {
    if (me) void call<boolean>("account_sync").then(setSync, () => {});
  }, [me]);

  const toggle = async (on: boolean) => {
    setError(null);
    setSync(on);
    try {
      await call("set_account_sync", { enabled: on });
      accountChanged();
    } catch (e) {
      setSync(!on);
      fail(e);
    }
  };

  return (
    <section className="block acct">
      <h2 className="block-title">{t("account.title")}</h2>
      {me ? (
        <>
          <div className="acct-who">
            <span className="acct-ava" aria-hidden="true">{me.avatar ? <img src={me.avatar} alt="" /> : me.name.slice(0, 1).toUpperCase()}</span>
            <span className="acct-name">
              <b>{me.name}</b>
              <small>{t("account.signedAs")}</small>
            </span>
            <button className="btn btn-sm btn-quiet" onClick={() => void signOut()}>
              {t("community.signOut")}
            </button>
          </div>
          <div className="acct-row">
            <span className="acct-text">
              <b>{t("account.sync")}</b>
              <small>{t("account.syncHint")}</small>
            </span>
            <button type="button" role="switch" aria-checked={sync} aria-label={t("account.sync")} className="switch" onClick={() => void toggle(!sync)} />
          </div>
        </>
      ) : code ? (
        <div className="acct-wait" role="status">
          <span className="acct-code">{code}</span>
          <span className="acct-text">
            <b>{t("account.waitTitle")}</b>
            <small>{t("account.waitHint")}</small>
          </span>
        </div>
      ) : (
        <div className="acct-row">
          <span className="acct-text">
            <b>{t("account.guestTitle")}</b>
            <small>{t("account.hint")}</small>
          </span>
          <button className="btn btn-primary" onClick={() => (setError(null), void signIn())}>
            {t("community.signIn")}
          </button>
        </div>
      )}
      {error && (
        <p className="note note-warn" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
