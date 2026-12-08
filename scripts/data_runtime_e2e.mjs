#!/usr/bin/env node

import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..");
const webDir = join(repoRoot, "crates/kogwistar-wasm-workbench/browser");
const pgliteDist = join(repoRoot, "node_modules/@electric-sql/pglite/dist");
const mime = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};

function resolveAsset(pathname) {
  if (pathname === "/" || pathname === "/data_runtime_test.html") return join(webDir, "data_runtime_test.html");
  if (pathname === "/worker.js") return join(webDir, "worker.js");
  if (pathname.startsWith("/pkg/")) return join(webDir, "pkg", pathname.slice(5));
  if (pathname.startsWith("/vendor/pglite/")) return join(pgliteDist, pathname.slice(15));
  return null;
}

async function serve(request, response) {
  const asset = resolveAsset(new URL(request.url, "http://localhost").pathname);
  if (!asset) return response.writeHead(404).end("not found");
  try {
    await stat(asset);
    response.writeHead(200, { "Content-Type": mime[extname(asset)] ?? "application/octet-stream", "Cache-Control": "no-store" });
    response.end(await readFile(asset));
  } catch {
    response.writeHead(404).end("not found");
  }
}

async function loadPlaywright() {
  const candidates = process.env.PLAYWRIGHT_MODULE ? [process.env.PLAYWRIGHT_MODULE] : [
    pathToFileURL(resolve(repoRoot, "../kogwistar-llm-wiki/frontend/node_modules/playwright/index.mjs")).href,
    "playwright",
  ];
  for (const candidate of candidates) {
    try { return await import(candidate); } catch {}
  }
  throw new Error("playwright module not found; set PLAYWRIGHT_MODULE");
}

const failures = [];
function check(name, condition, detail) {
  const ok = Boolean(condition);
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? ` -> ${detail}` : ""}`);
  if (!ok) failures.push(name);
}

async function main() {
  const requested = process.argv.includes("--browser") ? process.argv[process.argv.indexOf("--browser") + 1] : "chromium";
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address();
  const browser = await playwright[requested].launch();
  try {
    const page = await (await browser.newContext()).newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
    await page.goto(`http://127.0.0.1:${port}/data_runtime_test.html`, { waitUntil: "load" });
    await page.waitForFunction(() => window.__SLOW_LOAD_PENDING__ === true, null, { timeout: 20000 })
      .catch(async (error) => {
        const pageState = await page.evaluate(() => document.body.innerText);
        throw new Error(`${error.message}; page state: ${pageState}; errors: ${errors.join(" | ")}`);
      });
    await page.locator("#pan").click();
    await page.waitForFunction(() => window.__DATA_RUNTIME_RESULTS__?.pass === true, null, { timeout: 20000 })
      .catch(async (error) => {
        const pageState = await page.evaluate(() => document.body.innerText);
        throw new Error(`${error.message}; page state: ${pageState}`);
      });
    const results = await page.evaluate(() => window.__DATA_RUNTIME_RESULTS__);
    const evicted = JSON.stringify(results.metrics?.cache?.evictions ?? []);
    check(
      "WC-1.7: Worker deduplicates, hits and bounds the LRU cache",
      results.duplicate?.deduplicated === true
        && results.hit?.status === "hit"
        && results.hit?.payload?.marker === "opaque"
        && results.metrics?.cache?.entries === 2
        && results.metrics?.cache?.deduplicated === 1
        && evicted.includes("Budget"),
      JSON.stringify({ duplicate: results.duplicate, hit: results.hit, metrics: results.metrics }),
    );
    check(
      "WC-1.8: Worker rejects a cancelled late completion",
      results.cancelled?.cancelled === true && results.staleCompletion?.accepted === false,
      JSON.stringify({ cancelled: results.cancelled, stale: results.staleCompletion }),
    );
    check(
      "WC-1.9: Worker recovers an event gap",
      JSON.stringify(results.gapEvent?.recovery?.gap) === JSON.stringify([2, 2])
        && results.gapEvent?.recovery?.regions?.length === 2
        && results.afterGap?.cache?.entries === 0
        && results.afterGap?.queued === 2
        && results.recoveryRequest?.deduplicated === true,
      JSON.stringify({ gap: results.gapEvent, after: results.afterGap }),
    );
    check(
      "WC-1.10: delayed Worker load does not block pan",
      results.slowCompletion?.accepted === true && results.panDuringSlowLoad >= 1,
      JSON.stringify({ slow: results.slowCompletion, pan: results.panDuringSlowLoad }),
    );
    check("WC-1.11: Worker runtime page has no errors", errors.length === 0, errors.join(" | "));
  } finally {
    await browser.close();
    server.close();
  }
  if (failures.length) process.exit(1);
  console.log("Worker data runtime passed");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
