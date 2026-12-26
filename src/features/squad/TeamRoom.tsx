/** "Team" of the heroes page: the lasting squad, a team put together once from codes, or the Steam friends. */
import { useTranslation } from "react-i18next";
import Party from "../party/Party";
import SquadPage from "./SquadPage";
import SteamFriends from "./SteamFriends";
import { teamMode } from "./squad";

export default function TeamRoom(props: Parameters<typeof SquadPage>[0]) {
  const { t } = useTranslation();
  const now = teamMode.use();
  return (
    <>
      <div className="seg sq-mode" role="radiogroup" aria-label={t("party.title")}>
        {(["squad", "codes", "friends"] as const).map((m) => (
          <button key={m} type="button" className="seg-btn" role="radio" aria-checked={now === m} onClick={() => teamMode.set(m)}>
            {t(`squad.mode.${m}`)}
          </button>
        ))}
      </div>
      {now === "squad" ? <SquadPage {...props} /> : now === "codes" ? <Party {...props} /> : <SteamFriends onChanged={props.onChanged} />}
    </>
  );
}
