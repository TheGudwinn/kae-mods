import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { call, type Category } from "../../lib/api";
import { catName } from "../../lib/format";
import { heroColor, useHeroPortraits } from "../../lib/portraits";
import CatIcon from "../../components/CatIcon";
import Icon from "../../components/Icons";
import { Fold } from "../../components/Leave";

type Props = { cats: Category[] | null; category: number | null; sub: number | null; off: boolean; sounds: boolean; onChoose: (category: number | null, sub: number | null) => void; /** Tells the names of the sections once they are known. */ onNames: (parent: number | null, list: Category[]) => void };
const short = (n: number) => (n >= 1000 ? `${(n / 1000).toFixed(1)}k` : String(n));

/** The sections of the catalog as on the site: a tree with icons and counts, heroes under Skins. */
export default function CatTree({ cats, category, sub, off, sounds, onChoose, onNames }: Props) {
  const { t } = useTranslation();
  const portrait = useHeroPortraits();
  const [kids, setKids] = useState<Record<number, Category[]>>({});
  const [open, setOpen] = useState<number[]>([]);
  const [find, setFind] = useState("");
  const wanted = find.trim().toLowerCase();
  const skins = cats?.find((c) => c.name === "Skins")?.id;

  const load = (id: number) => {
    if (kids[id]) return;
    call<Category[]>("list_categories", { parent: id, sounds }).then(
      (r) => (onNames(id, r), setKids((k) => ({ ...k, [id]: r.filter((c) => c.item_count > 0).sort((a, b) => a.name.localeCompare(b.name)) }))),
      () => {},
    );
  };
  useEffect(() => {
    if (cats) onNames(null, cats);
  }, [cats, onNames]);
  // heroes are what people look for most, so Skins starts open; so does the section chosen elsewhere
  useEffect(() => {
    for (const id of [skins, category]) {
      if (id == null || !cats?.find((c) => c.id === id)?.has_children) continue;
      load(id);
      setOpen((o) => (o.includes(id) ? o : [...o, id]));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `load` only reads what is already there
  }, [skins, category]);

  const hit = (c: Category) => !wanted || c.name.toLowerCase().includes(wanted) || catName(t, c.name).toLowerCase().includes(wanted);
  const toggle = (id: number) => {
    load(id);
    setOpen((o) => (o.includes(id) ? o.filter((x) => x !== id) : [...o, id]));
  };

  const nothing = !!wanted && !!cats && !cats.some((c) => hit(c) || (kids[c.id] ?? []).some(hit));

  return (
    <aside className="block cat-side">
      <input className="field" type="search" value={find} placeholder={t(sounds ? "catalog.treeFindSound" : "catalog.treeFind")} aria-label={t(sounds ? "catalog.treeFindSound" : "catalog.treeFind")} onChange={(e) => setFind(e.target.value)} />
      <nav aria-label={t("catalog.category")}>
        {nothing && (
          <div className="cat-none" role="status">
            <p>{t("catalog.treeNone")}</p>
            <button className="btn btn-sm" onClick={() => setFind("")}>
              {t("catalog.treeClear")}
            </button>
          </div>
        )}
        {!nothing && <button className="cat-row" aria-pressed={!off && category === null} onClick={() => onChoose(null, null)}>
          <CatIcon name="all" />
          <span>{t(sounds ? "catalog.allSounds" : "catalog.allMods")}</span>
        </button>}
        {cats === null && Array.from({ length: 6 }, (_, i) => <div key={i} className="skeleton cat-wait" aria-hidden="true" />)}
        {cats?.map((c) => {
          const list = (kids[c.id] ?? []).filter((k) => hit(k) || hit(c));
          if (!hit(c) && list.length === 0) return null;
          const shown = open.includes(c.id) || (!!wanted && list.length > 0);
          return (
            <div key={c.id}>
              <div className="cat-line">
                <button className="cat-row" aria-pressed={!off && category === c.id && sub === null} onClick={() => onChoose(c.id, null)}>
                  {sounds && c.icon ? <img className="cat-ico" src={c.icon} alt="" loading="lazy" /> : <CatIcon name={sounds && c.name !== "Other/Misc" ? "Sounds" : c.name} />}
                  <span>{catName(t, c.name)}</span>
                  <small>{short(c.item_count)}</small>
                </button>
                {c.has_children && (
                  <button className="cat-open" aria-expanded={shown} aria-label={t("catalog.subsOf", { name: catName(t, c.name) })} onClick={() => toggle(c.id)}>
                    <Icon name="down" size={14} />
                  </button>
                )}
              </div>
              <Fold open={shown && list.length > 0}>
                {list.map((k) => {
                  const face = portrait(k.name) ?? k.icon ?? undefined;
                  return (
                    <button key={k.id} className="cat-row cat-child" aria-pressed={!off && sub === k.id} onClick={() => onChoose(c.id, k.id)}>
                      {face ? <img className="cat-ico" src={face} alt="" loading="lazy" style={{ backgroundColor: heroColor(k.name) }} /> : <i aria-hidden="true" />}
                      <span>{catName(t, k.name)}</span>
                      <small>{short(k.item_count)}</small>
                    </button>
                  );
                })}
              </Fold>
            </div>
          );
        })}
      </nav>
    </aside>
  );
}
