/** "My city": the player's own pictures on the posters and banners of the map. */
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import Dialog from "../../components/Dialog";
import Icon from "../../components/Icons";
import Leave from "../../components/Leave";
import Range from "../../components/Range";
import { call } from "../../lib/api";
import { humanizeError } from "../../lib/format";
import { deal, draw, MIDDLE, type Frame, type Spot } from "./crop";
import "./city.css";

const GROUPS = ["theatre", "boards", "signs", "banners"] as const;
const TYPES = "image/png,image/jpeg,image/webp";

async function open(file: File): Promise<ImageBitmap> {
  if (!TYPES.split(",").includes(file.type) || file.size > 40 << 20) throw new Error("not_a_picture");
  // a photo of a phone is far larger than a poster
  const full = await createImageBitmap(file).catch(() => Promise.reject(new Error("not_a_picture")));
  const part = Math.min(1, 4096 / Math.max(full.width, full.height));
  if (part === 1) return full;
  const small = await createImageBitmap(full, { resizeWidth: Math.max(1, Math.round(full.width * part)), resizeHeight: Math.max(1, Math.round(full.height * part)), resizeQuality: "high" });
  full.close();
  return small;
}

export default function City({ onBack }: { onBack: () => void }) {
  const { t } = useTranslation();
  const [spots, setSpots] = useState<Spot[] | null>(null);
  /** Not in the game yet: a data address, or null for "as the game has it". */
  const [waiting, setWaiting] = useState<Record<string, string | null>>({});
  const [editing, setEditing] = useState<{ spot: Spot; picture: ImageBitmap } | null>(null);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");
  const [error, setError] = useState("");
  const one = useRef<HTMLInputElement>(null);
  const many = useRef<HTMLInputElement>(null);
  const target = useRef<Spot | null>(null);

  const fail = useCallback(
    (e: unknown) => {
      const raw = e instanceof Error ? e.message : String(e);
      setError(t(`city.err.${raw.split(":")[0]}`, { defaultValue: humanizeError(t, e) }));
    },
    [t],
  );
  const load = useCallback(() => call<Spot[]>("city_state").then(setSpots, fail), [fail]);
  useEffect(() => void load(), [load]);

  const put = async (spot: Spot, file: File | undefined) => {
    if (!file) return;
    setError("");
    try {
      setEditing({ spot, picture: await open(file) });
    } catch (e) {
      fail(e);
    }
  };

  /** Several pictures at once: spread over all the places, each cut to its shape. */
  const spread = async (files: File[]) => {
    if (!files.length || !spots) return;
    setBusy(true);
    setError("");
    const pictures: ImageBitmap[] = [];
    try {
      for (const f of files.slice(0, spots.length)) pictures.push(await open(f));
      const next: Record<string, string | null> = {};
      deal(spots, pictures).forEach((n, i) => (next[spots[i].id] = draw(spots[i], pictures[n], MIDDLE).toDataURL("image/jpeg", 0.92)));
      setWaiting(next);
      setNote(t("city.spread"));
    } catch (e) {
      fail(e);
    } finally {
      pictures.forEach((p) => p.close());
      setBusy(false);
    }
  };

  const save = async (what: Record<string, string | null>) => {
    setBusy(true);
    setError("");
    setNote("");
    try {
      const pictures = Object.fromEntries(Object.entries(what).map(([id, url]) => [id, url && url.slice(url.indexOf(",") + 1)]));
      const r = await call<{ skipped: [string, string][] }>("city_save", { pictures });
      if (r.skipped.length) console.error("city", r.skipped);
      setWaiting({});
      setNote(t(r.skipped.length ? "city.partly" : "city.saved"));
      await load();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };

  const change = (id: string, url: string | null) => {
    setNote("");
    setWaiting((w) => {
      const next = { ...w, [id]: url };
      // back to what is in the game already: nothing to do
      if (url === null && !spots?.find((s) => s.id === id)?.mine) delete next[id];
      return next;
    });
  };
  const close = () => {
    editing?.picture.close();
    setEditing(null);
  };

  const count = Object.keys(waiting).length;
  const mine = spots?.filter((s) => s.mine) ?? [];
  return (
    <div className="view city">
      <header className="view-head view-title-row city-head">
        <div>
          <h1 className="view-title">{t("city.title")}</h1>
          <p className="view-sub">{t("city.subtitle")}</p>
        </div>
        <div className="head-actions">
          <button type="button" className="btn-icon" onClick={onBack} aria-label={t("city.back")} title={t("city.back")}><Icon name="left" size={16} /></button>
          <button type="button" className="btn" disabled={busy || !spots?.length} onClick={() => many.current?.click()}>
            {t("city.many")}
          </button>
          {mine.length > 0 && (
            <button type="button" className="btn" disabled={busy} onClick={() => void save(Object.fromEntries(mine.map((s) => [s.id, null])))}>
              {t("city.clear")}
            </button>
          )}
          <button type="button" className="btn btn-primary" disabled={busy || !count} onClick={() => void save(waiting)}>
            {busy ? t("city.saving") : t("city.save")}
          </button>
        </div>
      </header>
      <input ref={one} type="file" accept={TYPES} hidden onChange={(e) => (target.current && void put(target.current, e.target.files?.[0]), (e.target.value = ""))} />
      <input ref={many} type="file" accept={TYPES} multiple hidden onChange={(e) => (void spread([...(e.target.files ?? [])]), (e.target.value = ""))} />
      <p className="note" role="status">
        {note || (count ? t("city.waiting", { count }) : t("city.only"))}
      </p>
      {error && (
        <p className="note city-error" role="alert">
          {error}
        </p>
      )}
      {spots?.length === 0 && <p className="note">{t("city.none")}</p>}
      {spots &&
        GROUPS.map((g) => {
          const list = spots.filter((s) => s.group === g);
          return (
            list.length > 0 && (
              <section key={g} className="block">
                <h2 className="block-title">{t(`city.groups.${g}`)}</h2>
                <ul className="city-grid">
                  {list.map((s, i) => {
                    const changed = s.id in waiting;
                    const own = changed ? waiting[s.id] : s.mine;
                    const name = `${t(`city.groups.${g}`)} ${i + 1}`;
                    return (
                      <li key={s.id}>
                        <button
                          type="button"
                          className={`city-spot ${own ? "is-mine" : ""} ${changed ? "is-waiting" : ""}`}
                          style={{ aspectRatio: `${s.width} / ${s.height}` }}
                          disabled={busy}
                          aria-label={`${name}: ${t("city.choose")}`}
                          onClick={() => {
                            target.current = s;
                            one.current?.click();
                          }}
                        >
                          {(own ?? s.original) && <img src={own ?? s.original ?? ""} alt="" draggable={false} />}
                        </button>
                        {own && (
                          <button type="button" className="btn-icon city-off" disabled={busy} aria-label={`${name}: ${t("city.reset")}`} title={t("city.reset")} onClick={() => change(s.id, null)}>
                            <Icon name="close" size={14} />
                          </button>
                        )}
                      </li>
                    );
                  })}
                </ul>
              </section>
            )
          );
        })}
      <Leave top>
        {editing && (
          <>
            <div className="scrim" />
            <div className="modal-wrap" onClick={close}>
              <Crop
                spot={editing.spot}
                picture={editing.picture}
                onClose={close}
                onDone={(url) => {
                  change(editing.spot.id, url);
                  close();
                }}
              />
            </div>
          </>
        )}
      </Leave>
    </div>
  );
}

/** Which part of the picture goes on the poster: drag to move, the slider or the wheel to come closer. */
function Crop({ spot, picture, onClose, onDone }: { spot: Spot; picture: ImageBitmap; onClose: () => void; onDone: (url: string) => void }) {
  const { t } = useTranslation();
  const [frame, setFrame] = useState<Frame>(MIDDLE);
  const canvas = useRef<HTMLCanvasElement>(null);
  const grip = useRef<{ x: number; y: number } | null>(null);
  useEffect(() => {
    // the picture is let go of while the window fades away
    if (canvas.current && picture.width) draw(spot, picture, frame, canvas.current);
  }, [spot, picture, frame]);

  const zoom = (to: number) => setFrame((f) => ({ ...f, zoom: Math.min(5, Math.max(1, to)) }));
  const move = (dx: number, dy: number) =>
    setFrame((f) => {
      const box = canvas.current!.getBoundingClientRect();
      const scale = Math.max(box.width / picture.width, box.height / picture.height) * f.zoom;
      const at = (v: number, by: number, side: number, seen: number) => {
        const room = side * scale - seen;
        return room < 1 ? 0.5 : Math.min(1, Math.max(0, v - by / room));
      };
      return { ...f, x: at(f.x, dx, picture.width, box.width), y: at(f.y, dy, picture.height, box.height) };
    });
  return (
    <Dialog label={t("city.cropTitle")} className="confirm city-crop" onClose={onClose}>
      <h2>{t("city.cropTitle")}</h2>
      <canvas
        ref={canvas}
        tabIndex={0}
        role="img"
        aria-label={t("city.cropHint")}
        style={{ aspectRatio: `${spot.width} / ${spot.height}` }}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          grip.current = { x: e.clientX, y: e.clientY };
        }}
        onPointerMove={(e) => {
          if (!grip.current) return;
          move(e.clientX - grip.current.x, e.clientY - grip.current.y);
          grip.current = { x: e.clientX, y: e.clientY };
        }}
        onPointerUp={() => (grip.current = null)}
        onPointerCancel={() => (grip.current = null)}
        onWheel={(e) => zoom(frame.zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1))}
        onKeyDown={(e) => {
          const by = { ArrowLeft: [12, 0], ArrowRight: [-12, 0], ArrowUp: [0, 12], ArrowDown: [0, -12] }[e.key];
          if (!by) return;
          e.preventDefault();
          move(by[0], by[1]);
        }}
      />
      <p className="note">{t("city.cropHint")}</p>
      <Range value={frame.zoom} min={1} max={5} step={0.01} aria-label={t("city.zoom")} onChange={zoom} />
      <div className="confirm-actions">
        <button type="button" className="btn" onClick={onClose}>
          {t("city.cancel")}
        </button>
        <button type="button" className="btn btn-primary" onClick={() => onDone(draw(spot, picture, frame).toDataURL("image/jpeg", 0.92))}>
          {t("city.ok")}
        </button>
      </div>
    </Dialog>
  );
}
