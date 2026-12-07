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
  if (pathname === "/" || pathname === "/durability_test.html") return join(webDir, "durability_test.html");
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

async function main() {
  const requested = process.argv.includes("--browser") ? process.argv[process.argv.indexOf("--browser") + 1] : "chromium";
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const browser = await playwright[requested].launch();
  try {
    const page = await (await browser.newContext()).newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
    await page.goto(`http://127.0.0.1:${server.address().port}/durability_test.html`, { waitUntil: "load" });
    await page.waitForFunction(() => window.__DURABILITY_RESULTS__?.pass === true, null, { timeout: 60000 })
      .catch(async (error) => {
        const pageState = await page.evaluate(() => document.body.innerText);
        throw new Error(`${error.message}; page state: ${pageState}; errors: ${errors.join(" | ")}`);
      });
    const results = await page.evaluate(() => window.__DURABILITY_RESULTS__);
    const rolledBack = record(results.rollbackReport, "durable-node");
    check(
      "DG-1.4: injected event failure rolls back the projection",
      rolledBack?.document?.label === "Original"
        && rolledBack?.metadata?.entity_revision === 1
        && JSON.stringify(rolledBack?.embedding) === JSON.stringify([1, 0, 0])
        && results.rollbackReport?.event_seq === 1
        && results.rollbackError?.includes("the mutation failed"),
      JSON.stringify({ error: results.rollbackError, report: results.rollbackReport }),
    );
    const reloaded = record(results.reloadReport, "durable-node");
    check(
      "DG-1.5: clean Worker reload preserves the committed group",
      results.cleanClosed === true && reloaded?.document?.label === "Original"
        && JSON.stringify(reloaded?.embedding) === JSON.stringify([1, 0, 0])
        && results.reloadReport?.event_seq === 3,
      JSON.stringify(results.reloadReport),
    );
    const candidate = record(results.reloadReport, "durable-candidate");
    check(
      "DG-1.6: active vector filter excludes the tombstone",
      candidate?.metadata?.lifecycle_status === "tombstoned"
        && !results.reloadReport?.vector?.ids?.includes("durable-candidate")
        && results.reloadReport?.vector?.ids?.includes("durable-node"),
      JSON.stringify(results.reloadReport),
    );
    const second = record(results.finalReport, "durable-second");
    check(
      "DG-1.7: abrupt Worker restart preserves the second commit",
      results.abruptTerminated === true && second?.document?.label === "Second"
        && JSON.stringify(second?.embedding) === JSON.stringify([0, 0, 1])
        && results.finalReport?.event_seq === 4,
      JSON.stringify(results.finalReport),
    );
    const sequences = [results.firstReceipt, results.candidateReceipt, results.tombstoneReceipt, results.secondReceipt].map((receipt) => receipt?.event_seq);
    check(
      "DG-1.8: event sequence advances only for successful commits",
      JSON.stringify(sequences) === JSON.stringify([1, 2, 3, 4]) && results.rollbackReport?.event_seq === 1,
      JSON.stringify(sequences),
    );
    check(
      "DG-1.9: vector fallback is explicit, not a ranking claim",
      results.finalReport?.vector?.mode === "pglite_id_order_fallback"
        && results.finalReport?.vector?.distances?.every((distance) => distance === 0),
      JSON.stringify(results.finalReport?.vector),
    );
    check("DG-1.10: durability page has no errors", errors.length === 0, errors.join(" | "));
  } finally {
    await browser.close();
    server.close();
  }
  if (failures.length) process.exit(1);
  console.log("Browser durability proof passed");
}
main().catch((error) => { console.error(error); process.exit(1); });
