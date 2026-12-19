// Builds published by players (keamods.ru): browse, open, install, publish your own.
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type Profile } from "../../lib/api";
import { openExternal } from "../../lib/open";
import Select from "../../components/Select";
import "./community.css";

interface Author { id: number; name: string; avatar: string | null }
interface Summary { id: string; title: string; author: Author; cover: string | null; heroes: string[]; modCount: number; likes: number; installs: number; comments: number }
interface PackMod { id: string; fileId: string | null; name: string; version: string | null; hero: string | null; category: string | null; thumbnail: string | null }
interface Comment { id: number; author: Author; body: string; createdAt: number; canDelete: boolean }
interface Detail extends Summary { description: string; mods: PackMod[]; liked: boolean; mine: boolean; commentList: Comment[] }
interface Installed { profile: string; queued: number; already: number; failed: string[] }
type Note = { bad?: boolean; text: string } | null;

const api = <T,>(path: string, method = "GET", body?: unknown) => call<T>("pack_api", { method, path: `/api/packs/${path}`, body: body ?? null });

export default function Community({ builds, onInstalled }: { builds: Profile[] | null; onInstalled: () => void }) {
  const { t, i18n } = useTranslation();
  const [sort, setSort] = useState<"new" | "popular">("new");
  const [hero, setHero] = useState("");
  const [text, setText] = useState("");
  const [mine, setMine] = useState(false);
  const [page, setPage] = useState(1);
  const [items, setItems] = useState<Summary[] | null>(null);
  const [heroes, setHeroes] = useState<string[]>([]);
  const [more, setMore] = useState(false);
  const [open, setOpen] = useState<Detail | null>(null);
  const [me, setMe] = useState<Author | null>(null);
  const [code, setCode] = useState<string | null>(null);
  const [note, setNote] = useState<Note>(null);
  const [version, setVersion] = useState(0);
  const [form, setForm] = useState<{ build: string; title: string; description: string; editing?: string } | null>(null);
  const [comment, setComment] = useState("");
  const [busy, setBusy] = useState(false);
  const waiting = useRef(0);

  const fail = useCallback(
    (e: unknown) => {
      const s = String(e).replace(/^Error: /, "");
      const key = s.startsWith("site:") ? s.slice(5).split(":")[0] : "server";
      if (key === "auth") setMe(null);
      setNote({ bad: true, text: t(`community.errors.${key}`, { defaultValue: t("community.errors.server") }) });
    },
    [t],
  );

  useEffect(() => {
    void call<Author | null>("account_status").then(setMe, () => {});
    return () => {
      waiting.current++;
    };
  }, []);

  useEffect(() => {
    let stale = false;
    const id = setTimeout(() => {
      const q = new URLSearchParams({ sort, hero, q: text.trim(), page: String(page), ...(mine ? { mine: "1" } : {}) });
      api<{ items: Summary[]; heroes: string[]; hasMore: boolean }>(`?${q}`).then(
        (d) => {
          if (stale) return;
          setItems((prev) => (page === 1 ? d.items : [...(prev ?? []), ...d.items]));
          setHeroes(d.heroes);
          setMore(d.hasMore);
        },
        (e) => {
          if (stale) return;
          setItems([]);
          fail(e);
        },
      );
    }, text ? 300 : 0);
    return () => {
      stale = true;
      clearTimeout(id);
    };
  }, [sort, hero, text, mine, page, version, fail]);

  const reset = <T,>(set: (v: T) => void) => (v: T) => {
    set(v);
    setPage(1);
  };
  const show = (id: string) => {
    setNote(null);
    setForm(null);
    api<Detail>(`${id}/`).then(setOpen, fail);
  };

  const signIn = async () => {
    try {
      const link = await call<{ secret: string; code: string }>("account_link", { lang: i18n.language });
      setCode(link.code);
      const mineRun = ++waiting.current;
      for (let i = 0; i < 150 && mineRun === waiting.current; i++) {
        await new Promise((r) => setTimeout(r, 2000));
        const author = await call<Author | null>("account_poll", { secret: link.secret });
        if (author) {
          setMe(author);
          break;
        }
      }
    } catch (e) {
      fail(e);
    }
    setCode(null);
  };
  const signOut = async () => {
    await call("account_logout").catch(() => {});
    setMe(null);
    setMine(false);
  };

  const run = async (job: () => Promise<void>) => {
    setBusy(true);
    setNote(null);
    try {
      await job();
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };

  const install = (b: Detail) =>
    run(async () => {
      const r = await call<Installed>("pack_install", { name: b.title, mods: b.mods.map((m) => ({ id: m.id, fileId: m.fileId, name: m.name, version: m.version })) });
      setNote({ bad: r.failed.length > 0, text: [t("community.installed", { name: r.profile, queued: r.queued, already: r.already }), r.failed.length ? t("community.failed", { list: r.failed.join(", ") }) : ""].join(" ") });
      onInstalled();
      void api(`${b.id}/install/`, "POST").catch(() => {});
    });

  const act = (action: string, body: unknown, done?: string) =>
    run(async () => {
      await api(`${open!.id}/${action}/`, "POST", body);
      setOpen(await api<Detail>(`${open!.id}/`));
      if (done) setNote({ text: done });
    });

  const publish = () =>
    run(async () => {
      const f = form!;
      const mods = f.build ? await call<PackMod[]>("pack_draft", { profileId: Number(f.build) }) : open!.mods;
      if (mods.length === 0) {
        setNote({ bad: true, text: t("community.emptyBuild") });
        return;
      }
      const body = { title: f.title, description: f.description, mods: mods.map((m) => ({ id: m.id, fileId: m.fileId })) };
      const made = await api<{ id: string }>(f.editing ? `${f.editing}/` : "", f.editing ? "PUT" : "POST", body);
      setForm(null);
      setVersion((v) => v + 1);
      setPage(1);
      setOpen(await api<Detail>(`${made.id}/`));
      setNote({ text: t("community.published") });
    });

  const remove = () =>
    run(async () => {
      if (!window.confirm(t("community.deleteConfirm"))) return;
      await api(`${open!.id}/`, "DELETE");
      setOpen(null);
      setPage(1);
      setVersion((v) => v + 1);
    });

  const buildOptions = (builds ?? []).map((p) => ({ value: String(p.id), label: p.name }));

  return (
    <section className="view community">
      <header className="view-head">
        <div className="view-title-row">
          {open || form ? (
            <button className="btn btn-quiet" onClick={() => (setOpen(null), setForm(null), setNote(null))}>
              {t("community.back")}
            </button>
          ) : (
            <h1 className="view-title">{t("community.title")}</h1>
          )}
          <div className="cm-account">
            {me ? (
              <>
                <span className="note">{me.name}</span>
                <button className="btn btn-sm btn-quiet" onClick={() => void signOut()}>
                  {t("community.signOut")}
                </button>
                {!form && (
                  <button className="btn btn-primary" onClick={() => (setOpen(null), setNote(null), setForm({ build: buildOptions[0]?.value ?? "", title: buildOptions[0]?.label ?? "", description: "" }))}>
                    {t("community.publish")}
                  </button>
                )}
              </>
            ) : code ? (
              <span className="note">{t("community.waiting", { code })}</span>
            ) : (
              <button className="btn" onClick={() => void signIn()}>
                {t("community.signIn")}
              </button>
            )}
          </div>
        </div>
      </header>

      {note && (
        <p className={`note ${note.bad ? "note-warn" : ""}`} role="status">
          {note.text}
        </p>
      )}

      {form ? (
        <form
          className="cm-form"
          onSubmit={(e) => {
            e.preventDefault();
            void publish();
          }}
        >
          {buildOptions.length === 0 && !form.editing ? (
            <p className="note">{t("community.noBuilds")}</p>
          ) : (
            <>
              <Select
                label={t("community.fromBuild")}
                value={form.build}
                onChange={(v) => setForm({ ...form, build: v, title: form.editing ? form.title : (buildOptions.find((o) => o.value === v)?.label ?? "") })}
                options={[...(form.editing ? [{ value: "", label: t("community.keepMods") }] : []), ...buildOptions]}
              />
              <input className="field" required minLength={3} maxLength={80} value={form.title} placeholder={t("community.name")} aria-label={t("community.name")} onChange={(e) => setForm({ ...form, title: e.target.value })} />
              <textarea className="field cm-area" rows={5} maxLength={2000} value={form.description} placeholder={t("community.description")} aria-label={t("community.description")} onChange={(e) => setForm({ ...form, description: e.target.value })} />
              <p className="note">{t("community.publishHint")}</p>
              <button className="btn btn-primary" disabled={busy}>
                {form.editing ? t("community.save") : t("community.publish")}
              </button>
            </>
          )}
        </form>
      ) : open ? (
        <article className="cm-detail">
          <h2 className="view-title">{open.title}</h2>
          <p className="note">
            {open.author.name} · {t("community.stats", { mods: open.modCount, likes: open.likes, installs: open.installs })}
          </p>
          <div className="cm-actions">
            <button className="btn btn-primary" disabled={busy} onClick={() => void install(open)}>
              {t("community.install")}
            </button>
            <button className="btn" disabled={busy || !me} aria-pressed={open.liked} onClick={() => void act("like", {})}>
              {open.liked ? t("community.unlike") : t("community.like")}
            </button>
            {open.mine && (
              <>
                <button className="btn btn-quiet" onClick={() => (setForm({ build: "", title: open.title, description: open.description, editing: open.id }), setNote(null))}>
                  {t("community.edit")}
                </button>
                <button className="btn btn-quiet" disabled={busy} onClick={() => void remove()}>
                  {t("community.delete")}
                </button>
              </>
            )}
            {!open.mine && (
              <button className="btn btn-quiet" disabled={busy || !me} onClick={() => void act("report", { commentId: 0, reason: "" }, t("community.reported"))}>
                {t("community.report")}
              </button>
            )}
          </div>
          {open.description && <p className="cm-text">{open.description}</p>}
          <ul className="cm-mods">
            {open.mods.map((m) => (
              <li key={m.id}>
                <button onClick={() => void openExternal(`https://gamebanana.com/mods/${m.id}`)}>
                  {m.thumbnail ? <img src={m.thumbnail} alt="" loading="lazy" /> : <span className="cm-ph">{m.name.slice(0, 1)}</span>}
                  <b>{m.name}</b>
                  <small>{m.hero ?? m.category}</small>
                </button>
              </li>
            ))}
          </ul>
          <h3 className="cm-sub">{t("community.comments")}</h3>
          {me ? (
            <form
              className="cm-form"
              onSubmit={(e) => {
                e.preventDefault();
                void act("comment", { body: comment }).then(() => setComment(""));
              }}
            >
              <textarea className="field cm-area" rows={2} maxLength={600} value={comment} placeholder={t("community.commentPlaceholder")} aria-label={t("community.commentPlaceholder")} onChange={(e) => setComment(e.target.value)} />
              <button className="btn" disabled={busy || !comment.trim()}>
                {t("community.send")}
              </button>
            </form>
          ) : (
            <p className="note">{t("community.signInToTalk")}</p>
          )}
          <ul className="cm-comments">
            {open.commentList.map((c) => (
              <li key={c.id}>
                <p>
                  <b>{c.author.name}</b> <small className="note">{new Date(c.createdAt * 1000).toLocaleDateString(i18n.language)}</small>
                </p>
                <p className="cm-text">{c.body}</p>
                <div className="cm-actions">
                  {me && (
                    <button className="btn btn-sm btn-quiet" onClick={() => void act("report", { commentId: c.id, reason: "" }, t("community.reported"))}>
                      {t("community.report")}
                    </button>
                  )}
                  {c.canDelete && (
                    <button className="btn btn-sm btn-quiet" onClick={() => void act("uncomment", { commentId: c.id })}>
                      {t("community.delete")}
                    </button>
                  )}
                </div>
              </li>
            ))}
          </ul>
        </article>
      ) : (
        <>
          <div className="toolbar cm-bar">
            <div className="seg" role="radiogroup" aria-label={t("community.order")}>
              {(["new", "popular"] as const).map((v) => (
                <button key={v} role="radio" aria-checked={sort === v} className="seg-btn" onClick={() => reset(setSort)(v)}>
                  {t(`community.sort_${v}`)}
                </button>
              ))}
            </div>
            <Select className="select-filter" label={t("community.hero")} value={hero} onChange={reset(setHero)} options={[{ value: "", label: t("community.allHeroes") }, ...heroes.map((h) => ({ value: h, label: h }))]} />
            <input className="field search" value={text} placeholder={t("community.search")} aria-label={t("community.search")} onChange={(e) => reset(setText)(e.target.value)} />
            {me && (
              <button className="btn" aria-pressed={mine} onClick={() => reset(setMine)(!mine)}>
                {mine ? t("community.showAll") : t("community.mine")}
              </button>
            )}
          </div>
          {items === null && <p className="note">{t("community.loading")}</p>}
          {items?.length === 0 && !note && <p className="note">{t("community.empty")}</p>}
          <ul className="cm-grid">
            {items?.map((b) => (
              <li key={b.id}>
                <button className="cm-card" onClick={() => show(b.id)}>
                  {b.cover ? <img src={b.cover} alt="" loading="lazy" /> : <span className="cm-ph">KAE MODS</span>}
                  <span className="cm-body">
                    <b>{b.title}</b>
                    <small>{b.author.name}</small>
                    {b.heroes.length > 0 && <small>{b.heroes.slice(0, 4).join(" · ")}</small>}
                    <small>{t("community.stats", { mods: b.modCount, likes: b.likes, installs: b.installs })}</small>
                  </span>
                </button>
              </li>
            ))}
          </ul>
          {more && (
            <button className="btn" onClick={() => setPage(page + 1)}>
              {t("community.more")}
            </button>
          )}
        </>
      )}
    </section>
  );
}
