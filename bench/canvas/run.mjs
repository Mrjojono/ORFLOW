// Usage: npm run bench:canvas            (sizes 50 100 250 500)
//        npm run bench:canvas -- 500     (chosen sizes)
// Needs Chromium; set CHROMIUM to use another binary. The app itself runs on WebKitGTK
// under Linux, so compare runs with each other rather than reading absolute values.
import { spawn } from "node:child_process";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { build } from "vite";

const root = path.dirname(fileURLToPath(import.meta.url));
const sizes = process.argv.slice(2).map(Number);
if (sizes.length === 0) sizes.push(50, 100, 250, 500);
const MIME = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css" };

const work = await mkdtemp(path.join(os.tmpdir(), "agentflow-bench-"));
const dist = path.join(work, "dist");
await build({
  root, configFile: false, logLevel: "error", plugins: [react(), tailwindcss()],
  build: { outDir: dist, chunkSizeWarningLimit: 2000 }, worker: { format: "es" },
});

let onResult = () => {};
const server = http.createServer(async (req, res) => {
  if (req.method === "POST") {
    let body = "";
    for await (const chunk of req) body += chunk;
    res.end();
    return onResult(JSON.parse(body));
  }
  const file = path.join(dist, path.normalize(new URL(req.url, "http://x").pathname));
  try {
    const data = await readFile(file.endsWith(path.sep) ? `${file}index.html` : file);
    res.setHeader("content-type", MIME[path.extname(file)] ?? "text/html");
    res.end(data);
  } catch {
    res.statusCode = 404;
    res.end();
  }
});
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));

const rows = [];
let failed = false;
for (const n of sizes) {
  const browser = spawn(process.env.CHROMIUM ?? "chromium", [
    "--headless=new", "--no-first-run", "--window-size=1440,900",
    `--user-data-dir=${path.join(work, `profile-${n}`)}`,
    `http://127.0.0.1:${server.address().port}/?n=${n}`,
  ], { stdio: "ignore" });
  const exited = new Promise((resolve) => browser.on("exit", resolve).on("error", resolve));
  const result = await new Promise((resolve) => {
    onResult = resolve;
    exited.then(() => resolve({ error: "the browser stopped or could not start" }));
    setTimeout(() => resolve({ error: "timed out" }), 40_000).unref();
  });
  browser.kill();
  await exited;
  if (result.error) {
    failed = true;
    console.error(`${n} nodes: ${result.error}`);
    continue;
  }
  const show = ({ median, p95 }) => `${median} / ${p95}`;
  rows.push({ nodes: n, "open ms": result.open, "status ms (median/p95)": show(result.status),
    "drag ms": show(result.drag), "pan ms": show(result.pan), "DOM elements": result.dom });
}
server.close();
await rm(work, { recursive: true, force: true, maxRetries: 5 });
console.table(rows);
process.exitCode = failed ? 1 : 0;
