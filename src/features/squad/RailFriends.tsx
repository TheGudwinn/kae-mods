// Sidebar: the friends who are in Kae Mods as a row of faces, one click from the friends page.
import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { useSiteAccount } from "../account/account";
import { loadFriends, loadInvites, useFriends } from "./friends";
import "./friends.css";

const FACES = 4;

/** Invitations into squads that wait for an answer; asks for new ones while the launcher runs. */
export function useInvites(): number {
  const { me } = useSiteAccount(() => {});
  const { me: of, on, invites } = useFriends();
  useEffect(() => {
    if (me) loadFriends(me.id);
  }, [me]);
  useEffect(() => {
    if (!me || !on) return;
    const timer = setInterval(() => !document.hidden && loadInvites(me.id), 300_000);
    return () => clearInterval(timer);
  }, [me, on]);
  return me && of === me.id ? invites.length : 0;
}

export default function RailFriends({ onOpen }: { onOpen: () => void }) {
  const { t } = useTranslation();
  const { me } = useSiteAccount(() => {});
  const { me: of, friends } = useFriends();
  const found = me && of === me.id ? (friends?.found ?? []) : [];
  const label = t("friends.count", { count: found.length });
  // the box is always there, so the sidebar notices when the faces arrive and moves its highlight
  return (
    <div className="rail-faces-box">
    {found.length > 0 && <button type="button" className="rail-faces" onClick={onOpen} aria-label={label} title={label}>
      {found.slice(0, FACES).map((f) => (
        <span key={f.id} className="fr-face" aria-hidden="true">{f.avatar ? <img src={f.avatar} alt="" /> : f.name.slice(0, 1).toUpperCase()}</span>
      ))}
      {found.length > FACES && <span className="fr-face" aria-hidden="true">+{found.length - FACES}</span>}
    </button>}
    </div>
  );
}
