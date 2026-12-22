import { readFile, rename, writeFile, mkdir } from "node:fs/promises";
import { resolve } from "node:path";
import type { IncomingMessage } from "node:http";
import type { Plugin } from "vite";

/** Comments on interface elements while developing. Works only in the dev server, never in a build. */
export default function comments(): Plugin {
  const dir = resolve(import.meta.dirname, "../design");
  const file = resolve(dir, "comments.json");
  const read = async () => {
    try {
      return await readFile(file, "utf8");
    } catch {
      return "[]";
    }
  };
  const body = async (req: IncomingMessage) => {
    const parts: Buffer[] = [];
    for await (const p of req) parts.push(p as Buffer);
    return Buffer.concat(parts).toString("utf8");
  };
  return {
    name: "kae-dev-comments",
    apply: "serve",
    transformIndexHtml: () => [{ tag: "script", attrs: { type: "module", src: "/dev/comments.ts" }, injectTo: "head" }],
    configureServer(server) {
      server.middlewares.use("/__comments", async (req, res) => {
        try {
          // a page of another site must not be able to write here
          if (req.method === "PUT" && req.headers["content-type"] === "application/json") {
            const list: unknown = JSON.parse(await body(req));
            if (!Array.isArray(list)) throw new Error("not a list");
            await mkdir(dir, { recursive: true });
            await writeFile(`${file}.tmp`, `${JSON.stringify(list, null, 2)}\n`);
            await rename(`${file}.tmp`, file);
          } else if (req.method !== "GET") {
            res.statusCode = 405;
            return res.end();
          }
          res.setHeader("content-type", "application/json; charset=utf-8");
          res.setHeader("cache-control", "no-store");
          res.end(await read());
        } catch (e) {
          res.statusCode = 400;
          res.end(String(e));
        }
      });
    },
  };
}
