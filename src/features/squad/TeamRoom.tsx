/** The friends page: one list on the left (the squad first, then people), what is chosen beside it. */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import { useSiteAccount } from "../account/account";
import Party from "../party/Party";
import FriendCard from "./FriendCard";
import { loadFriends, useFriends } from "./friends";
import SquadPage from "./SquadPage";
import SteamFriends from "./SteamFriends";
import { teamMode, useMail } from "./squad";
import "./friends.css";

export default function TeamRoom(props: Omit<Parameters<typeof SquadPage>[0], "under">) {
  const { t } = useTranslation();
  const now = teamMode.use();
  const { me } = useSiteAccount(() => {});
  const { me: of, friends, invites } = useFriends();
  const parcels = useMail();
  const [picked, setPicked] = useState<number | null>(null);
  // the squad page puts its people here, under the list
  const [under, setUnder] = useState<HTMLDivElement | null>(null);
  useEffect(() => {
    if (me) loadFriends(me.id);
  }, [me]);
  const mine = me && of === me.id;
  const found = mine ? (friends?.found ?? []) : [];
  const friend = found.find((f) => f.id === picked);
  const say = (raw: unknown) => t(`friends.errors.${String(raw).replace(/^Error: /, "").replace(/^site:/, "").split(":")[0]}`, { defaultValue: t("friends.errors.server") });

  const row = (key: string | number, on: boolean, go: () => void, face: React.ReactNode, title: string, sub: string, count = 0) => (
    <li key={key}>
      <button type="button" className="team-row" aria-current={on ? "page" : undefined} onClick={go}>
        <span className="fr-face" aria-hidden="true">{face}</span>
        <span>
          <b>{title}</b>
          <small>{sub}</small>
        </span>
        {count > 0 && <span className="tab-badge">{count}</span>}
      </button>
    </li>
  );
  const mode = (m: "squad" | "codes" | "friends") => () => (setPicked(null), teamMode.set(m));

  return (
    <div className="team">
      <div className="team-side">
      <ul className="team-list block">
        {row("squad", !friend && now === "squad", mode("squad"), <Icon name="team" size={18} />, t("squad.mode.squad"), parcels > 0 ? t("home.parcels", { count: parcels }) : t("friends.squadSub"), parcels)}
        {found.map((f) => row(f.id, friend?.id === f.id, () => setPicked(f.id), f.avatar ? <img src={f.avatar} alt="" /> : f.name.slice(0, 1).toUpperCase(), f.name, f.builds ? t("friends.builds", { count: f.builds }) : t("friends.inKae")))}
        {row("friends", !friend && now === "friends", mode("friends"), <Icon name="plus" size={18} />, t("squad.mode.friends"), t("friends.inviteSub"), mine ? invites.length : 0)}
        {row("codes", !friend && now === "codes", mode("codes"), <Icon name="share" size={18} />, t("squad.mode.codes"), t("friends.codesSub"))}
      </ul>
      <div ref={setUnder} />
      </div>
      <div className="team-pane">
        {friend ? (
          <section className="fr-block block">
            <div className="fr-head">
              <h2>{friend.name}</h2>
            </div>
            <FriendCard key={friend.id} friend={friend} say={say} onChanged={props.onChanged} />
          </section>
        ) : now === "squad" ? (
          <SquadPage {...props} under={under} />
        ) : now === "codes" ? (
          <Party {...props} />
        ) : (
          <SteamFriends onChanged={props.onChanged} />
        )}
      </div>
    </div>
  );
}
