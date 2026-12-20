#!/usr/bin/env node

import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..");
const webDir = join(repoRoot, "crates/kogwistar-wasm-workbench/browser");
const mime = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8", ".wasm": "application/wasm" };
const failures = [];
function resolveAsset(path) {
  if (path === "/" || path === "/scale_test.html") return join(webDir, "scale_test.html");
  if (path === "/navigation.mjs") return join(webDir, "navigation.mjs");
  if (path === "/projection.mjs") return join(webDir, "projection.mjs");
  if (path === "/projection_worker.mjs") return join(webDir, "projection_worker.mjs");
  if (path.startsWith("/pkg/")) return join(webDir, "pkg", path.slice(5));
  if (path === "/lod.mjs") return join(webDir, "lod.mjs");
  if (path === "/entity_list.mjs") return join(webDir, "entity_list.mjs");
  if (path === "/viewport_planner.mjs") return join(webDir, "viewport_planner.mjs");
  if (path === "/worker_cache.mjs") return join(webDir, "worker_cache.mjs");
  if (path === "/request_queue.mjs") return join(webDir, "request_queue.mjs");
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
  const candidates = process.env.PLAYWRIGHT_MODULE ? [process.env.PLAYWRIGHT_MODULE] : [pathToFileURL(resolve(repoRoot, "../kogwistar-llm-wiki/frontend/node_modules/playwright/index.mjs")).href, "playwright"];
  for (const candidate of candidates) { try { return await import(candidate); } catch {} }
  throw new Error("playwright module not found; set PLAYWRIGHT_MODULE");
}
function check(name, condition, detail) {
  const ok = Boolean(condition);
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? ` -> ${detail}` : ""}`);
  if (!ok) failures.push(name);
}
async function main() {
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const origin = `http://127.0.0.1:${server.address().port}`;
  const browser = await playwright.chromium.launch();
  const page = await (await browser.newContext()).newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
  try {
    await page.goto(`${origin}/scale_test.html?static=1`, { waitUntil: "load" });
    await page.waitForFunction(() => window.__SCALE_RESULTS__?.navigationReady === true, null, { timeout: 60000 });
    const stable = await page.evaluate(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"));
    await page.evaluate(() => { const el = document.getElementById('repulsion-toggle'); el.checked = true; el.dispatchEvent(new Event('change')); });
    await page.waitForFunction(() => window.__SCALE_LAYOUT__?.getState().mode === "repulsion" && window.__SCALE_LAYOUT__.getState().status === "ready", null, { timeout: 60000 });
    const repulsion = await page.evaluate(() => window.__SCALE_LAYOUT__.getState());
    const repulsionPosition = await page.evaluate(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"));
    check("PR-1: bounded repulsion is optional and bounded",
      repulsion.stats.iterations <= 64 && JSON.stringify(repulsionPosition) !== JSON.stringify(stable),
      JSON.stringify(repulsion));
    await page.evaluate(() => { const el = document.getElementById('repulsion-toggle'); el.checked = false; el.dispatchEvent(new Event('change')); });
    await page.waitForFunction(() => window.__SCALE_LAYOUT__?.getState().mode === "stable" && window.__SCALE_LAYOUT__.getState().status === "ready");
    check("PR-2: disabling repulsion restores stable positions",
      JSON.stringify(await page.evaluate(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"))) === JSON.stringify(stable));

    await page.evaluate(() => { const el = document.getElementById('embedding-mode'); el.value = 'pca'; el.dispatchEvent(new Event('change')); });
    await page.waitForFunction(() => window.__SCALE_LAYOUT__?.getState().mode === "pca" && window.__SCALE_LAYOUT__.getState().status === "ready", null, { timeout: 10000 })
      .catch(async (error) => {
        const state = await page.evaluate(() => window.__SCALE_LAYOUT__?.getState());
        const profile = await page.evaluate(() => ({
          profile: window.__SCALE_RESULTS__?.embeddingProfile,
          record: window.__SCALE_RESULTS__?.frames?.individual?.entities?.[0]?.record,
        }));
        throw new Error(`${error.message}; layout=${JSON.stringify(state)}; profile=${JSON.stringify(profile)}; errors=${errors.join(" | ")}`);
      });
    const pca = await page.evaluate(() => window.__SCALE_LAYOUT__.getState());
    check("PR-3: PCA projects mock embeddings with ordered variance",
      pca.stats.explainedVariance.length === 2
        && pca.stats.explainedVariance[0] >= pca.stats.explainedVariance[1]
        && JSON.stringify(await page.evaluate(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"))) !== JSON.stringify(stable),
      JSON.stringify(pca));

    await page.evaluate(() => { const el = document.getElementById('embedding-mode'); el.value = 'umap'; el.dispatchEvent(new Event('change')); });
    await page.waitForFunction(() => window.__SCALE_LAYOUT__?.getState().mode === "umap" && window.__SCALE_LAYOUT__.getState().status === "ready", null, { timeout: 120000 });
    const umap = await page.evaluate(() => window.__SCALE_LAYOUT__.getState());
    check("PR-4: UMAP projection completes with fuzzy graph evidence",
      umap.stats.epochs > 0 && umap.stats.edges > 0
        && JSON.stringify(await page.evaluate(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"))) !== JSON.stringify(stable),
      JSON.stringify(umap));

    await page.evaluate(() => { const el = document.getElementById('embedding-mode'); el.value = 'tsne'; el.dispatchEvent(new Event('change')); });
    await page.waitForFunction(() => window.__SCALE_LAYOUT__?.getState().mode === "tsne" && window.__SCALE_LAYOUT__.getState().status === "ready", null, { timeout: 120000 });
    const tsne = await page.evaluate(() => window.__SCALE_LAYOUT__.getState());
    check("PR-5: t-SNE projection completes with perplexity evidence",
      tsne.stats.iterations > 0 && tsne.stats.perplexity === 30
        && JSON.stringify(await page.evaluate(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"))) !== JSON.stringify(stable),
      JSON.stringify(tsne));
    check("PR-6: projection metadata is explicitly marked as mock data",
      (await page.evaluate(() => window.__SCALE_RESULTS__.embeddingProfile)) === "mock-embedding-v1");
    check("PR-7: projection modes have no page errors", errors.length === 0, errors.join(" | "));
  } finally {
    await browser.close();
    server.close();
  }
  if (failures.length) process.exit(1);
  console.log("Layout projection checks passed");
}

main().catch((error) => { console.error(error); process.exit(1); });
