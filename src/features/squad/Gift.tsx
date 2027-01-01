/** «Send to a friend» in the window of a mod: it arrives in the squad's chat and is put on with one click. */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Icon from "../../components/Icons";
import MoreMenu from "../../components/MoreMenu";
import { say } from "./chat";
import type { Member } from "./model";
import { current, signedIn, squads } from "./squad";

export default function Gift({ id, name }: { id: string; name: string }) {
  const { t } = useTranslation();
  const squad = current.use();
  const [friends, setFriends] = useState<Member[]>([]);
  const [said, setSaid] = useState("");
  useEffect(() => {
    let stale = false;
    setFriends([]);
    setSaid("");
    if (squad)
      void signedIn()
        .then(async (yes) => {
          if (!yes) return;
          const s = await squads.get(squad);
          if (!stale) setFriends(s.members.filter((m) => m.id !== s.me));
        })
        .catch((e) => console.error("squad friends", e));
    return () => {
      stale = true;
    };
  }, [squad, id]);
  if (!squad || !friends.length) return null;

  const send = (to: number) =>
    void say(squad, { kind: "gift", to, mods: [{ id, fileId: null, name, version: null }] }, Number.MAX_SAFE_INTEGER).then(
      () => setSaid(t("squad.gift.sent")),
      () => setSaid(t("squad.gift.failed")),
    );
  return (
    <>
      <MoreMenu label={t("squad.gift.send")} className="btn-icon" items={[{ label: t("squad.gift.all"), onClick: () => send(0) }, ...friends.map((m) => ({ label: m.name, onClick: () => send(m.id) }))]}>
        <Icon name="send" size={16} />
      </MoreMenu>
      {said && (
        <span className="note" role="status">
          {said}
        </span>
      )}
    </>
  );
}
