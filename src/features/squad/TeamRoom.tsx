/** "Team" of the heroes page: the lasting squad, or a team put together once from codes. */
import { useTranslation } from "react-i18next";
import Party from "../party/Party";
import SquadPage from "./SquadPage";
import { teamMode } from "./squad";

export default function TeamRoom(props: Parameters<typeof SquadPage>[0]) {
  const { t } = useTranslation();
  const now = teamMode.use();
  return (
    <>
      <div className="seg sq-mode" role="radiogroup" aria-label={t("party.title")}>
        {(["squad", "codes"] as const).map((m) => (
          <button key={m} type="button" className="seg-btn" role="radio" aria-checked={now === m} onClick={() => teamMode.set(m)}>
            {t(`squad.mode.${m}`)}
          </button>
        ))}
      </div>
      {now === "squad" ? <SquadPage {...props} /> : <Party {...props} />}
    </>
  );
}
