#!/usr/bin/env node

import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..");
const webDir = join(repoRoot, "crates/kogwistar-wasm-workbench/browser");
const pgliteDist = join(repoRoot, "node_modules/@electric-sql/pglite/dist");
const mime = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".wasm": "application/wasm" };
function assetFor(pathname) {
  if (pathname === "/" || pathname === "/page_durability_test.html") return join(webDir, "page_durability_test.html");
  if (pathname === "/worker.js") return join(webDir, "worker.js");
  if (pathname.startsWith("/pkg/")) return join(webDir, "pkg", pathname.slice(5));
  if (pathname.startsWith("/vendor/pglite/")) return join(pgliteDist, pathname.slice(15));
  return null;
}
async function serve(request, response) {
  const asset = assetFor(new URL(request.url, "http://localhost").pathname);
  if (!asset) return response.writeHead(404).end("not found");
  try {
    await stat(asset);
    response.writeHead(200, { "Content-Type": mime[extname(asset)] ?? "application/octet-stream", "Cache-Control": "no-store" });
    response.end(await readFile(asset));
  } catch { response.writeHead(404).end("not found"); }
}
async function loadPlaywright() {
  const candidates = process.env.PLAYWRIGHT_MODULE ? [process.env.PLAYWRIGHT_MODULE] : [
    pathToFileURL(resolve(repoRoot, "../kogwistar-llm-wiki/frontend/node_modules/playwright/index.mjs")).href,
    "playwright",
  ];
  for (const candidate of candidates) { try { return await import(candidate); } catch {} }
  throw new Error("playwright module not found; set PLAYWRIGHT_MODULE");
}
const failures = [];
function check(name, condition, detail) {
  const ok = Boolean(condition);
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? ` -> ${detail}` : ""}`);
  if (!ok) failures.push(name);
}
function record(report, id) { return report?.records?.find((item) => item.id === id); }
async function waitForResults(page) {
  await page.waitForFunction(() => window.__PAGE_DURABILITY_RESULTS__?.pass === true, null, { timeout: 60000 })
    .catch(async (error) => {
      const pageState = await page.evaluate(() => document.body.innerText);
      throw new Error(`${error.message}; page state: ${pageState}`);
    });
  return page.evaluate(() => window.__PAGE_DURABILITY_RESULTS__);
}

async function main() {
  const requested = process.argv.includes("--browser") ? process.argv[process.argv.indexOf("--browser") + 1] : "chromium";
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const origin = `http://127.0.0.1:${server.address().port}`;
  const executablePath = process.env.PLAYWRIGHT_EXECUTABLE_PATH;
  const browser = await playwright[requested].launch(executablePath ? { executablePath } : {});
  const context = await browser.newContext();
  const errors = [];
  function watch(page) {
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
  }
  try {
    const databaseName = `page-durability-${Date.now()}-${Math.random().toString(16).slice(2)}`;
    let page = await context.newPage();
    watch(page);
    await page.goto(`${origin}/page_durability_test.html?db=${encodeURIComponent(databaseName)}&mode=commit`, { waitUntil: "load" });
    const committed = await waitForResults(page);
    await page.evaluate(() => {
      const url = new URL(location.href);
      url.searchParams.set("mode", "read");
      history.replaceState(null, "", url);
    });
    await page.reload({ waitUntil: "load" });
    const reloaded = await waitForResults(page);
    const first = record(reloaded.report, "page-node");
    check(
      "PG-1.1: clean page reload preserves committed state",
      committed.cleanClosed === true && committed.receipt?.event_seq === 1
        && first?.document?.label === "page-node"
        && JSON.stringify(first?.embedding) === JSON.stringify([1, 0, 0])
        && reloaded.report?.event_seq === 1,
      JSON.stringify(reloaded.report),
    );
    await page.goto(`${origin}/page_durability_test.html?db=${encodeURIComponent(databaseName)}&mode=commit-second`, { waitUntil: "load" });
    const secondCommitted = await waitForResults(page);
    await page.close();
    page = await context.newPage();
    watch(page);
    await page.goto(`${origin}/page_durability_test.html?db=${encodeURIComponent(databaseName)}&mode=read`, { waitUntil: "load" });
    const reopened = await waitForResults(page);
    const second = record(reopened.report, "page-second");
    check(
      "PG-1.2: abrupt page termination preserves the second commit",
      secondCommitted.receipt?.event_seq === 2 && second?.document?.label === "page-second"
        && JSON.stringify(second?.embedding) === JSON.stringify([0, 0, 1])
        && reopened.report?.event_seq === 2,
      JSON.stringify(reopened.report),
    );
    check(`PG-1.3: ${requested} executes the page durability path`, reopened.pass === true, requested);
    check("PG-1.4: page durability has no browser errors", errors.length === 0, errors.join(" | "));
    await context.close();
  } finally {
    await browser.close();
    server.close();
  }
  if (failures.length) process.exit(1);
  console.log(`Page durability passed: ${requested}`);
}
main().catch((error) => { console.error(error); process.exit(1); });
