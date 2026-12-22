import { useLayoutEffect, useState, type RefObject } from "react";
import { still } from "./motion";

/** Pictures that may fly into the window they open. */
const FROM = ".tile-cover, .tcard, .rack-open, .rack-name";

/** The picture of the pressed card grows into the picture of the window it opened.
 *  Returns true while the window should come without a movement of its own: the picture lands in a place that does not move. */
export function useFlight(box: RefObject<HTMLElement | null>, target: string) {
  const [from] = useState(() => {
    if (still()) return null;
    const pressed = document.activeElement?.closest<HTMLElement>(FROM);
    const img = (pressed?.querySelector("img") ?? pressed?.closest("li")?.querySelector("img")) as HTMLImageElement | null;
    const at = img?.getBoundingClientRect();
    return img?.complete && img.naturalWidth && at && at.width > 0 && at.bottom > 0 && at.top < window.innerHeight ? { src: img.currentSrc || img.src, at } : null;
  });
  useLayoutEffect(() => {
    const goal = box.current?.querySelector<HTMLElement>(target);
    if (!from || !goal) return;
    const to = goal.getBoundingClientRect();
    const fly = document.createElement("img");
    fly.src = from.src;
    fly.alt = "";
    fly.className = "flight";
    document.body.append(fly);
    const place = (r: DOMRect, radius: string) => ({ transform: `translate(${r.left}px, ${r.top}px)`, width: `${r.width}px`, height: `${r.height}px`, borderRadius: radius });
    const run = fly.animate([place(from.at, "16px"), place(to, getComputedStyle(goal).borderRadius)], { duration: document.documentElement.dataset.motion === "calm" ? 760 : 380, easing: "cubic-bezier(0.22, 1, 0.36, 1)", fill: "both" });
    goal.style.opacity = "0";
    const land = () => {
      goal.style.opacity = "";
      fly.remove();
    };
    run.finished.then(land, () => {});
    return () => {
      run.cancel();
      land();
    };
  }, [from, box, target]);
  return from !== null;
}
