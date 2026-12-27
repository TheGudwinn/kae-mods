// Home: invitations and the friends who are in Kae Mods, one click from the friends page.
import { useTranslation } from "react-i18next";
import { useSiteAccount } from "../account/account";
import { useFriends } from "./friends";
import { useMail } from "./squad";
import "./friends.css";

export default function HomeFriends({ onOpen }: { onOpen: () => void }) {
  const { t } = useTranslation();
  const { me } = useSiteAccount(() => {});
  const { me: of, friends, invites } = useFriends();
  const parcels = useMail();
  const mine = me && of === me.id;
  const found = mine ? (friends?.found ?? []) : [];
  const asked = mine ? invites.length : 0;
  if (!found.length && !asked && !parcels) return null;
  return (
    <div className="panel home-friends">
      <div className="news-head">
        <h3 className="panel-title">{t("nav.friends")}</h3>
        <button type="button" className="btn btn-sm btn-quiet" onClick={onOpen}>
          {t("home.friendsAll")}
        </button>
      </div>
      {asked > 0 && <p>{t("home.invites", { count: asked })}</p>}
      {parcels > 0 && <p>{t("home.parcels", { count: parcels })}</p>}
      {found.slice(0, 3).map((f) => (
        <button key={f.id} type="button" className="home-friend" onClick={onOpen}>
          <span className="fr-face" aria-hidden="true">{f.avatar ? <img src={f.avatar} alt="" /> : f.name.slice(0, 1).toUpperCase()}</span>
          <b>{f.name}</b>
        </button>
      ))}
    </div>
  );
}
