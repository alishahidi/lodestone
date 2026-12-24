import { readFile, stat } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize } from "node:path";
import { gzipSync } from "node:zlib";
import { folderOf, states } from "./states.ts";

const types: Record<string, string> = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".woff2": "font/woff2",
  ".xml": "application/xml",
  ".txt": "text/plain; charset=utf-8",
  ".sh": "application/x-sh",
};

/** Serves each state as GitHub Pages does: in its folder, compressed, and with 404.html for what is not there. */
for (const [name, { address }] of Object.entries(states)) {
  const { port, pathname: base } = new URL(address);
  const folder = folderOf(name);
  const fileFor = async (path: string) => {
    if (!path.startsWith(base)) return null;
    const file = join(folder, normalize(`/${path.slice(base.length)}`));
    try {
      return (await stat(file)).isDirectory() ? join(file, "index.html") : file;
    } catch {
      return null;
    }
  };
  createServer((request, response) => {
    void (async () => {
      const found = await fileFor(decodeURIComponent(new URL(request.url ?? "/", address).pathname));
      const file = found ?? join(folder, "404.html");
      const body = await readFile(file);
      const isText = !/\.(woff2|png)$/.test(file);
      response.writeHead(found ? 200 : 404, {
        "content-type": types[extname(file)] ?? "application/octet-stream",
        "cache-control": "max-age=600",
        ...(isText && { "content-encoding": "gzip" }),
      });
      response.end(isText ? gzipSync(body) : body);
    })().catch(() => response.writeHead(500).end());
  }).listen(Number(port), "localhost");
}
