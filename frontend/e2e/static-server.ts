/**
 * A plain static file server for the built app (AC-B2, AC-B5). It serves `dist/client` and falls
 * back to the SPA shell (`index.html`) for every path that is not a file, as a CDN would.
 *
 * Usage: node e2e/static-server.ts [--port <port>] [--host <host>]
 */
import { createReadStream, existsSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { parseArgs } from "node:util";

const { values } = parseArgs({
  options: {
    port: { type: "string", default: "4173" },
    host: { type: "string", default: "127.0.0.1" },
  },
});

const root = join(import.meta.dirname, "..", "dist", "client");
const shell = join(root, "index.html");

if (!existsSync(shell)) {
  console.error(`Missing ${shell}. Run \`pnpm --dir frontend build\` first.`);
  process.exit(1);
}

const CONTENT_TYPES: Record<string, string> = {
  ".css": "text/css; charset=utf-8",
  ".html": "text/html; charset=utf-8",
  ".ico": "image/x-icon",
  ".js": "text/javascript; charset=utf-8",
  ".json": "application/json; charset=utf-8",
  ".png": "image/png",
  ".svg": "image/svg+xml",
  ".txt": "text/plain; charset=utf-8",
  ".woff": "font/woff",
  ".woff2": "font/woff2",
};

function resolveFile(urlPath: string): string {
  const candidate = normalize(join(root, decodeURIComponent(urlPath)));
  if (!candidate.startsWith(root + sep)) {
    return shell;
  }
  return existsSync(candidate) && statSync(candidate).isFile() ? candidate : shell;
}

const server = createServer((request, response) => {
  const { pathname } = new URL(request.url ?? "/", "http://localhost");
  const file = resolveFile(pathname);
  response.writeHead(200, {
    "Content-Type": CONTENT_TYPES[extname(file)] ?? "application/octet-stream",
    "Cache-Control": file === shell ? "no-cache" : "public, max-age=31536000, immutable",
  });
  createReadStream(file).pipe(response);
});

server.listen(Number(values.port), values.host, () => {
  console.log(`Serving ${root} at http://${values.host}:${values.port}`);
});
