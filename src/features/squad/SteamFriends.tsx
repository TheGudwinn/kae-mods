// Steam friends on the friends page: who already uses Kae Mods, and whom to invite.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { useSiteAccount } from "../account/account";
import FriendCard from "./FriendCard";
import { answerInvite, loadFriends, turnFriends, useFriends } from "./friends";
import { openSquad } from "./squad";
import "./friends.css";
import Icon from "../../components/Icons";

const SHOWN = 6;

function Face({ name, avatar }: { name: string; avatar?: string | null }) {
  return <span className="fr-face" aria-hidden="true">{avatar ? <img src={avatar} alt="" /> : name.slice(0, 1).toUpperCase()}</span>;
}

export default function SteamFriends({ onChanged }: { onChanged: () => void }) {
  const { t, i18n } = useTranslation();
  const [signError, setSignError] = useState<unknown>(null);
  const { me } = useSiteAccount(setSignError);
  const state = useFriends();
  const [copyFailed, setCopyFailed] = useState(false);
  const [open, setOpen] = useState<number | null>(null);
  const [answerError, setAnswerError] = useState<unknown>(null);
  const [answering, setAnswering] = useState(false);
  const [all, setAll] = useState(false);
  const [query, setQuery] = useState("");
  const [copied, setCopied] = useState<number | null>(null);
  const mine = me && state.me === me.id ? state : null;
  const on = mine?.on ?? null;
  const friends = mine?.friends ?? null;
  const busy = !!mine?.busy;

  useEffect(() => {
    if (me) loadFriends(me.id);
  }, [me]);

  const say = (raw: unknown) => t(`friends.errors.${String(raw).replace(/^Error: /, "").replace(/^site:/, "").split(":")[0]}`, { defaultValue: t("friends.errors.server") });
  const raw = copyFailed ? "site:copy" : answerError || mine?.error || signError;
  const error = raw ? say(raw) : null;
  const invites = mine?.invites ?? [];
  const answer = async (squad: string, accept: boolean) => {
    setAnswering(true);
    setAnswerError(null);
    try {
      await answerInvite(squad, accept);
      // the room turns to the squad that was joined
      if (accept) openSquad(squad);
    } catch (e) {
      setAnswerError(e);
    }
    setAnswering(false);
  };

  const invite = (id: number) => {
    const link = t("friends.inviteMessage", { link: `https://kaemods.cc/${i18n.language.startsWith("ru") ? "ru" : "en"}/download/` });
    void navigator.clipboard.writeText(link).then(() => setCopied(id), () => setCopyFailed(true));
    void call("friend_chat", { id }).catch(() => {});
  };

  const match = query.trim().toLowerCase();
  const others = (friends?.others ?? []).filter((f) => f.name.toLowerCase().includes(match));

  return (
    <section className="fr-block block" aria-labelledby="fr-title">
      <div className="fr-head">
        <h2 id="fr-title">{t("friends.title")}</h2>
        {me && on && (
          <>
            <button type="button" className="btn-icon" disabled={busy} onClick={() => me && loadFriends(me.id, true)} aria-label={t("friends.again")} title={t("friends.again")}><Icon name="refresh" size={16} /></button>
            <button type="button" className="btn btn-sm" disabled={busy} onClick={() => me && void turnFriends(me.id, false)}>{t("friends.off")}</button>
          </>
        )}
      </div>
      {invites.length > 0 && (
        <ul className="fr-invites">
          {invites.map((i) => (
            <li key={i.squad}>
              <span>{t("friends.callsYou", { name: i.from.name, squad: i.name })}</span>
              <button type="button" className="btn btn-sm btn-primary" disabled={answering} onClick={() => void answer(i.squad, true)}>{t("friends.accept")}</button>
              <button type="button" className="btn btn-sm" disabled={answering} onClick={() => void answer(i.squad, false)}>{t("friends.decline")}</button>
            </li>
          ))}
        </ul>
      )}
      {!me ? (
        <p className="fr-note">{t("friends.guest")}</p>
      ) : on === false ? (
        <>
          <p className="fr-note">{t("friends.consent")}</p>
          <button type="button" className="btn btn-primary" disabled={busy} onClick={() => me && void turnFriends(me.id, true)}>{t("friends.find")}</button>
        </>
      ) : !friends ? (
        !error && <p className="fr-note" role="status">{t("friends.looking")}</p>
      ) : (
        <>
          {friends.found.length ? (
            <ul className="fr-list">
              {friends.found.map((f) => (
                <li key={f.id} className="fr-friend">
                  <button type="button" aria-expanded={open === f.id} onClick={() => setOpen(open === f.id ? null : f.id)}>
                    <Face name={f.name} avatar={f.avatar} />
                    <b>{f.name}</b>
                    <span>{f.builds ? t("friends.builds", { count: f.builds }) : t("friends.inKae")}</span>
                  </button>
                  {open === f.id && <FriendCard friend={f} say={say} onChanged={onChanged} />}
                </li>
              ))}
            </ul>
          ) : (
            <p className="fr-note">{t("friends.nobody")}</p>
          )}
          {friends.others.length > 0 && (
            <>
              <div className="fr-head">
                <h3>{t("friends.others", { count: friends.others.length })}</h3>
                <input className="field" value={query} placeholder={t("friends.search")} aria-label={t("friends.search")} onChange={(e) => setQuery(e.target.value)} />
              </div>
              <ul className="fr-list">
                {others.slice(0, all || match ? 50 : SHOWN).map((f) => (
                  <li key={f.id}>
                    <Face name={f.name} avatar={f.avatar} />
                    <b>{f.name}</b>
                    <button type="button" className="btn btn-sm" onClick={() => invite(f.id)} title={t("friends.inviteTip")}>{copied === f.id ? t("friends.copied") : t("friends.invite")}</button>
                  </li>
                ))}
              </ul>
              {!match && friends.others.length > SHOWN && (
                <button type="button" className="btn btn-sm" onClick={() => setAll(!all)}>{t(all ? "friends.less" : "friends.more")}</button>
              )}
            </>
          )}
        </>
      )}
      {copied !== null && <p className="fr-note" role="status">{t("friends.pasteIt")}</p>}
      {error && <p className="fr-note fr-bad" role="alert">{error}</p>}
    </section>
  );
}
