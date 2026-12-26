// One friend opened: what he published and the way to call him into a squad.
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call } from "../../lib/api";
import { friendBuilds, inviteFriend, type Build, type Found } from "./friends";
import { squads } from "./squad";

type Detail = { title: string; mods: { id: string; fileId: number | null; name: string; version: string | null }[] };
type Installed = { profile: string; queued: number; already: number; failed: string[] };

export default function FriendCard({ friend, say, onChanged }: { friend: Found; say: (error: unknown) => string; onChanged: () => void }) {
  const { t } = useTranslation();
  const [builds, setBuilds] = useState<Build[] | null>(null);
  const [mine, setMine] = useState<{ id: string; name: string }[] | null>(null);
  const [sent, setSent] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");

  useEffect(() => {
    let stale = false;
    friendBuilds(friend.id).then((b) => !stale && setBuilds(b), (e) => !stale && (setBuilds([]), setNote(say(e))));
    squads.list().then((l) => !stale && setMine(l), (e) => !stale && (setMine([]), setNote(say(e))));
    return () => {
      stale = true;
    };
    // the words of an error do not change what is asked
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [friend.id]);

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setNote("");
    try {
      await work();
    } catch (e) {
      setNote(say(e));
    }
    setBusy(false);
  };

  const install = (id: string) =>
    run(async () => {
      const build = await call<Detail>("pack_api", { method: "GET", path: `/api/packs/${id}/`, body: null });
      const r = await call<Installed>("pack_install", { name: build.title, mods: build.mods.map((m) => ({ id: m.id, fileId: m.fileId, name: m.name, version: m.version })) });
      setNote([t("community.installed", { name: r.profile, queued: r.queued, already: r.already }), r.failed.length ? t("community.failed", { list: r.failed.join(", ") }) : ""].join(" "));
      onChanged();
      void call("pack_api", { method: "POST", path: `/api/packs/${id}/install/`, body: null }).catch(() => {});
    });

  return (
    <div className="fr-card">
      <h3>{t("friends.hisBuilds")}</h3>
      {!builds ? (
        <p className="fr-note" role="status">{t("friends.looking")}</p>
      ) : builds.length ? (
        <ul>
          {builds.map((b) => (
            <li key={b.id}>
              <span>
                <b>{b.title}</b>
                <small>{[b.heroes.slice(0, 2).join(", "), t("friends.mods", { count: b.modCount })].filter(Boolean).join(" · ")}</small>
              </span>
              <button type="button" className="btn btn-sm" disabled={busy} onClick={() => install(b.id)}>{t("friends.install")}</button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="fr-note">{t("friends.noBuilds")}</p>
      )}
      <h3>{t("friends.toSquad")}</h3>
      {mine && !mine.length && <p className="fr-note">{t("friends.noSquad")}</p>}
      <div className="fr-acts">
        {(mine ?? []).map((s) => (
          <button key={s.id} type="button" className="btn btn-sm btn-primary" disabled={busy || sent.includes(s.id)} onClick={() => run(async () => {
            await inviteFriend(friend.id, s.id);
            setSent((x) => [...x, s.id]);
          })}>
            {t(sent.includes(s.id) ? "friends.invited" : "friends.into", { name: s.name })}
          </button>
        ))}
      </div>
      {note && <p className="fr-note" role="status">{note}</p>}
    </div>
  );
}
