// Top panel: the friends who are in Kae Mods, one click from the friends page.
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useSiteAccount } from "../account/account";
import { loadFriends, loadInvites, useFriends } from "./friends";
import "./friends.css";

const FACES = 3;

const FriendsMark = () => (
  <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <circle cx="9" cy="8" r="3.5" />
    <path d="M3 20c0-3.3 2.7-5.5 6-5.5s6 2.2 6 5.5M16 5a3.5 3.5 0 0 1 0 6.5M18 15c2 .8 3 2.6 3 5" />
  </svg>
);

export default function TopFriends({ onOpen }: { onOpen: () => void }) {
  const { t } = useTranslation();
  const { me } = useSiteAccount(() => {});
  const { me: of, on, friends, invites } = useFriends();
  useEffect(() => {
    if (me) loadFriends(me.id);
  }, [me]);
  // invitations come while the launcher runs
  useEffect(() => {
    if (!me || !on) return;
    const timer = setInterval(() => !document.hidden && loadInvites(me.id), 300_000);
    return () => clearInterval(timer);
  }, [me, on]);
  // parcels are counted at "Heroes", where they are opened
  const waiting = me && of === me.id ? invites.length : 0;
  const found = me && of === me.id ? (friends?.found ?? []) : [];
  const label = found.length ? t("friends.count", { count: found.length }) : t("friends.top");

  return (
    <button type="button" className="fr-top" onClick={onOpen} title={label} aria-label={label}>
      {found.length ? (
        <span className="fr-top-faces" aria-hidden="true">
          {found.slice(0, FACES).map((f) => (
            <span key={f.id} className="fr-face">{f.avatar ? <img src={f.avatar} alt="" /> : f.name.slice(0, 1).toUpperCase()}</span>
          ))}
        </span>
      ) : (
        <FriendsMark />
      )}
      <span className="fr-top-name">{label}</span>
      {waiting > 0 && <span className="top-badge" aria-hidden="true">{waiting}</span>}
    </button>
  );
}
