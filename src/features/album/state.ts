// What the album keeps between visits, and the data file it reads.
import { useEffect, useState } from "react";
import shippedFile from "../../../content/worlds.json";
import { call } from "../../lib/api";
import { stored } from "../../lib/stored";
import { newest, parseAlbums, type Albums, type Picks } from "./model";

const shipped = parseAlbums(shippedFile) as Albums; // covered by model.test.mjs

/** The built-in copy at once, the downloaded one when it is newer. */
export function useAlbums(): Albums {
  const [albums, setAlbums] = useState(shipped);
  useEffect(() => {
    let stale = false;
    call<string>("fetch_content", { kind: "worlds" }).then(
      (raw) => !stale && setAlbums(newest(shipped, raw)),
      () => {},
    );
    return () => {
      stale = true;
    };
  }, []);
  return albums;
}

const isObject = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);

/** The open world, so the player comes back to it from the catalog. */
export const openWorld = stored<string>("kae.album.world", "", (v): v is string => typeof v === "string");

export const picks = stored<Record<string, Picks>>("kae.album.picks", {}, (v): v is Record<string, Picks> => isObject(v) && Object.values(v).every(isObject));

/** How to get back to the set the player had before the last lineup. */
export type ReturnPoint = {
  /** The build that holds the old set. */
  build: number;
  /** The build that was in use then. */
  active: number | null;
  world: string;
  /** Switched off by the lineup and not covered by a build: mods from files, and other managers' mods. */
  local: number[];
  foreign: string[];
  /** Catalog numbers the lineup sent to the download queue. */
  queued: string[];
};

export const returnPoint = stored<ReturnPoint | null>("kae.album.return", null, (v): v is ReturnPoint | null =>
  v === null || (isObject(v) && typeof v.build === "number" && Array.isArray(v.local) && Array.isArray(v.foreign) && Array.isArray(v.queued)),
);
