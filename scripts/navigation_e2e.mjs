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
const close = (left, right, tolerance = 0.001) => Math.abs(left - right) <= tolerance;

async function main() {
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const origin = `http://127.0.0.1:${server.address().port}`;
  const browser = await playwright.chromium.launch();
  const page = await (await browser.newContext({ viewport: { width: 1400, height: 1000 } })).newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(String(error)));
  page.on("console", (message) => { if (message.type() === "error") errors.push(message.text()); });
  const canvas = page.locator("#canvas");
  const api = (expression) => page.evaluate(expression);
  const load = async () => {
    await page.goto(`${origin}/scale_test.html?static=1`, { waitUntil: "load" });
    await page.waitForFunction(() => window.__SCALE_RESULTS__?.navigationReady === true, null, { timeout: 60000 });
    await canvas.scrollIntoViewIfNeeded();
  };
  const clientPoint = async (backing) => {
    const bounds = await canvas.boundingBox();
    return {
      x: bounds.x + backing[0] * bounds.width / 1200,
      y: bounds.y + backing[1] * bounds.height / 900,
    };
  };
  const entityPoint = async (id) => clientPoint(await page.evaluate(
    (entityId) => window.__SCALE_NAVIGATION__.projectEntity(entityId),
    id,
  ));
  const drag = async (from, to) => {
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(to.x, to.y, { steps: 6 });
    await page.mouse.up();
  };
  try {
    await load();
    const initialPosition = await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"));
    const backgroundPoint = await clientPoint([300, 100]);
    await drag(backgroundPoint, { x: backgroundPoint.x + 100, y: backgroundPoint.y + 40 });
    const panned = await api(() => window.__SCALE_NAVIGATION__.getState());
    check("NV-1: background drag pans without moving a node",
      close(panned.pan[0], 100, 1) && close(panned.pan[1], 40, 1)
        && JSON.stringify(await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"))) === JSON.stringify(initialPosition),
      JSON.stringify(panned));

    await load();
    const zoomPoint = await entityPoint("node-0000");
    const rawZoom = await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"));
    await page.mouse.move(zoomPoint.x, zoomPoint.y);
    await page.mouse.wheel(0, -400);
    const zoomed = await api(() => window.__SCALE_NAVIGATION__.getState());
    const zoomedPoint = await api(() => window.__SCALE_NAVIGATION__.projectEntity("node-0000"));
    const zoomClient = await clientPoint(zoomedPoint);
    check("NV-2: wheel zoom preserves the cursor world anchor",
      zoomed.scale > 400 && close(zoomClient.x, zoomPoint.x, 1) && close(zoomClient.y, zoomPoint.y, 1)
        && JSON.stringify(await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"))) === JSON.stringify(rawZoom),
      JSON.stringify({ zoomed, zoomClient, zoomPoint }));

    await load();
    const nodeBefore = await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"));
    const nodePoint = await entityPoint("node-0000");
    await drag(nodePoint, { x: nodePoint.x + 100, y: nodePoint.y + 40 });
    const nodeAfter = await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"));
    const incident = await api(() => window.__SCALE_NAVIGATION__.edgeGeometry("edge-0000-01"));
    check("NV-3: node drag updates the node and incident edge only",
      close(nodeAfter[0], nodeBefore[0] + 0.25) && close(nodeAfter[1], nodeBefore[1] + 0.1)
        && close(incident.start[0], nodeAfter[0]) && close(incident.start[1], nodeAfter[1]),
      JSON.stringify({ nodeBefore, nodeAfter, incident }));

    await load();
    const edgeBefore = await api(() => window.__SCALE_NAVIGATION__.edgeGeometry("edge-0000-01"));
    const edgePoint = await clientPoint([
      (edgeBefore.start[0] + edgeBefore.end[0]) / 2,
      (edgeBefore.start[1] + edgeBefore.end[1]) / 2,
    ]);
    const edgeClient = await page.evaluate((edge) => window.__SCALE_NAVIGATION__.projectPoint([
      (edge.start[0] + edge.end[0]) / 2,
      (edge.start[1] + edge.end[1]) / 2,
    ]), edgeBefore);
    const edgeClientPoint = await clientPoint(edgeClient);
    await drag(edgeClientPoint, { x: edgeClientPoint.x + 80, y: edgeClientPoint.y + 20 });
    const nodeZero = await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0000"));
    const nodeOne = await api(() => window.__SCALE_NAVIGATION__.positionFor("node-0001"));
    check("NV-4: binary-edge drag rigidly moves both endpoint nodes",
      close(nodeZero[0], edgeBefore.start[0] + 0.2) && close(nodeZero[1], edgeBefore.start[1] + 0.05)
        && close(nodeOne[0], edgeBefore.end[0] + 0.2) && close(nodeOne[1], edgeBefore.end[1] + 0.05),
      JSON.stringify({ edgeBefore, nodeZero, nodeOne, edgePoint }));

    await load();
    const hyperBefore = await api(() => window.__SCALE_NAVIGATION__.edgeGeometry("hyperedge-0000"));
    const hyperClient = await clientPoint(await page.evaluate(
      (center) => window.__SCALE_NAVIGATION__.projectPoint(center),
      hyperBefore.center,
    ));
    await drag(hyperClient, { x: hyperClient.x + 60, y: hyperClient.y + 30 });
    const hyperAfter = await api(() => window.__SCALE_NAVIGATION__.edgeGeometry("hyperedge-0000"));
    check("NV-5: hyperedge drag moves its centre and spokes, not participants",
      close(hyperAfter.center[0], hyperBefore.center[0] + 0.15)
        && close(hyperAfter.center[1], hyperBefore.center[1] + 0.075)
        && JSON.stringify(hyperAfter.endpoints) === JSON.stringify(hyperBefore.endpoints),
      JSON.stringify({ hyperBefore, hyperAfter }));

    await load();
    const focusPoint = await entityPoint("node-0000");
    await page.mouse.dblclick(focusPoint.x, focusPoint.y);
    const focused = await api(() => window.__SCALE_NAVIGATION__.getState());
    const centered = await clientPoint(await api(() => window.__SCALE_NAVIGATION__.projectEntity("node-0000")));
    const canvasBounds = await canvas.boundingBox();
    const canvasCenter = { x: canvasBounds.x + canvasBounds.width / 2, y: canvasBounds.y + canvasBounds.height / 2 };
    const unrelatedAlpha = await api(() => window.__SCALE_NAVIGATION__.colorFor("node-0500", [0.2, 0.6, 1])[3]);
    check("NV-6: double-click focuses, centres and fades unrelated entities",
      focused.focusId === "node-0000" && focused.scale === 800
        && close(centered.x, canvasCenter.x, 1) && close(centered.y, canvasCenter.y, 1) && unrelatedAlpha < 0.1,
      JSON.stringify({ focused, centered, canvasCenter, unrelatedAlpha }));
    await page.evaluate(() => { document.getElementById('clear-focus').click(); });
    check("NV-6b: clear focus restores full opacity",
      (await api(() => window.__SCALE_NAVIGATION__.colorFor("node-0500", [0.2, 0.6, 1])[3])) === 1);

    await load();
    await api(() => window.__SCALE_NAVIGATION__.setPan([-5000, 0]));
    await page.waitForTimeout(500);
    const culled = await api(() => window.__SCALE_RESULTS__.culling);
    check("NV-7: far-offscreen entities are culled",
      culled.nodes < 1024 && culled.binaryEdges < 2048,
      JSON.stringify(culled));
    await api(() => window.__SCALE_NAVIGATION__.setPan([0, 0]));
    await page.waitForTimeout(500);
    check("NV-7b: returning to the viewport restores the full graph",
      (await api(() => window.__SCALE_RESULTS__.culling.nodes)) === 1024);
    check("NV-8: navigation has no page errors", errors.length === 0, errors.join(" | "));
  } finally {
    await browser.close();
    server.close();
  }
  if (failures.length) process.exit(1);
  console.log("Interactive graph navigation checks passed");
}

main().catch((error) => { console.error(error); process.exit(1); });
