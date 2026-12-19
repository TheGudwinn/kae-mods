// Settings: sign in to keamods.ru and choose whether the site knows what is installed.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { accountChanged, useSiteAccount } from "./account";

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
    <section className="block">
      <h2 className="block-title">{t("account.title")}</h2>
      {me ? (
        <>
          <div className="row">
            <span>{t("account.signedIn", { name: me.name })}</span>
            <button className="btn btn-sm btn-quiet" onClick={() => void signOut()}>
              {t("community.signOut")}
            </button>
          </div>
          <label className="check">
            <input type="checkbox" checked={sync} onChange={(e) => void toggle(e.target.checked)} />
            <span>{t("account.sync")}</span>
          </label>
          <p className="note">{t("account.syncHint")}</p>
        </>
      ) : (
        <>
          <p className="note">{t("account.hint")}</p>
          <div className="row">
            {code ? (
              <span className="note">{t("community.waiting", { code })}</span>
            ) : (
              <button className="btn" onClick={() => (setError(null), void signIn())}>
                {t("community.signIn")}
              </button>
            )}
          </div>
        </>
      )}
      {error && (
        <p className="note note-warn" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
