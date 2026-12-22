// Dev only: point at an element, write what to change. Saved to design/comments.json by the dev server.
type Note = { id: string; text: string; screen: string; element: string; component: string; selector: string; window: string; at: string };

const host = document.createElement("div");
host.id = "kae-dev-comments";
const root = host.attachShadow({ mode: "open" });
root.innerHTML = `
<style>
:host { all: initial; }
* { box-sizing: border-box; font-family: Onest, system-ui, sans-serif; }
.box, .pin, .bar, .pop, .list { position: fixed; z-index: 2147483000; }
.box { border: 2px solid #f5b23d; border-radius: 6px; background: rgb(245 178 61 / .12); pointer-events: none; display: none; }
.box span { position: absolute; left: -2px; top: 100%; max-width: 420px; padding: 3px 8px; background: #f5b23d; color: #1a1206; font-size: 12px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; border-radius: 0 0 6px 6px; }
.box.low span { top: auto; bottom: 100%; border-radius: 6px 6px 0 0; }
.pin { transform: translate(-60%, -40%); min-width: 22px; height: 22px; padding: 0 5px; border: 2px solid #1a1206; border-radius: 11px; background: #f5b23d; color: #1a1206; font-size: 12px; font-weight: 700; line-height: 16px; cursor: pointer; }
.bar { left: 50%; bottom: 14px; transform: translateX(-50%); display: flex; gap: 6px; padding: 5px; border-radius: 999px; background: #17181b; box-shadow: 0 8px 30px rgb(0 0 0 / .5), 0 0 0 1px #3a3c42; }
button { height: 32px; padding: 0 14px; border: 0; border-radius: 999px; background: #2b2d32; color: #eee; font-size: 13px; font-weight: 500; cursor: pointer; }
button:hover { background: #3b3e46; }
button:focus-visible, textarea:focus-visible { outline: 2px solid #fff; outline-offset: 1px; }
button.on, button.save { background: #f5b23d; color: #1a1206; }
.pop, .list { width: 320px; padding: 14px; border-radius: 18px; background: #17181b; color: #eee; box-shadow: 0 14px 44px rgb(0 0 0 / .6), 0 0 0 1px #f5b23d; font-size: 13px; }
.pop b { display: block; margin-bottom: 8px; color: #f5b23d; font-size: 12px; overflow-wrap: anywhere; }
textarea { width: 100%; min-height: 84px; padding: 8px 10px; border: 1px solid #3a3c42; border-radius: 10px; background: #24262a; color: #eee; font-size: 14px; resize: vertical; }
.row { display: flex; gap: 6px; margin-top: 10px; }
.list { left: 50%; bottom: 66px; transform: translateX(-50%); width: 420px; max-height: 60vh; overflow: auto; }
.list .row { margin: 0 0 12px; }
.list .row + p { margin: 0; }
.danger { background: #ff8a8a; color: #1a1206; }
.danger:hover { background: #ffa3a3; }
.list ol { margin: 0; padding: 0 0 0 20px; }
.list li { margin: 0 0 10px; cursor: pointer; overflow-wrap: anywhere; }
.list small { display: block; color: #9a9ca2; }
.err { color: #ff8a8a; margin: 8px 0 0; }
[hidden] { display: none !important; }
</style>
<div class="box"><span></span></div>
<div class="pins"></div>
<div class="list" hidden></div>
<div class="pop" hidden><b></b><textarea placeholder="Что поправить" aria-label="Комментарий"></textarea><p class="err" hidden></p>
  <div class="row"><button class="save">Сохранить</button><button class="del">Удалить</button><button class="cancel">Отмена</button></div></div>
<div class="bar"><button class="mode" aria-pressed="false">Комментировать · C</button><button class="count" aria-expanded="false">0</button></div>`;
const $ = <T extends HTMLElement = HTMLElement>(s: string) => root.querySelector<T>(s)!;
const box = $(".box"), pins = $(".pins"), pop = $(".pop"), list = $(".list"), area = $<HTMLTextAreaElement>("textarea"), err = $(".err");

let notes: Note[] = [];
let on = false;
let back: HTMLElement | null = null; // what had the focus before the comment was opened
let editing: { target: Element | null; note: Note; fresh: boolean } | null = null;

const clean = (s: string | null | undefined) => (s ?? "").trim().replace(/\s+/g, " ");
const screen = () => {
  const page = clean(document.querySelector("main h1, main h2, .view-title")?.textContent);
  const tab = clean(document.querySelector(".main > .tabs [aria-selected=true], .main > .tabs .tab-on")?.textContent);
  const dialog = clean(document.querySelector("[role=dialog] h1, [role=dialog] h2, [role=alertdialog] h2")?.textContent);
  return [page, tab !== page && tab, dialog && `окно «${dialog}»`].filter(Boolean).join(" / ");
};
const describe = (e: Element) => {
  const name = clean(e.getAttribute("aria-label") || (e as HTMLElement).innerText || e.getAttribute("alt")).slice(0, 60);
  const cls = [...e.classList].slice(0, 3).map((c) => `.${c}`).join("");
  return `${e.tagName.toLowerCase()}${cls}${name ? ` «${name}»` : ""}`;
};
const selector = (e: Element) => {
  const path: string[] = [];
  for (let n: Element | null = e; n && n !== document.body; n = n.parentElement) path.unshift(`${n.tagName.toLowerCase()}:nth-child(${[...n.parentElement!.children].indexOf(n) + 1})`);
  return ["body", ...path].join(" > ");
};
/** Names of the React components around the element, nearest first: they say which file to open. */
const components = (e: Element) => {
  type Fiber = { type: unknown; return: Fiber | null };
  const key = Object.keys(e).find((k) => k.startsWith("__reactFiber$"));
  const names: string[] = [];
  for (let f = key ? (e as unknown as Record<string, Fiber | null>)[key] : null; f && names.length < 4; f = f.return) {
    const n = typeof f.type === "function" ? f.type.name : "";
    if (n && names[names.length - 1] !== n) names.push(n);
  }
  return names.join(" < ");
};
const find = (n: Note) => {
  if (n.screen !== screen()) return null;
  const e = document.querySelector(n.selector);
  return e && describe(e).split(" «")[0].split(".")[0] === n.element.split(" «")[0].split(".")[0] ? e : null;
};

const frame = (e: Element | null, label = "") => {
  box.style.display = e ? "block" : "none";
  if (!e) return;
  const r = e.getBoundingClientRect();
  Object.assign(box.style, { left: `${r.left - 2}px`, top: `${r.top - 2}px`, width: `${r.width + 4}px`, height: `${r.height + 4}px` });
  box.classList.toggle("low", r.bottom > innerHeight - 30);
  box.firstElementChild!.textContent = label;
};
let drawn = "";
const draw = () => {
  const places = notes.flatMap((n, i) => {
    const r = find(n)?.getBoundingClientRect();
    return r && r.width > 0 && r.bottom > 0 && r.top < innerHeight ? [{ n, i, x: Math.min(r.right, innerWidth - 14), y: Math.max(r.top, 12) }] : [];
  });
  const now = JSON.stringify(places.map((p) => [p.n.id, p.i, p.x, p.y]));
  if (now === drawn) return;
  drawn = now;
  pins.replaceChildren(
    ...places.map(({ n, i, x, y }) => {
      const b = document.createElement("button");
      b.className = "pin";
      b.textContent = String(i + 1);
      b.title = n.text;
      Object.assign(b.style, { left: `${x}px`, top: `${y}px` });
      b.onclick = () => edit(find(n), n, false);
      return b;
    }),
  );
};
const drawList = () => {
  $(".count").textContent = String(notes.length);
  $(".count").setAttribute("aria-label", `Комментарии: ${notes.length}`);
  const ol = document.createElement("ol");
  for (const n of notes) {
    const li = document.createElement("li"), s = document.createElement("small");
    s.textContent = `${n.screen}: ${n.element}`;
    li.append(n.text, s);
    li.onclick = () => edit(find(n), n, false);
    ol.append(li);
  }
  const empty = document.createElement("p");
  empty.textContent = "Комментариев пока нет.";
  list.replaceChildren(tools(), notes.length ? ol : empty);
};
const asText = () => notes.map((n, i) => `${i + 1}. ${n.text}\n${n.screen}: ${n.element}${n.component ? `\n${n.component}` : ""}\nокно ${n.window}`).join("\n\n");
const copy = async (text: string) => {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // the clipboard API may be refused in the app window: copy through a selection
    const a = document.createElement("textarea");
    a.value = text;
    root.append(a);
    a.select();
    const ok = document.execCommand("copy");
    a.remove();
    if (!ok) throw new Error("буфер обмена недоступен");
  }
};
let cleared: Note[] = []; // the last cleared list, until the page is reloaded
/** Buttons above the list. Clearing asks once more on the same button and can be taken back. */
function tools() {
  const row = document.createElement("div");
  row.className = "row";
  const add = (label: string, run: (b: HTMLButtonElement) => unknown) => {
    const b = document.createElement("button");
    b.textContent = label;
    b.onclick = async () => {
      try {
        await run(b);
      } catch (e) {
        b.textContent = `Не вышло: ${e instanceof Error ? e.message : String(e)}`;
      }
    };
    row.append(b);
  };
  if (notes.length) {
    add("Скопировать все", async (b) => {
      await copy(asText());
      b.textContent = "Скопировано";
      setTimeout(() => (b.textContent = "Скопировать все"), 1500);
    });
    add("Очистить список", async (b) => {
      if (!b.classList.contains("danger")) {
        b.classList.add("danger");
        b.textContent = `Точно удалить ${notes.length}?`;
        setTimeout(() => {
          b.classList.remove("danger");
          b.textContent = "Очистить список";
        }, 4000);
        return;
      }
      await save((all) => ((cleared = all), []));
    });
  } else if (cleared.length) {
    add(`Вернуть ${cleared.length}`, async () => {
      const back = cleared;
      await save((all) => [...back.filter((n) => !all.some((x) => x.id === n.id)), ...all]);
      cleared = [];
    });
  }
  return row;
}
const load = async () => {
  notes = await (await fetch("/__comments", { cache: "no-store" })).json();
  drawList();
};
/** Reads the file first, so that a second window or resolved comments are not overwritten. */
const save = async (change: (all: Note[]) => Note[]) => {
  const all: Note[] = await (await fetch("/__comments", { cache: "no-store" })).json();
  const res = await fetch("/__comments", { method: "PUT", headers: { "content-type": "application/json" }, body: JSON.stringify(change(all)) });
  if (!res.ok) throw new Error(await res.text());
  notes = await res.json();
  drawList();
};

const close = () => {
  editing = null;
  pop.hidden = true;
  frame(null);
  if (back?.isConnected) back.focus({ preventScroll: true });
  back = null;
};
function edit(target: Element | null, note: Note, fresh: boolean) {
  if (!editing && document.activeElement instanceof HTMLElement) back = document.activeElement;
  editing = { target, note, fresh };
  list.hidden = true;
  pop.querySelector("b")!.textContent = `${note.screen}: ${note.element}`;
  area.value = note.text;
  err.hidden = true;
  $(".del").hidden = fresh;
  pop.hidden = false;
  frame(target, note.element);
  const r = target?.getBoundingClientRect() ?? new DOMRect(innerWidth / 2 - 160, innerHeight / 3, 0, 0);
  const h = pop.offsetHeight;
  pop.style.left = `${Math.max(12, Math.min(r.left, innerWidth - 332))}px`;
  pop.style.top = `${Math.max(12, r.bottom + 30 + h < innerHeight ? r.bottom + 30 : Math.min(r.top - h - 12, innerHeight - h - 70))}px`;
  area.focus();
}
const mode = (v: boolean) => {
  on = v;
  $(".mode").classList.toggle("on", v);
  $(".mode").setAttribute("aria-pressed", String(v));
  document.documentElement.style.cursor = v ? "crosshair" : "";
  if (!v && !editing) frame(null);
};
const commit = async (change: (all: Note[]) => Note[]) => {
  try {
    await save(change);
    close();
  } catch (e) {
    err.textContent = `Не сохранилось: ${String(e)}`;
    err.hidden = false;
  }
};
const submit = () => {
  const text = area.value.trim();
  if (!editing || !text) return area.focus();
  const n = { ...editing.note, text };
  void commit((all) => (all.some((x) => x.id === n.id) ? all.map((x) => (x.id === n.id ? n : x)) : [...all, n]));
};

$(".mode").onclick = () => mode(!on);
$(".count").onclick = () => {
  list.hidden = !list.hidden;
  $(".count").setAttribute("aria-expanded", String(!list.hidden));
};
$(".save").onclick = submit;
$(".cancel").onclick = close;
$(".del").onclick = () => {
  const id = editing?.note.id;
  void commit((all) => all.filter((x) => x.id !== id));
};
const own = (ev: Event) => ev.composedPath().includes(host);
// Listens on window in the capture phase, before the app: a commented button must not be pressed,
// and typing a comment must not trigger the app's own shortcuts.
for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup", "click", "dblclick", "contextmenu"]) {
  addEventListener(
    type,
    (ev) => {
      if (!on || own(ev)) return;
      ev.preventDefault();
      ev.stopImmediatePropagation();
      if (type !== "click") return;
      const e = document.elementFromPoint((ev as MouseEvent).clientX, (ev as MouseEvent).clientY);
      if (!e || e === host) return;
      const target = e.closest("svg") ?? e;
      const old = notes.find((n) => find(n) === target);
      edit(target, old ?? { id: crypto.randomUUID(), text: "", screen: screen(), element: describe(target), component: components(target), selector: selector(target), window: `${innerWidth}x${innerHeight}`, at: new Date().toISOString() }, !old);
    },
    true,
  );
}
addEventListener(
  "pointermove",
  (ev) => {
    if (!on || editing) return;
    const e = own(ev) ? null : document.elementFromPoint(ev.clientX, ev.clientY);
    const t = e?.closest("svg") ?? e;
    frame(t ?? null, t ? describe(t) : "");
  },
  true,
);
addEventListener(
  "keydown",
  (ev) => {
    if (own(ev)) {
      ev.stopImmediatePropagation();
      if (ev.key === "Escape") close();
      if (ev.key === "Enter" && (ev.ctrlKey || ev.metaKey)) submit();
      return;
    }
    if (ev.key === "Escape" && (editing || on)) {
      ev.preventDefault();
      ev.stopImmediatePropagation();
      return editing ? close() : mode(false);
    }
    const typing = (ev.target as Element | null)?.closest?.("input, textarea, select, [contenteditable=true]");
    if (ev.code === "KeyC" && !ev.ctrlKey && !ev.metaKey && !ev.altKey && !typing) {
      ev.preventDefault();
      ev.stopImmediatePropagation();
      mode(!on);
    }
  },
  true,
);
// the overlay's own clicks stay inside it, so open dialogs of the app do not close
for (const type of ["pointerdown", "mousedown", "pointerup", "mouseup", "click"]) host.addEventListener(type, (ev) => ev.stopPropagation());

document.documentElement.append(host);
const tick = () => {
  draw();
  requestAnimationFrame(() => setTimeout(tick, 120));
};
void load().catch(() => {});
addEventListener("focus", () => void load().catch(() => {}));
tick();

export {};
