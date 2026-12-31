/** A lasting group of friends: everybody's heroes on one scene, always in the looks they wear now. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { createPortal } from "react-dom";
import Dialog from "../../components/Dialog";
import Icon from "../../components/Icons";
import Leave from "../../components/Leave";
import MoreMenu from "../../components/MoreMenu";
import Select from "../../components/Select";
import type { InstalledMod } from "../../lib/api";
import type { ForeignGroup } from "../../lib/foreign";
import { formatBytes } from "../../lib/format";
import { HEROES } from "../../lib/heroes";
import type { Skin } from "../../lib/heroSkins";
import { tintsOf, type Inspect } from "../../lib/looks";
import { still } from "../../lib/motion";
import { useHeroPortraits } from "../../lib/portraits";
import { useSiteAccount } from "../account/account";
import { heroByCode, toDownload, wornBy } from "../party/apply";
import { STAGINGS, type StagingId } from "../skins/scene/stagings";
import { saveCapture } from "../skins/viewerConfig";
import TeamScene, { type SceneHero, type TeamSceneHandle } from "../party/TeamScene";
import { choices, fresh, inviteCode, sealedFor, theirs, type Member, type Shared } from "./model";
import Parcels from "./Parcels";
import SquadChat from "./SquadChat";
import type { PartProps } from "./parts";
import TeamAlbum from "./TeamAlbum";
import Week from "./Week";
import { clearJob, current, dress, inspect, LOOKS, mail, mine, picks, refreshMine, settled, squadError, squads, undress, useJob, useSquad, wearable, type Invited } from "./squad";
import "../party/scene.css";
import "../party/party.css";
import "./squad.css";

const bare = (file: string) => file.replace(/\.disabled$/, "");
const keyOf = (m: Member, s: Shared) => `${m.id}:${s.look.hero}:${s.at}`;
type Ask = "create" | "join" | "add" | "rename" | "leave" | "delete" | { kick: Member };

type Props = { byHero: Map<string, Skin[]>; mods: InstalledMod[] | null; groups: ForeignGroup[]; onChanged: () => void; onAlbum: () => void; under: HTMLElement | null };
type Tab = "team" | "chat" | "parcels" | "week" | "album";

export default function SquadPage({ byHero, mods, groups, onChanged, onAlbum, under }: Props) {
  const { t, i18n } = useTranslation();
  const portrait = useHeroPortraits();
  const id = current.use();
  const picked = picks.use();
  const answered = settled.use();
  const worn = wornBy.use();
  const job = useJob();
  const scene = useRef<TeamSceneHandle>(null);
  const [list, setList] = useState<{ id: string; name: string }[] | null>(null);
  const [staging, setStaging] = useState<StagingId>("photo");
  const [selected, setSelected] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [tab, setTab] = useState<Tab>(() => (mail.get() ? "parcels" : "team"));
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const [found, setFound] = useState<Record<string, Inspect>>({});
  /** Whose other hero is looked at: the player's number to the hero. */
  const [viewed, setViewed] = useState<Record<number, string>>({});

  const installedIds = useMemo(() => new Set([...(mods ?? []).map((m) => m.remote_id), ...groups.map((g) => g.id)].filter((x): x is string => !!x)), [mods, groups]);

  const forget = useRef(() => {});
  const fail = useCallback(
    (e: unknown) => {
      if (String(e).includes("site:auth")) forget.current();
      setError(squadError(t, e));
    },
    [t],
  );
  const account = useSiteAccount(fail);
  forget.current = account.forget;
  const me = account.me?.id ?? null;

  const gone = useCallback(
    (e: unknown) => {
      if (String(e).includes("not_found")) {
        // left, sent away or deleted
        current.set(null);
        setList((l) => l && l.filter((s) => s.id !== id));
      }
      fail(e);
    },
    [fail, id],
  );
  const [squad, setSquad] = useSquad(me ? id : null, gone);

  useEffect(() => {
    if (!me) return setList(null);
    let stale = false;
    squads.list().then((l) => {
      if (stale) return;
      setList(l);
      // another account on this computer has other squads
      if (!l.some((s) => s.id === current.get())) current.set(l[0]?.id ?? null);
    }, fail);
    return () => {
      stale = true;
    };
  }, [me, fail]);
  useEffect(() => clearJob, []);
  // a window starts without the errors of the page
  useEffect(() => {
    if (ask) setError("");
  }, [ask]);

  // the player's own looks follow what the heroes wear
  useEffect(() => {
    if (!squad || job.step || !mods) return;
    const timer = setTimeout(() => void refreshMine(squad).then((s) => s && setSquad(s), (e) => console.error("squad looks", e)), 1500);
    return () => clearTimeout(timer);
    // once for every change of the mods, not for every answer of the site
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [squad?.id, mods, groups, job.step]);

  // what of each look is here; asked one after another, the catalog is a public site
  useEffect(() => {
    if (!squad || job.step) return;
    let stale = false;
    void (async () => {
      for (const m of squad.members)
        for (const s of m.looks) {
          const state = await inspect(s.look).catch((e) => (console.error("squad look", e), null));
          if (stale) return;
          if (state) setFound((f) => ({ ...f, [keyOf(m, s)]: state }));
        }
    })();
    return () => {
      stale = true;
    };
  }, [squad, mods, groups, job.step]);

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    setNote("");
    try {
      await work();
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      setBusy(false);
    }
  };
  const enter = (s: { id: string; name: string }) => {
    setList((l) => [...(l ?? []).filter((x) => x.id !== s.id), { id: s.id, name: s.name }]);
    current.set(s.id);
    setAsk(null);
  };
  const out = (squadId: string) => {
    const rest = (list ?? []).filter((s) => s.id !== squadId);
    setList(rest);
    current.set(rest[0]?.id ?? null);
    setAsk(null);
  };

  const mineNow = squad?.members.find((m) => m.id === squad.me);
  const own = squad?.owner === squad?.me;
  const share = (looks: Shared[], shown: string | null) => squads.looks(squad!.id, looks.map((s) => s.look), shown).then(setSquad);
  const invite = () =>
    run(async () => {
      // an old link is replaced by the owner's launcher without asking
      const s = own && squad!.invite.expires * 1000 < Date.now() + 3600_000 ? await squads.invite(squad!.id) : squad!;
      setSquad(s);
      if (s.invite.expires * 1000 < Date.now()) throw new Error("invite_old");
      await navigator.clipboard.writeText(`${s.site}/${i18n.language.startsWith("ru") ? "ru" : "en"}/squad/?code=${s.invite.code}`).catch(() => Promise.reject(new Error("clipboard")));
      setNote(t("squad.copied"));
    });

  if (!me)
    return (
      <div className="block sq-door">
        <b>{t("squad.emptyTitle")}</b>
        <p>{t("squad.signInText")}</p>
        {account.code ? (
          <p role="status">{t("community.waiting", { code: account.code })}</p>
        ) : (
          <button type="button" className="btn btn-primary" disabled={account.busy} onClick={() => void account.signIn()}>
            {t("community.signIn")}
          </button>
        )}
        {error && <p className="pt-warn" role="alert">{error}</p>}
      </div>
    );

  const seen = (m: Member) => m.looks.find((s) => s.look.hero === (viewed[m.id] ?? m.shown)) ?? m.looks[0];
  const members: SceneHero[] = (squad?.members ?? []).flatMap((m) => {
    const s = seen(m);
    const state = s && found[keyOf(m, s)];
    if (!s || !state) return [];
    const { look } = s;
    const hero = heroByCode(look.hero)!;
    const here = wearable(look, state);
    const file = here && state.skin_file ? bare(state.skin_file) : null;
    const code = file && (byHero.get(hero.name) ?? []).find((x) => x.file === file)?.code;
    return [
      {
        id: String(m.id),
        hero: hero.name,
        skin: file ? { file, code: code || hero.codes[0] } : null,
        title: m.name,
        note: here ? hero.name : t("party.noSkin"),
        look: { tints: here ? tintsOf(look) : {} },
      },
    ];
  });

  const friends = squad ? theirs(squad, picked) : [];
  const unanswered = squad ? fresh(squad, picked, answered) : [];
  const size = toDownload(friends.flatMap((c) => found[keyOf(c.member, c.shared)]?.mods ?? [])).reduce((n, m) => n + (m.size ?? 0), 0);
  const shared = squad ? choices(squad, picked) : [];
  const disputed = shared.filter((c) => c.from.length > 1);
  const locked = busy || !!job.step;
  // an older site does not send some of them
  const tabs = squad ? (["team", "chat", "parcels", "week", "album"] as const).filter((x) => x === "team" || x === "chat" || squad[x]) : [];
  const now = tabs.find((x) => x === tab) ?? "team";
  const part: PartProps | null = squad && { squad, onSquad: setSquad, byHero, locked, busy, error, run, onNote: setNote, onChanged };

  return (
    <div className="wd">
      <div className="pt-actions">
        {(list ?? []).map((s) => (
          <button key={s.id} type="button" className="wd-chip" aria-pressed={s.id === id} disabled={locked} onClick={() => current.set(s.id)}>
            <span>{squad?.id === s.id ? squad.name : s.name}</span>
          </button>
        ))}
        <button type="button" className="btn btn-sm" disabled={locked} onClick={() => setAsk("create")}>
          {t("squad.create")}
        </button>
        <button type="button" className="btn btn-sm" disabled={locked} onClick={() => setAsk("join")}>
          {t("squad.join")}
        </button>
        {squad && (
          <>
            <span className="pt-gap" />
            <button type="button" className="btn btn-sm sq-drop" disabled={locked} onClick={() => setAsk(own ? "delete" : "leave")}>
              <Icon name={own ? "trash" : "close"} size={14} />
              {t(own ? "squad.delete" : "squad.leave")}
            </button>
          </>
        )}
      </div>

      {list?.length === 0 && (
        <div className="block sq-door">
          <b>{t("squad.emptyTitle")}</b>
          <p>{t("squad.emptyText")}</p>
        </div>
      )}

      {!error && (list === null || (list.length > 0 && !squad)) && (
        <div className="sq-wait" role="status">
          <span className="note">{t("squad.loading")}</span>
          <i className="skeleton sq-wait-stage" />
          <i className="skeleton" />
        </div>
      )}

      {squad && now !== "team" && (
        <header className="sq-head">
          <h2>{t(`squad.tabs.${now}`)}</h2>
          <p className="note">{t(`squad.how.${now}`)}</p>
          {note && <p className="note" role="status">{note}</p>}
        </header>
      )}
      {part && now === "parcels" && <Parcels key={squad!.id} {...part} />}
      {part && now === "week" && <Week key={squad!.id} {...part} week={squad!.week!} />}
      {part && now === "album" && <TeamAlbum key={squad!.id} {...part} album={squad!.album!} installed={installedIds} onAlbum={onAlbum} />}
      {squad && now === "team" && (
        <>
          <section className="block wd-stage">
            <div className="wd-bar">
              <div className="seg" role="radiogroup" aria-label={t("scene.staging")}>
                {STAGINGS.map((s) => (
                  <button key={s.id} type="button" className="seg-btn" role="radio" aria-checked={staging === s.id} onClick={() => setStaging(s.id)}>
                    {t(`scene.stagings.${s.id}`)}
                  </button>
                ))}
              </div>
              <div className="wd-tools">
                <button type="button" className="btn-icon" aria-label={t("scene.resetCamera")} title={t("scene.resetCamera")} onClick={() => scene.current?.reset()}>
                  <Icon name="refresh" size={16} />
                </button>
                <button
                  type="button"
                  className="btn btn-sm"
                  disabled={locked || loading || !members.length}
                  onClick={() =>
                    void run(async () => {
                      const blob = await scene.current?.shot();
                      if (blob && (await saveCapture(blob, "squad", "png", t("skins.vw.saveShot")))) setNote(t("skins.vw.saved"));
                    })
                  }
                >
                  <Icon name="camera" size={16} /> {t("skins.vw.saveShot")}
                </button>
              </div>
            </div>
            <div className="wd-view">
              <TeamScene ref={scene} members={members} staging={staging} playing={!still()} labels selected={selected} onSelect={setSelected} onOpen={setSelected} onBusy={setLoading} />
              {!squad.members.some((m) => m.looks.length) && (
                <div className="pt-start">
                  <b>{t("squad.noLooks")}</b>
                  <p>{t("squad.noLooksText")}</p>
                </div>
              )}
            </div>
          </section>

          <div className="pt-actions">
            <button type="button" className="btn" disabled={locked || squad.members.length >= squad.max} onClick={() => void invite()}>
              {t("squad.invite")}
            </button>
            <button type="button" className="btn" disabled={locked || (mineNow?.looks.length ?? 0) >= LOOKS} onClick={() => setAsk("add")}>
              {t("squad.share")}
            </button>
            {own && <MoreMenu
              label={t("squad.more")}
              disabled={locked}
              className="btn-icon"
              items={[
                ...(own
                  ? [
                      { label: t("squad.rename"), onClick: () => setAsk("rename") },
                      { label: t("squad.newLink"), onClick: () => void run(async () => (setSquad(await squads.invite(squad.id)), setNote(t("squad.linkChanged")))) },
                    ]
                  : []),
                ...(own ? [{ label: t("squad.leave"), danger: true, onClick: () => setAsk("leave") }] : []),
              ]}
            >
              <Icon name="more" size={16} />
            </MoreMenu>}
            <span className="pt-gap" />
            {worn.length > 0 && (
              <button type="button" className="btn" disabled={locked} onClick={() => void undress(t, onChanged)}>
                {t("party.back")}
              </button>
            )}
            <button type="button" className="btn btn-primary" disabled={locked || !friends.length} title={t("squad.wearHint")} onClick={() => void dress(squad, friends, t, onChanged)}>
              {t(size ? "squad.wearSize" : "squad.wear", { size: formatBytes(size) })}
            </button>
          </div>
          <p className="note" role="status">
            {job.step || note || job.note || (unanswered.length ? t("squad.fresh", { count: unanswered.length }) : t("squad.hint"))}
          </p>
        </>
      )}
      {(error || job.errors.length > 0) && !ask && (
        <ul className="pt-errors" role="alert">
          {[error, ...job.errors].filter(Boolean).map((e) => (
            <li key={e}>{e}</li>
          ))}
        </ul>
      )}

      {under && squad && createPortal(
        <section className="sq-under">
      {tabs.length > 1 && (
        <div className="seg sq-tabs" role="radiogroup" aria-label={t("squad.mode.squad")}>
          {tabs.map((x) => (
            <button key={x} type="button" className="seg-btn" role="radio" aria-checked={now === x} onClick={() => setTab(x)}>
              {t(`squad.tabs.${x}`)}
              {x === "parcels" && sealedFor(squad!) > 0 && <span className="tab-badge">{sealedFor(squad!)}</span>}
            </button>
          ))}
        </div>
      )}

      {squad && now === "chat" && <SquadChat squad={squad.id} me={squad.me} members={squad.members} mods={mods} onError={fail} onChanged={onChanged} />}

      {squad && now === "team" && (
        <ul className="sq-list">
          {squad.members.map((m) => (
            <li key={m.id} className={`block sq-member ${selected === String(m.id) ? "is-on" : ""}`}>
              <div className="sq-who">
                {m.avatar ? <img src={m.avatar} alt="" /> : <span className="wd-card-ph" aria-hidden="true">{m.name.slice(0, 1)}</span>}
                <div>
                  <b>{m.name}</b>
                  <span className="note">{[m.id === squad.me && t("squad.you"), m.id === squad.owner && t("squad.owner")].filter(Boolean).join(" · ") || t("squad.friend")}</span>
                </div>
                {own && m.id !== squad.me && (
                  <button type="button" className="btn-icon" disabled={locked} aria-label={`${t("squad.kick")}: ${m.name}`} title={t("squad.kick")} onClick={() => setAsk({ kick: m })}>
                    <Icon name="close" size={16} />
                  </button>
                )}
              </div>
              {!m.looks.length && <p className="note">{t(m.id === squad.me ? "squad.shareFirst" : "squad.nothingYet")}</p>}
              <ul className="sq-looks">
                {m.looks.map((s) => {
                  const hero = heroByCode(s.look.hero)!;
                  const pic = portrait(hero.name);
                  const state = found[keyOf(m, s)];
                  const lacks = state?.mods.filter((x) => x.status === "missing").length ?? 0;
                  const isNew = unanswered.some((c) => c.member.id === m.id && c.hero === s.look.hero);
                  return (
                    <li key={s.look.hero}>
                      <button
                        type="button"
                        className="sq-look"
                        aria-pressed={seen(m) === s}
                        disabled={locked}
                        onClick={() => {
                          setViewed((v) => ({ ...v, [m.id]: s.look.hero }));
                          if (m.id === squad.me && m.shown !== s.look.hero) void run(() => share(m.looks, s.look.hero));
                        }}
                      >
                        {pic ? <img src={pic} alt="" /> : <span className="wd-card-ph" aria-hidden="true">{hero.name.slice(0, 1)}</span>}
                        <span>
                          <b>{hero.name}</b>
                          <span className="note">
                            {!state ? t("looks.checking") : lacks ? t("party.lacks", { count: lacks }) : t("party.allHere")}
                            {state?.mods.some((x) => x.nsfw) && " · 18+"}
                          </span>
                        </span>
                        {isNew && <em>{t("squad.new")}</em>}
                      </button>
                      {m.id === squad.me && (
                        <button type="button" className="btn-icon" disabled={locked} aria-label={`${t("squad.unshare")}: ${hero.name}`} title={t("squad.unshare")} onClick={() => void run(() => { const rest = m.looks.filter((x) => x !== s); return share(rest, rest.some((x) => x.look.hero === m.shown) ? m.shown : (rest[0]?.look.hero ?? null)); })}>
                          <Icon name="close" size={14} />
                        </button>
                      )}
                    </li>
                  );
                })}
              </ul>
            </li>
          ))}
        </ul>
      )}
      {now === "team" && disputed.length > 0 && (
        <section className="block sq-picks">
          <h2 className="block-title">{t("squad.picksTitle")}</h2>
          <p className="note">{t("squad.picksText")}</p>
          {disputed.map((c) => (
            <div key={c.hero}>
              <b>{heroByCode(c.hero)!.name}</b>
              <Select
                value={String(c.member.id)}
                label={`${t("squad.picksTitle")} ${heroByCode(c.hero)!.name}`}
                options={c.from.map((m) => ({ value: String(m.id), label: m.id === squad!.me ? t("squad.mine") : m.name }))}
                onChange={(v) => picks.set((p) => ({ ...p, [`${squad!.id}:${c.hero}`]: Number(v) }))}
              />
            </div>
          ))}
        </section>
      )}

        </section>,
        under,
      )}

      <Leave top>
        {ask && (
          <>
            <div className="scrim" />
            <div className="modal-wrap" onClick={() => setAsk(null)}>
              <Window
                ask={ask}
                name={squad?.name ?? ""}
                taken={mineNow?.looks.map((s) => s.look.hero) ?? []}
                busy={busy}
                error={error}
                onClose={() => {
                  setAsk(null);
                  setError("");
                }}
                onDone={(value) =>
                  void run(async () => {
                    if (ask === "create") enter(await squads.create(value));
                    else if (ask === "join") enter(await squads.join(value));
                    else if (ask === "rename") setSquad(await squads.rename(squad!.id, value));
                    else if (ask === "add") {
                      const look = await mine(value, t("party.lookName", { name: heroByCode(value)!.name }));
                      const local = look.mods.find((m) => !m.id);
                      if (local) throw new Error("local_mod");
                      const before = mineNow?.looks ?? [];
                      await share([...before, { at: 0, look }], mineNow?.shown ?? value);
                    } else if (ask === "leave") return void (await squads.leave(squad!.id), out(squad!.id));
                    else if (ask === "delete") return void (await squads.remove(squad!.id), out(squad!.id));
                    else setSquad(await squads.kick(squad!.id, ask.kick.id));
                    setAsk(null);
                  })
                }
              />
            </div>
          </>
        )}
      </Leave>
    </div>
  );
}

type WindowProps = { ask: Ask; name: string; taken: string[]; busy: boolean; error: string; onClose: () => void; onDone: (value: string) => void };

function Window({ ask, name, taken, busy, error, onClose, onDone }: WindowProps) {
  const { t } = useTranslation();
  const kind = typeof ask === "string" ? ask : "kick";
  const heroes = useMemo(() => HEROES.filter((h) => !taken.includes(h.codes[0])).map((h) => ({ value: h.codes[0], label: h.name })), [taken]);
  const [hero, setHero] = useState(heroes[0]?.value ?? "");
  const [text, setText] = useState(kind === "rename" ? name : "");
  const [invited, setInvited] = useState<{ code: string; to: Invited } | null>(null);
  const [problem, setProblem] = useState("");
  const code = kind === "join" ? inviteCode(text) : null;
  const title = t(`squad.ask.${kind}`, { name: typeof ask === "string" ? name : ask.kick.name });

  // who invites is shown before joining
  const look = async () => {
    setProblem("");
    if (!code) return setProblem(t("squad.err.bad_link"));
    await squads.invited(code).then(
      (to) => setInvited({ code, to }),
      (e) => setProblem(squadError(t, e)),
    );
  };
  const submit = () => {
    if (kind === "join") return invited ? onDone(invited.code) : void look();
    onDone(kind === "add" ? hero : text.trim());
  };
  return (
    <Dialog label={title} className="confirm pt-window" onClose={onClose}>
      <h2>{title}</h2>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <p className="note">{invited ? t("squad.invitedBy", { name: invited.to.name, owner: invited.to.owner.name, count: invited.to.count }) : t(`squad.askText.${kind}`)}</p>
        {(kind === "create" || kind === "rename") && <input className="field" aria-label={t("squad.name")} placeholder={t("squad.name")} value={text} maxLength={40} onChange={(e) => setText(e.target.value)} autoFocus />}
        {kind === "join" && !invited && <input className="field" aria-label={t("squad.link")} placeholder="https://kaemods.cc/…/squad/?code=…" value={text} onChange={(e) => setText(e.target.value)} spellCheck={false} autoFocus />}
        {kind === "add" && <Select value={hero} label={t("party.hero")} options={heroes} onChange={setHero} />}
        {(problem || error) && (
          <p className="note pt-warn" role="alert">
            {problem || error}
          </p>
        )}
        <div className="confirm-actions">
          <button type="button" className="btn" onClick={onClose}>
            {t("looks.cancel")}
          </button>
          <button type="submit" className="btn btn-primary" disabled={busy || ((kind === "create" || kind === "rename" || kind === "join") && !text.trim()) || (invited?.to.full && !invited.to.member)}>
            {t(kind === "join" && !invited ? "squad.next" : `squad.do.${kind}`)}
          </button>
        </div>
        {invited?.to.full && !invited.to.member && <p className="note pt-warn">{t("squad.err.squad_full")}</p>}
      </form>
    </Dialog>
  );
}
