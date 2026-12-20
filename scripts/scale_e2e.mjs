#!/usr/bin/env node

import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { mkdir, writeFile } from "node:fs/promises";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import os from "node:os";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..");
const webDir = join(repoRoot, "crates/kogwistar-wasm-workbench/browser");
const mime = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8", ".wasm": "application/wasm" };

function resolveAsset(path) {
  if (path === "/" || path === "/scale_test.html") return join(webDir, "scale_test.html");
  if (path === "/navigation.mjs") return join(webDir, "navigation.mjs");
  if (path === "/lod.mjs") return join(webDir, "lod.mjs");
  if (path === "/entity_list.mjs") return join(webDir, "entity_list.mjs");
  if (path === "/viewport_planner.mjs") return join(webDir, "viewport_planner.mjs");
  if (path === "/worker_cache.mjs") return join(webDir, "worker_cache.mjs");
  if (path === "/request_queue.mjs") return join(webDir, "request_queue.mjs");
  if (path === "/projection.mjs") return join(webDir, "projection.mjs");
  if (path === "/projection_worker.mjs") return join(webDir, "projection_worker.mjs");
  if (path.startsWith("/pkg/")) return join(webDir, "pkg", path.slice(5));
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

const failures = [];
function check(name, condition, detail) {
  const ok = Boolean(condition);
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}${detail ? ` -> ${detail}` : ""}`);
  if (!ok) failures.push(name);
}

async function main() {
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const browser = await playwright.chromium.launch({
    args: ["--disable-background-timer-throttling", "--disable-renderer-backgrounding", "--disable-backgrounding-occluded-windows"],
  });
  let results;
  const errors = [];
  try {
    const page = await (await browser.newContext()).newPage();
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
    const response = await page.goto(`http://127.0.0.1:${server.address().port}/scale_test.html`, { waitUntil: "load" });
    if (!response?.ok()) throw new Error(`scale page returned HTTP ${response?.status()}`);
    await page.bringToFront();
    await page.waitForFunction(() => window.__SCALE_RESULTS__?.liveFrame >= 55, null, { timeout: 20000 })
      .catch(async (error) => {
        const state = await page.evaluate(() => document.body.innerText);
        const runtime = await page.evaluate(() => ({
          stage: window.__SCALE_RESULTS__?.stage,
          liveFrame: window.__SCALE_RESULTS__?.liveFrame,
          visibility: document.visibilityState,
          focused: document.hasFocus(),
          rafType: typeof requestAnimationFrame,
        }));
        throw new Error(`${error.message}; runtime: ${JSON.stringify(runtime)}; page state: ${state}; errors: ${errors.join(" | ")}`);
      });
    await page.locator("button[data-inspect=node-0000]").click();
    await page.waitForFunction(() => window.__SCALE_RESULTS__?.inspections?.node?.record?.id === "node-0000");
    await page.waitForFunction(() => window.__SCALE_RESULTS__?.liveFrame >= 85);
    await page.locator("button[data-inspect=hyperedge-0000]").click();
    await page.waitForFunction(() => window.__SCALE_RESULTS__?.inspections?.hyperedge?.record?.id === "hyperedge-0000");
    await page.waitForFunction(() => window.__SCALE_RESULTS__?.pass === true, null, { timeout: 120000 })
      .catch(async (error) => {
        const state = await page.evaluate(() => document.body.innerText);
        throw new Error(`${error.message}; page state: ${state}; errors: ${errors.join(" | ")}`);
      });
    results = await page.evaluate(() => window.__SCALE_RESULTS__);
    check("SC-1: real 1K+ population and hyperedge geometry",
      results.counts?.nodes === 1024
        && results.counts.binaryEdges === 2048
        && results.counts.hyperedges === 64
        && results.counts.spokes === 257
        && results.counts.primitives === 3393,
      JSON.stringify(results.counts));
    check("SC-2: 120 live frames use four batched calls",
      results.performance?.frames === 120
        && results.performance.gpuDrawCallsPerFrame === 4
        && results.performance.drawTimes.length === 120
        && results.geometryMode === "expanded-static-buffers",
      JSON.stringify({ frames: results.performance?.frames, gpu: results.performance?.gpuDrawCallsPerFrame, geometry: results.geometryMode }));
    check("SC-3: live frame and draw budgets hold",
      results.performance.p95Ms <= 20
        && results.performance.p99Ms <= 34
        && results.performance.drawP95Ms <= 8,
      JSON.stringify({ p95Ms: results.performance.p95Ms, p99Ms: results.performance.p99Ms, drawP95Ms: results.performance.drawP95Ms, fps: results.performance.fps }));
    check("SC-4: inspector stays responsive and exact",
      results.inspectorMs <= 100
        && results.inspections?.node?.record?.id === "node-0000"
        && results.inspections?.hyperedge?.record?.source_ids?.includes("edge-0000-01"),
      JSON.stringify({ inspectorMs: results.inspectorMs, inspections: results.inspections }));
    check("SC-5: pixels, long tasks and page lifecycle are clean",
      ["binary", "hyperedgeCenter", "spoke"].every((key) => results.edgePixels?.[key]?.[3] > 0)
        && results.performance.longTasks.length === 0
        && results.glError === 0
        && errors.length === 0,
      JSON.stringify({ edgePixels: results.edgePixels, longTasks: results.performance.longTasks, errors }));
  } finally {
    await browser.close();
    server.close();
  }
  const artifactDirectory = join(repoRoot, "artifacts");
  await mkdir(artifactDirectory, { recursive: true });
  const artifact = join(artifactDirectory, "wasm-workbench-scale.json");
  const report = {
    schemaVersion: 1,
    generatedAt: new Date().toISOString(),
    targetClass: "debug-wasm-batched-live-webgl",
    host: { platform: os.platform(), release: os.release(), arch: os.arch(), cpuModel: os.cpus()[0]?.model ?? "unknown", cpuCount: os.cpus().length },
    results,
    pass: failures.length === 0,
    failures,
  };
  await writeFile(artifact, JSON.stringify(report, null, 2) + "\n");
  console.log(`scale artifact: ${artifact}`);
  if (failures.length) process.exit(1);
  console.log("1K+ live hypergraph performance gate passed");
}

main().catch((error) => { console.error(error); process.exit(1); });
