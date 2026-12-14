// Serves src/ for visual inspection with IPC answered from a visual_snapshot export
// (never from a user's library). Usage: node scripts/visual-server.mjs <snapshot.json> [port]
import { createServer } from "node:http";
import { readFileSync, existsSync } from "node:fs";
import { extname, join, normalize, resolve } from "node:path";

const snapshot = readFileSync(process.argv[2], "utf8");
const port = Number(process.argv[3] ?? 5179);
const root = resolve("src");
const types = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".png": "image/png", ".webp": "image/webp", ".svg": "image/svg+xml" };
const mock = `<script>
const payload = ${snapshot};
payload.overview.games = [payload.game];
window.__TAURI__ = {
  core: { invoke: async (key) => { if (!(key in payload)) throw "IPC sem resposta no snapshot: " + key; return structuredClone(payload[key]); } },
  event: { listen: async (name, cb) => { if (name === "performance_sample") for (const sample of payload.samples) cb({ payload: sample }); } },
  window: { getCurrentWindow: () => ({ minimize() {}, toggleMaximize() {}, close() {} }) },
  dialog: { ask: async () => false, open: async () => null, save: async () => null },
};
</script>`;

createServer((req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^[\\/]+/, "") || "index.html";
  const file = join(root, path);
  if (!file.startsWith(root) || !existsSync(file)) {
    res.writeHead(404);
    return res.end();
  }
  let body = readFileSync(file);
  if (path === "index.html") body = Buffer.from(body.toString("utf8").replace("<head>", "<head>" + mock));
  res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream", "cache-control": "no-store" });
  res.end(body);
}).listen(port, "127.0.0.1", () => console.log(`visual server on http://127.0.0.1:${port}`));
