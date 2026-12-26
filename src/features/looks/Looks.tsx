/** The workshop of looks on the heroes page: saved looks, codes to and from friends, sealed parcels. */
import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Leave from "../../components/Leave";
import Icon from "../../components/Icons";
import { call, type InstalledMod } from "../../lib/api";
import type { ForeignGroup } from "../../lib/foreign";
import { formatBytes, humanizeError } from "../../lib/format";
import { HEROES, type Hero } from "../../lib/heroes";
import { looksApi, modPage, tintsOf, type Inspect, type Look, type LookPreview, type ModState, type Shelf } from "../../lib/looks";
import "./looks.css";

type Props = {
  hero: Hero;
  /** Changes of the installed mods ask for a new check of what a look needs. */
  mods: InstalledMod[] | null;
  groups: ForeignGroup[];
  /** A code for another hero opens that hero. */
  onHero: (name: string) => void;
  onPreview: (p: LookPreview | null) => void;
  /** A look was put on or taken off: mods are switched, the viewer reads the colours again. */
  onChanged: () => void;
};

type Pasted = { look: Look; parcel: boolean; accepted: boolean };
type Ask =
  | { kind: "save" }
  | { kind: "paste" }
  | { kind: "code"; look: Look }
  | { kind: "rename"; id: number; name: string }
  | { kind: "delete"; id: number; name: string }
  | { kind: "reply"; to: Look };

const AUTHOR = "kae.lookAuthor";
const readAuthor = () => {
  try {
    return localStorage.getItem(AUTHOR) ?? "";
  } catch {
    return "";
  }
};

const heroFor = (code: string) => HEROES.find((h) => h.codes[0] === code);

export default function Looks({ hero, mods, groups, onHero, onPreview, onChanged }: Props) {
  const { t } = useTranslation();
  const code = hero.codes[0];
  const [shelf, setShelf] = useState<Shelf & { hero: string }>({ hero: "", looks: [], worn: null });
  const [picked, setPicked] = useState<number | "pasted" | null>(null);
  const [pasted, setPasted] = useState<Pasted | null>(null);
  const [inspect, setInspect] = useState<{ of: Look; result: Inspect } | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [note, setNote] = useState("");
  // bumped after installs and wearing, so that what is here is looked at again
  const [rev, setRev] = useState(0);

  const say = useCallback(
    (e: unknown) => {
      const raw = e instanceof Error ? e.message : String(e);
      const [first, ...rest] = raw.split(":");
      return first.startsWith("look_") || first === "not_a_look" || first === "addon_missing"
        ? t(`looks.err.${first}`, { name: rest.join(":"), defaultValue: t("looks.err.generic") })
        : humanizeError(t, e);
    },
    [t],
  );
  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    setNote("");
    try {
      await work();
    } catch (e) {
      setError(say(e));
    } finally {
      setBusy(false);
    }
  };

  const reload = useCallback(async () => {
    const s = await looksApi.state(code);
    setShelf({ hero: code, looks: s?.looks ?? [], worn: s?.worn ?? null });
  }, [code]);
  useEffect(() => {
    setError("");
    setNote("");
    setPicked((p) => (p === "pasted" && pasted?.look.hero === code ? p : null));
    reload().catch((e) => setError(say(e)));
  }, [code]);

  const mine = shelf.hero === code ? shelf.looks : [];
  const worn = shelf.hero === code ? shelf.worn : null;
  const saved = typeof picked === "number" ? (mine.find((s) => s.id === picked) ?? null) : null;
  const guest = picked === "pasted" && pasted?.look.hero === code ? pasted : null;
  const look = guest?.look ?? saved?.look ?? null;
  /** A parcel is not shown before the player agrees. */
  const sealed = !!guest?.parcel && !guest.accepted;
  const found = inspect && inspect.of === look ? inspect.result : null;

  useEffect(() => {
    if (!look) return;
    let stale = false;
    looksApi.inspect(look, hero.codes).then(
      (result) => !stale && result && setInspect({ of: look, result }),
      (e) => !stale && setError(say(e)),
    );
    return () => {
      stale = true;
    };
  }, [look, mods, groups, rev]);

  const skin = found?.mods.find((m) => m.role === "skin") ?? null;
  const skinHere = !skin || skin.status === "here" || skin.status === "other";
  const forbidden = found?.mods.some((m) => m.forbidden) ?? false;
  const missing = found?.mods.filter((m) => m.status === "missing") ?? [];
  const size = missing.reduce((n, m) => n + (m.size ?? 0), 0);

  useEffect(() => {
    if (!look) return onPreview(null);
    // until the check answers the viewer keeps what it shows, so it does not blink
    if (!found && !sealed) return;
    // a parcel shows the hero only; without the skin its colours have nothing to lie on
    const plain = sealed || !skinHere;
    onPreview({
      addon: plain ? null : (found?.skin_file ?? null),
      tints: plain ? {} : tintsOf(look),
      hidden: plain ? [] : look.hidden,
      title: sealed ? t("looks.parcel") : look.name,
    });
  }, [look, found, sealed]);
  useEffect(() => () => onPreview(null), []);

  const open = (p: Pasted) => {
    const to = heroFor(p.look.hero);
    if (!to) throw new Error("look_bad:hero");
    // the hero's own key is what the shelf and the game files are looked up by
    setPasted(p);
    setPicked("pasted");
    if (to.name !== hero.name) onHero(to.name);
  };

  const paste = (text: string) =>
    run(async () => {
      const sent = await looksApi.read(text);
      open({ look: sent.look, parcel: sent.parcel, accepted: false });
      setAsk(null);
    });

  const after = async (repair: boolean) => {
    // the repaired copy of the model is in front of ours, so it is made again as well
    if (repair) await call("repair_models", { auto: true });
    onChanged();
    setRev((n) => n + 1);
    await reload();
  };
  const wear = (l: Look, parcel: boolean) =>
    run(async () => {
      const r = await looksApi.wear(l, hero.codes, parcel);
      if (guest) {
        setPasted(null);
        setPicked(null);
      }
      await after(r.repair);
      setNote(r.missed > 0 ? t("looks.wornMissed", { count: r.missed }) : t("looks.wornNow"));
    });
  const takeOff = () =>
    run(async () => {
      const r = await looksApi.back(code);
      await after(r.repair);
      setNote(t("looks.returned"));
    });
  const keep = (w: NonNullable<Shelf["worn"]>) =>
    run(async () => {
      await looksApi.keep(code);
      // what came from a friend goes to the shelf, to be found again
      if (!mine.some((s) => s.look.name === w.look.name && s.look.author === w.look.author)) await looksApi.put(w.look, null);
      await reload();
      setNote(t("looks.kept"));
    });
  const save = (name: string, author: string) =>
    run(async () => {
      try {
        localStorage.setItem(AUTHOR, author);
      } catch {
        /* asked for again next time */
      }
      const now = await looksApi.now(code, hero.codes);
      const s = await looksApi.put({ ...now, name, author }, null);
      await reload();
      setPicked(s.id);
      setAsk(null);
    });
  const update = (id: number, was: Look) =>
    run(async () => {
      const now = await looksApi.now(code, hero.codes);
      await looksApi.put({ ...now, name: was.name, author: was.author, based_on: was.based_on }, id);
      await reload();
      setNote(t("looks.updated"));
    });
  const remix = (from: Look) =>
    run(async () => {
      const copy: Look = { ...from, name: t("looks.remixName", { name: from.name }), author: readAuthor(), based_on: { name: from.name, author: from.author } };
      const s = await looksApi.put(copy, null);
      await reload();
      setPicked(s.id);
      setNote(t("looks.remixed"));
    });
  const install = (m: ModState) =>
    run(async () => {
      try {
        await call("enqueue_install", { modId: m.id, fileId: m.file_id });
      } catch (e) {
        // the author has removed that file since: the current one is taken
        if (!String(e).includes("no_files")) throw e;
        await call("enqueue_install", { modId: m.id, fileId: null });
      }
      setNote(t("looks.installing"));
    });
  const openPage = (id: string) =>
    run(async () => {
      const { openUrl } = await import("@tauri-apps/plugin-opener");
      await openUrl(modPage(id));
    });

  const parts = (l: Look) =>
    [
      l.skin === undefined ? t("looks.gameSkin") : l.mods[l.skin]?.name,
      l.colors.length > 0 && t("looks.colors", { count: l.colors.length }),
      l.hidden.length > 0 && t("looks.hidden", { count: l.hidden.length }),
      l.abilities.some((a) => a.tint) && t("looks.effects"),
      l.abilities.some((a) => a.sound !== undefined) && t("looks.sounds"),
    ].filter(Boolean) as string[];
  const swatches = (l: Look) => [...new Set([...l.colors, ...l.abilities.flatMap((a) => (a.tint ? [a.tint] : []))].map((c) => Math.round(c.hue)))].slice(0, 5);

  const modList = (list: ModState[]) =>
    list.length > 0 && (
      <ul className="looks-mods">
        {list.map((m, i) => (
          <li key={i}>
            <div>
              <b>{m.name}</b>
              <span className="note">
                {t(`looks.role.${m.role}`)} · <span className={`looks-status is-${m.status}`}>{t(`looks.status.${m.status}`)}</span>
                {m.status === "missing" && m.size != null && ` · ${formatBytes(m.size)}`}
                {m.status === "other" && m.version && m.have_version && ` · ${t("looks.versions", { theirs: m.version, mine: m.have_version })}`}
                {m.nsfw && " · 18+"}
              </span>
              {m.status === "other" && <span className="note looks-warn">{t("looks.otherNote")}</span>}
              {m.forbidden && <span className="note looks-warn">{t("looks.forbidden")}</span>}
            </div>
            {m.id && (
              <button type="button" className="btn btn-sm" onClick={() => void openPage(m.id!)}>
                {t("looks.page")}
              </button>
            )}
            {m.status === "missing" && m.id && (
              <button type="button" className="btn btn-sm btn-primary" disabled={busy} onClick={() => void install(m)}>
                {t("looks.install")}
              </button>
            )}
          </li>
        ))}
      </ul>
    );

  return (
    <div className="looks">
      {worn && (
        <div className="block looks-worn" role="status">
          <div>
            <b>{t(worn.parcel ? "looks.wornParcel" : "looks.wornTitle", { name: worn.look.name })}</b>
            <p className="note">
              {worn.look.author && `${t("looks.by", { author: worn.look.author })} · `}
              {t("looks.wornText")}
            </p>
          </div>
          <div className="looks-actions">
            <button type="button" className="btn btn-sm btn-primary" disabled={busy} onClick={() => void keep(worn)}>
              {t("looks.keep")}
            </button>
            <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void takeOff()}>
              {t("looks.back")}
            </button>
            <button type="button" className="btn btn-sm" disabled={busy} onClick={() => setAsk({ kind: "reply", to: worn.look })}>
              {t("looks.reply")}
            </button>
          </div>
        </div>
      )}

      <div className="looks-actions">
        <button type="button" className="btn btn-primary" disabled={busy} onClick={() => setAsk({ kind: "save" })}>
          {t("looks.save")}
        </button>
        <button type="button" className="btn" disabled={busy} onClick={() => setAsk({ kind: "paste" })}>
          {t("looks.paste")}
        </button>
      </div>
      {error && !ask && (
        <p className="note looks-warn" role="alert">
          {error}
        </p>
      )}
      {note && (
        <p className="note" role="status">
          {note}
        </p>
      )}

      <div className="looks-grid">
        {pasted?.look.hero === code && (
          <button type="button" className={`looks-card ${pasted.parcel && !pasted.accepted ? "is-parcel" : ""}`} aria-pressed={picked === "pasted"} onClick={() => setPicked("pasted")}>
            <span className="looks-tag">{t(pasted.parcel ? "looks.parcel" : "looks.fromCode")}</span>
            <b>{pasted.parcel && !pasted.accepted ? t("looks.parcelSealed") : pasted.look.name}</b>
          </button>
        )}
        {mine.map((s) => (
          <button type="button" key={s.id} className="looks-card" aria-pressed={picked === s.id} onClick={() => setPicked(s.id)}>
            <span className="looks-swatches" aria-hidden="true">
              {swatches(s.look).map((h) => (
                <i key={h} style={{ background: `hsl(${(h + 360) % 360} 65% 58%)` }} />
              ))}
            </span>
            <b>{s.look.name}</b>
            <span className="note">{parts(s.look).join(" · ")}</span>
          </button>
        ))}
      </div>
      {mine.length === 0 && !pasted && <p className="note">{t("looks.empty", { name: hero.name })}</p>}

      {look && sealed && (
        <div className="block looks-detail looks-sealed">
          <span className="looks-seal" aria-hidden="true">
            <Icon name="dice" size={26} />
          </span>
          <h3 className="block-title">{t("looks.parcelTitle", { name: hero.name })}</h3>
          <p className="note">{t("looks.checked")}</p>
          {found && (
            <p>
              <b>{missing.length === 0 ? t("looks.allHere") : t("looks.toDownload", { count: missing.length, size: formatBytes(size) })}</b>
            </p>
          )}
          {missing.some((m) => m.nsfw) && <p className="note looks-warn">{t("looks.nsfw")}</p>}
          {forbidden && <p className="note looks-warn">{t("looks.parcelForbidden")}</p>}
          <div className="looks-actions">
            <button type="button" className="btn btn-primary" disabled={busy || !found || forbidden} onClick={() => setPasted((p) => p && { ...p, accepted: true })}>
              {t("looks.accept")}
            </button>
            <button
              type="button"
              className="btn"
              onClick={() => {
                setPasted(null);
                setPicked(null);
              }}
            >
              {t("looks.decline")}
            </button>
          </div>
        </div>
      )}

      {look && !sealed && (
        <div className="block looks-detail">
          <h3 className="block-title">{look.name}</h3>
          <p className="note">
            {[look.author && t("looks.by", { author: look.author }), look.based_on && t("looks.basedOn", { name: look.based_on.name, author: look.based_on.author || "—" })].filter(Boolean).join(" · ")}
          </p>
          <ul className="looks-chips">
            {parts(look).map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
          {found ? modList(found.mods) : <p className="note">{t("looks.checking")}</p>}
          {found && !skinHere && <p className="note looks-warn">{t("looks.noSkin")}</p>}
          <div className="looks-actions">
            <button type="button" className="btn btn-primary" disabled={busy || !found || !skinHere || forbidden} onClick={() => void wear(look, guest?.parcel ?? false)}>
              {t("looks.wear")}
            </button>
            <button type="button" className="btn" disabled={busy} onClick={() => void remix(look)}>
              {t("looks.remix")}
            </button>
            <button type="button" className="btn" disabled={busy} onClick={() => setAsk({ kind: "code", look })}>
              {t("looks.copy")}
            </button>
          </div>
          {saved && (
            <div className="looks-actions looks-minor">
              <button type="button" className="btn btn-sm" disabled={busy} onClick={() => void update(saved.id, saved.look)}>
                {t("looks.update")}
              </button>
              <button type="button" className="btn btn-sm" onClick={() => setAsk({ kind: "rename", id: saved.id, name: saved.look.name })}>
                {t("looks.rename")}
              </button>
              <button type="button" className="btn btn-sm" onClick={() => setAsk({ kind: "delete", id: saved.id, name: saved.look.name })}>
                {t("looks.delete")}
              </button>
            </div>
          )}
        </div>
      )}

      <Leave top>
        {ask && (
          <>
            <div
              className="scrim"
              onClick={() => {
                setAsk(null);
                setError("");
              }}
            />
            <div
              className="modal-wrap"
              onClick={() => {
                setAsk(null);
                setError("");
              }}
            >
              <Window
                ask={ask}
                hero={hero}
                looks={mine.map((s) => s.look)}
                suggested={t("looks.defaultName", { name: hero.name, n: mine.length + 1 })}
                busy={busy}
                error={error}
                say={say}
                onClose={() => {
                  setAsk(null);
                  setError("");
                }}
                onSave={(name, author) => void save(name, author)}
                onPaste={(text) => void paste(text)}
                onRename={(id, name) =>
                  void run(async () => {
                    await looksApi.rename(id, name);
                    await reload();
                    setAsk(null);
                  })
                }
                onDelete={(id) =>
                  void run(async () => {
                    await looksApi.remove(id);
                    setPicked(null);
                    await reload();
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

type WindowProps = {
  ask: Ask;
  hero: Hero;
  looks: Look[];
  suggested: string;
  busy: boolean;
  error: string;
  say: (e: unknown) => string;
  onClose: () => void;
  onSave: (name: string, author: string) => void;
  onPaste: (code: string) => void;
  onRename: (id: number, name: string) => void;
  onDelete: (id: number) => void;
};

/** The dialog of the workshop: one box, what is in it depends on the question. */
function Window({ ask, hero, looks, suggested, busy, error, say, onClose, onSave, onPaste, onRename, onDelete }: WindowProps) {
  const { t } = useTranslation();
  const [name, setName] = useState(ask.kind === "rename" ? ask.name : suggested);
  const [author, setAuthor] = useState(readAuthor);
  const [text, setText] = useState("");
  // the code window: an open code or a sealed parcel, and for a reply which look goes back
  const [parcel, setParcel] = useState(ask.kind === "reply");
  const [chosen, setChosen] = useState<Look | null>(ask.kind === "code" ? ask.look : null);
  const [made, setMade] = useState<{ code: string; failed: string }>({ code: "", failed: "" });
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!chosen) return;
    let stale = false;
    setCopied(false);
    looksApi.code(chosen, parcel).then(
      (code) => !stale && setMade({ code, failed: "" }),
      (e) => !stale && setMade({ code: "", failed: say(e) }),
    );
    return () => {
      stale = true;
    };
  }, [chosen, parcel]);

  const answer = async (from: Look | null) => {
    if (ask.kind !== "reply") return;
    try {
      setChosen(from ?? { ...(await looksApi.now(hero.codes[0], hero.codes)), name: t("looks.replyName", { name: ask.to.name }).slice(0, 60), author });
    } catch (e) {
      setMade({ code: "", failed: say(e) });
    }
  };

  const title = t(`looks.ask.${ask.kind}`);
  return (
    <Dialog label={title} className="confirm looks-window" onClose={onClose}>
      <h2>{title}</h2>
      {ask.kind === "save" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (name.trim()) onSave(name.trim(), author.trim());
          }}
        >
          <p className="note">{t("looks.saveText")}</p>
          <label>
            <span>{t("looks.name")}</span>
            <input className="field" value={name} maxLength={60} onChange={(e) => setName(e.target.value)} autoFocus />
          </label>
          <label>
            <span>{t("looks.author")}</span>
            <input className="field" value={author} maxLength={40} onChange={(e) => setAuthor(e.target.value)} />
          </label>
          <Buttons ok={t("looks.saveOk")} disabled={busy || !name.trim()} onClose={onClose} />
        </form>
      )}
      {ask.kind === "rename" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (name.trim()) onRename(ask.id, name.trim());
          }}
        >
          <input className="field" aria-label={t("looks.name")} value={name} maxLength={60} onChange={(e) => setName(e.target.value)} autoFocus />
          <Buttons ok={t("looks.saveOk")} disabled={busy || !name.trim()} onClose={onClose} />
        </form>
      )}
      {ask.kind === "delete" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            onDelete(ask.id);
          }}
        >
          <p className="note">{t("looks.deleteText", { name: ask.name })}</p>
          <Buttons ok={t("looks.delete")} disabled={busy} onClose={onClose} />
        </form>
      )}
      {ask.kind === "paste" && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (text.trim()) onPaste(text);
          }}
        >
          <textarea className="field looks-code" aria-label={t("looks.codeLabel")} placeholder="kael1:…" rows={5} value={text} onChange={(e) => setText(e.target.value)} autoFocus spellCheck={false} />
          <Buttons ok={t("looks.open")} disabled={busy || !text.trim()} onClose={onClose} />
        </form>
      )}
      {ask.kind === "reply" && !chosen && (
        <div className="looks-reply">
          <p className="note">{t("looks.replyText")}</p>
          <button type="button" className="btn" onClick={() => void answer(null)}>
            {t("looks.replyNow")}
          </button>
          {looks.map((l, i) => (
            <button type="button" key={i} className="btn" onClick={() => void answer(l)}>
              {l.name}
            </button>
          ))}
          {made.failed && <p className="note looks-warn">{made.failed}</p>}
        </div>
      )}
      {(ask.kind === "code" || ask.kind === "reply") && chosen && (
        <div>
          <div className="seg" role="radiogroup" aria-label={t("looks.codeKind")}>
            {[false, true].map((p) => (
              <button key={String(p)} type="button" role="radio" aria-checked={parcel === p} className="seg-btn" onClick={() => setParcel(p)}>
                {t(p ? "looks.asParcel" : "looks.asCode")}
              </button>
            ))}
          </div>
          <p className="note">{t(parcel ? "looks.asParcelText" : "looks.asCodeText")}</p>
          {made.failed ? (
            <p className="note looks-warn" role="alert">
              {made.failed}
            </p>
          ) : (
            <textarea className="field looks-code" aria-label={t("looks.codeLabel")} rows={4} readOnly value={made.code} onFocus={(e) => e.target.select()} />
          )}
          <div className="confirm-actions">
            <button type="button" className="btn" onClick={onClose}>
              {t("looks.close")}
            </button>
            <button type="button" className="btn btn-primary" disabled={!made.code} onClick={() => void navigator.clipboard.writeText(made.code).then(() => setCopied(true), () => setMade((m) => ({ ...m, failed: t("looks.err.clipboard") })))}>
              {t(copied ? "looks.copied" : "looks.copy")}
            </button>
          </div>
        </div>
      )}
      {error && (
        <p className="note looks-warn" role="alert">
          {error}
        </p>
      )}
    </Dialog>
  );
}

function Buttons({ ok, disabled, onClose }: { ok: string; disabled: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="confirm-actions">
      <button type="button" className="btn" onClick={onClose}>
        {t("looks.cancel")}
      </button>
      <button type="submit" className="btn btn-primary" disabled={disabled}>
        {ok}
      </button>
    </div>
  );
}
