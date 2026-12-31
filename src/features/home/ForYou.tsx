import { useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type AddonContent, type Category, type Mod, type Page } from "../../lib/api";
import { stored } from "../../lib/stored";

type Seen = { at: number; skipped: string[] };
const seen = stored<Seen>("kae.forYou", { at: 0, skipped: [] }, (v): v is Seen => !!v && typeof (v as Seen).at === "number" && Array.isArray((v as Seen).skipped));

const HEROES = 4;

type Props = {
  contents: AddonContent[];
  heroes: Category[];
  have: Set<string | null>;
  queuedIds: Set<string>;
  busy: boolean;
  onOpen: (m: Mod) => void;
  onInstall: (m: Mod) => void;
};

/** The heroes the player dresses up most, by the skins already here. */
export function myHeroes(contents: AddonContent[], heroes: Category[]) {
  const count = new Map<string, number>();
  for (const c of contents) for (const h of c.content.model_heroes ?? []) count.set(h.name, (count.get(h.name) ?? 0) + 1);
  return [...count]
    .sort((a, b) => b[1] - a[1])
    .flatMap(([name]) => heroes.filter((h) => h.name === name))
    .slice(0, HEROES);
}

/** Skins that came out for the player's heroes, and one skin picked for today. */
export default function ForYou({ contents, heroes, have, queuedIds, busy, onOpen, onInstall }: Props) {
  const { t } = useTranslation();
  const store = seen.use();
  // what counts as new stays put while the page is open
  const [since] = useState(() => seen.get().at);
  const mine = useMemo(() => myHeroes(contents, heroes), [contents, heroes]);
  const key = mine.map((h) => h.id).join();
  const [found, setFound] = useState<{ fresh: Mod[]; liked: Mod[] }>({ fresh: [], liked: [] });

  useEffect(() => {
    if (!key) return;
    let stale = false;
    const ask = (sort: "newest" | "most_liked") =>
      Promise.all(mine.map((h) => call<Page>("search_mods", { query: { text: null, category: h.id, sort, page: 1, per_page: 8 } }).then((p) => p.items, () => [] as Mod[]))).then((lists) => lists.flat());
    void Promise.all([ask("newest"), ask("most_liked")]).then(([fresh, liked]) => {
      if (stale) return;
      setFound({ fresh: fresh.sort((a, b) => b.updated_at - a.updated_at), liked });
      seen.set((s) => ({ ...s, at: Math.floor(Date.now() / 1000) }));
    });
    return () => {
      stale = true;
    };
  }, [key]);

  const open = (m: Mod) => !have.has(m.id) && !m.nsfw && !queuedIds.has(m.id);
  const fresh = found.fresh.filter(open).slice(0, 4);
  const pool = found.liked.filter((m) => open(m) && !store.skipped.includes(m.id));
  const today = pool.length > 0 ? pool[Math.floor(Date.now() / 86_400_000) % pool.length] : null;
  if (fresh.length === 0 && !today) return null;

  const row = (m: Mod, actions: React.ReactNode, tag?: string) => (
    <li key={m.id} className="foryou-row">
      <button type="button" className="foryou-mod" onClick={() => onOpen(m)}>
        {m.thumbnail && <img src={m.thumbnail} alt="" loading="lazy" decoding="async" />}
        <span>
          <b>{m.name}</b>
          <small>{[m.category, tag].filter(Boolean).join(" · ")}</small>
        </span>
      </button>
      {actions}
    </li>
  );

  return (
    <div className="foryou">
      {today && (
        <div className="panel">
          <h3 className="panel-title">{t("home.skinDay")}</h3>
          <ul>
            {row(
              today,
              <span className="foryou-actions">
                <button type="button" className="btn btn-sm btn-primary" disabled={busy} onClick={() => onInstall(today)}>
                  {t("drawer.install")}
                </button>
                <button type="button" className="btn btn-sm btn-ghost" onClick={() => seen.set((s) => ({ ...s, skipped: [...s.skipped, today.id].slice(-200) }))}>
                  {t("home.skinSkip")}
                </button>
              </span>,
            )}
          </ul>
        </div>
      )}
      {fresh.length > 0 && (
        <div className="panel">
          <h3 className="panel-title">{t("home.forHeroes", { names: mine.map((h) => h.name).join(", ") })}</h3>
          <ul>
            {fresh.map((m) =>
              row(
                m,
                <button type="button" className="btn btn-sm" disabled={busy} onClick={() => onInstall(m)}>
                  {t("drawer.install")}
                </button>,
                since > 0 && m.updated_at > since ? t("home.newMark") : undefined,
              ),
            )}
          </ul>
        </div>
      )}
    </div>
  );
}
