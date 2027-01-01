import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type InstalledMod } from "../../lib/api";
import { chatSince, say, tellOnPlay, type Message, type SharedMod } from "./chat";
import type { Member } from "./model";
import { fromCode } from "../../lib/crosshair";
import Icon from "../../components/Icons";

type Props = { squad: string; me: number; members: Member[]; mods: InstalledMod[] | null; onError: (e: unknown) => void; onChanged: () => void };

export default function SquadChat({ squad, me, members, mods, onError, onChanged }: Props) {
  const { t, i18n } = useTranslation();
  const [list, setList] = useState<Message[]>([]);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");
  const tell = tellOnPlay.use();
  const last = useRef(0);
  const box = useRef<HTMLUListElement>(null);

  const take = useCallback((next: Message[]) => {
    if (next.length === 0) return;
    last.current = next[next.length - 1]!.n;
    // a newer list of mods replaces the member's earlier one, as on the site
    setList((old) => {
      const fresh = next.filter((m) => !old.some((o) => o.n === m.n));
      const replaced = new Set(fresh.filter((m) => m.kind === "mods" || m.kind === "kit").map((m) => `${m.kind}:${m.member}`));
      return [...old.filter((m) => !replaced.has(`${m.kind}:${m.member}`)), ...fresh];
    });
  }, []);

  useEffect(() => {
    setList([]);
    last.current = 0;
    let stale = false;
    const look = () => void chatSince(squad, last.current).then((m) => !stale && take(m), (e) => !stale && last.current === 0 && onError(e));
    look();
    const timer = setInterval(() => !document.hidden && look(), 5_000);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  }, [squad, take, onError]);
  useEffect(() => {
    box.current?.scrollTo(0, box.current.scrollHeight);
  }, [list]);

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    try {
      await work();
    } catch (e) {
      onError(e);
    } finally {
      setBusy(false);
    }
  };
  const share = () =>
    run(async () => {
      const ids = (mods ?? []).filter((m) => m.enabled).map((m) => m.id);
      const shared = await call<SharedMod[]>("shared_mods", { ids });
      if (shared.length === 0) return setNote(t("squad.chat.noMods"));
      take(await say(squad, { kind: "mods", mods: shared }, last.current));
    });
  const install = (from: string, list: SharedMod[]) =>
    run(async () => {
      const r = await call<{ profile: string; queued: number }>("pack_install", { name: t("squad.chat.buildName", { name: from }), mods: list });
      setNote(t("squad.chat.installed", { name: r.profile, count: r.queued }));
      onChanged();
    });

  const takeKit = (from: string, m: Message) =>
    run(async () => {
      const done: string[] = [];
      const crosshair = m.crosshair ? fromCode(m.crosshair) : null;
      if (crosshair) {
        await call("crosshair_apply", { crosshair });
        done.push(t("squad.kit.crosshair"));
      }
      if (m.mods?.length) {
        const r = await call<{ profile: string; queued: number }>("pack_install", { name: t("squad.chat.buildName", { name: from }), mods: m.mods });
        done.push(t("squad.chat.installed", { name: r.profile, count: r.queued }));
        onChanged();
      }
      setNote(done.join(" · "));
    });
  // a config is console commands: it is shown first and set by its own button
  const takeConfig = (cfg: string) =>
    run(async () => {
      const was = await call<string>("autoexec_read");
      await call("autoexec_write", { text: cfg, was });
      setNote(t("squad.kit.cfgSet"));
    });
  const takeGift = (mod: SharedMod) =>
    run(async () => {
      await call("enqueue_install", { modId: mod.id, fileId: mod.fileId });
      setNote(t("squad.gift.queued", { mod: mod.name || mod.id }));
      onChanged();
    });

  const name = (id: number) => members.find((m) => m.id === id)?.name ?? "…";
  const time = (at: number) => new Date(at * 1000).toLocaleTimeString(i18n.language, { hour: "2-digit", minute: "2-digit" });
  const have = new Set((mods ?? []).map((m) => m.remote_id));

  return (
    <section className="block sq-chat">
      <ul ref={box} className="sq-messages" aria-live="polite">
        {list.length === 0 && <li className="note">{t("squad.chat.empty")}</li>}
        {list.map((m) => (
          <li key={m.n} className={m.member === me ? "is-me" : undefined}>
            <small>
              {name(m.member)} · {time(m.at)}
            </small>
            {m.kind === "text" && <p>{m.text}</p>}
            {m.kind === "play" && <p className="note">{t("squad.chat.played")}</p>}
            {m.kind === "kit" && (
              <div className="sq-shared">
                <b>{t("squad.kit.title")}</b>
                <span className="note">{[m.mods?.length ? t("squad.kit.mods", { count: m.mods.length }) : "", m.crosshair ? t("squad.kit.crosshair") : "", m.cfg ? t("squad.kit.cfg") : ""].filter(Boolean).join(" · ")}</span>
                {m.member !== me && (
                  <button type="button" className="btn btn-sm btn-primary" disabled={busy || (!m.mods?.length && !m.crosshair)} onClick={() => void takeKit(name(m.member), m)}>
                    {t("squad.kit.take")}
                  </button>
                )}
                {m.member !== me && m.cfg && (
                  <details>
                    <summary>{t("squad.kit.showCfg")}</summary>
                    <pre className="sq-cfg">{m.cfg}</pre>
                    <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void takeConfig(m.cfg!)}>
                      {t("squad.kit.setCfg")}
                    </button>
                  </details>
                )}
              </div>
            )}
            {m.kind === "gift" && m.mods?.[0] && (
              <div className="sq-shared">
                <b>{m.mods[0].name || m.mods[0].id}</b>
                <span className="note">{!m.to ? t("squad.gift.forAll") : m.to === me ? t("squad.gift.forYou") : t("squad.gift.for", { name: name(m.to) })}</span>
                {m.member !== me && (!m.to || m.to === me) && (
                  <button type="button" className="btn btn-sm" disabled={busy || have.has(m.mods[0].id)} onClick={() => void takeGift(m.mods![0]!)}>
                    {t(have.has(m.mods[0].id) ? "squad.gift.have" : "squad.chat.install")}
                  </button>
                )}
              </div>
            )}
            {m.kind === "mods" && m.mods && (
              <div className="sq-shared">
                <b>{t("squad.chat.shared", { count: m.mods.length })}</b>
                <span className="note">{t("squad.chat.have", { count: m.mods.filter((x) => have.has(x.id)).length })}</span>
                <details>
                  <summary>{t("fixes.moreInfo")}</summary>
                  <ul>
                    {m.mods.map((x) => (
                      <li key={x.id}>{x.name || x.id}</li>
                    ))}
                  </ul>
                </details>
                {m.member !== me && (
                  <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void install(name(m.member), m.mods!)}>
                    {t("squad.chat.install")}
                  </button>
                )}
              </div>
            )}
          </li>
        ))}
      </ul>
      <form
        className="sq-say"
        onSubmit={(e) => {
          e.preventDefault();
          if (!text.trim()) return;
          void run(async () => {
            take(await say(squad, { kind: "text", text }, last.current));
            setText("");
          });
        }}
      >
        <input value={text} maxLength={500} placeholder={t("squad.chat.write")} aria-label={t("squad.chat.write")} onChange={(e) => setText(e.target.value)} />
        <button type="submit" className="btn btn-primary" disabled={busy || !text.trim()} aria-label={t("squad.chat.send")} title={t("squad.chat.send")}><Icon name="send" size={16} /></button>
      </form>
      <div className="row">
        <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void share()}>
          {t("squad.chat.share")}
        </button>
        <label className="check">
          <input type="checkbox" checked={tell} onChange={(e) => tellOnPlay.set(e.target.checked)} />
          {t("squad.chat.tell")}
        </label>
      </div>
      {note && (
        <p className="note" role="status">
          {note}
        </p>
      )}
    </section>
  );
}
