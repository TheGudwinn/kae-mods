import { useEffect, useRef } from "react";
import { isTauri } from "./api";

/** `x`, `y`: where the pointer is, in page pixels. */
export type FileDrop = { type: "enter" | "drop"; paths: string[]; x: number; y: number } | { type: "over"; x: number; y: number } | { type: "leave" };

/** Files dragged over the window from the desktop. The system gives their paths, so nothing is copied through the page. */
export function useFileDrop(onEvent: (e: FileDrop) => void) {
  const latest = useRef(onEvent);
  latest.current = onEvent;
  useEffect(() => {
    if (!isTauri) return;
    let off: (() => void) | undefined;
    let gone = false;
    void import("@tauri-apps/api/webview")
      .then(({ getCurrentWebview }) =>
        getCurrentWebview().onDragDropEvent(({ payload: p }) => {
          if (p.type === "leave") return latest.current({ type: "leave" });
          const at = { x: p.position.x / window.devicePixelRatio, y: p.position.y / window.devicePixelRatio };
          latest.current(p.type === "over" ? { type: "over", ...at } : { type: p.type, paths: p.paths, ...at });
        }),
      )
      .then((u) => (gone ? u() : (off = u)));
    return () => {
      gone = true;
      off?.();
    };
  }, []);
}

const PICTURE = /\.(png|jpe?g|webp|bmp|gif|avif)$/i;
export const isPicture = (path: string) => PICTURE.test(path);
export const isModFile = (path: string) => /\.(vpk|zip|7z|rar)$/i.test(path);
export const baseName = (path: string) => path.split(/[\\/]/).pop() ?? path;
