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
  ".mjs": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
  ".map": "application/json",
};

function resolveAsset(urlPath) {
  if (urlPath === "/" || urlPath === "/webgl_test.html") return join(webDir, "webgl_test.html");
  if (urlPath === "/webgl_layout_worker.js") return join(webDir, "webgl_layout_worker.js");
  if (urlPath.startsWith("/pkg/")) return join(webDir, "pkg", urlPath.slice(5));
  if (urlPath.startsWith("/vendor/pglite/")) return join(pgliteDist, urlPath.slice(15));
  return null;
}

async function serve(request, response) {
  const asset = resolveAsset(new URL(request.url, "http://localhost").pathname);
  if (!asset) {
    response.writeHead(404).end("not found");
    return;
  }
  try {
    await stat(asset);
    response.writeHead(200, {
      "Content-Type": mime[extname(asset)] ?? "application/octet-stream",
      "Cache-Control": "no-store",
    });
    response.end(await readFile(asset));
  } catch {
    response.writeHead(404).end("not found");
  }
}

async function loadPlaywright() {
  const override = process.env.PLAYWRIGHT_MODULE;
  const candidates = override ? [override] : [
    pathToFileURL(resolve(repoRoot, "../kogwistar-llm-wiki/frontend/node_modules/playwright/index.mjs")).href,
    "playwright",
  ];
  for (const candidate of candidates) {
    try { return await import(candidate); } catch { /* try next */ }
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
  const graphMode = process.argv.includes("--graph");
  const requested = process.argv.includes("--browser")
    ? process.argv[process.argv.indexOf("--browser") + 1]
    : "chromium";
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const { port } = server.address();
  const url = `http://127.0.0.1:${port}/webgl_test.html${graphMode ? "?graph=1" : ""}`;
  const browser = await playwright[requested].launch();
  try {
    const page = await (await browser.newContext()).newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => {
      if (message.type() === "error") errors.push(message.text());
    });
    await page.goto(url, { waitUntil: "load" });
    await page.waitForFunction(() => window.__WEBGL_RESULTS__?.pass === true, null, { timeout: 20000 })
      .catch(async (error) => {
        const pageState = await page.evaluate(() => document.body.innerText);
        throw new Error(`${error.message}\npage state:\n${pageState}`);
      });
    const accessibleEntityIds = await page.locator("#accessible-entities button").evaluateAll(
      (buttons) => buttons.map((button) => button.dataset.entityId),
    );
    await page.locator("#accessible-entities button").first().click();
    await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.entity?.kind === "entity");
    await page.locator("#accessible-hubs button").first().click();
    await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.hub?.kind === "hub");
    let edgeInspection = null;
    let hyperedgeInspection = null;
    if (graphMode) {
      await page.locator("#accessible-entities button[data-entity-id=edge-alpha-beta]").click();
      await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.entity?.record?.id === "edge-alpha-beta");
      edgeInspection = await page.evaluate(() => window.__WEBGL_RESULTS__.inspection.entity);
      await page.locator("#accessible-entities button[data-entity-id=hyperedge-context]").click();
      await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.entity?.record?.id === "hyperedge-context");
      hyperedgeInspection = await page.evaluate(() => window.__WEBGL_RESULTS__.inspection.entity);
      await page.locator("#accessible-entities button[data-entity-id=alpha]").click();
      await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.entity?.record?.id === "alpha");
      await page.locator("#accessible-hubs button").first().click();
      await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.hub?.kind === "hub");
    }
    const results = await page.evaluate(() => window.__WEBGL_RESULTS__);

    const expectedEntities = graphMode ? 5 : 3;
    const expectedAccessibleIds = graphMode
      ? ["alpha", "beta", "edge-alpha-beta", "hyperedge-context", "zeta"]
      : ["alpha", "beta", "zeta"];
    check("WG-1.4: WebGL consumes the Rust frame", results.frames.individual.entities.length === expectedEntities, JSON.stringify(results.frames));
    check("WG-1.5: WebGL draws a non-transparent pixel", results.nonTransparentPixel?.[3] > 0, JSON.stringify(results.nonTransparentPixel));
    check("WG-1.6: frame metadata is recorded", results.frames.individual.draw_calls === expectedEntities && results.frames.hub.hubs.length > 0, JSON.stringify(results.frames));
    check("WG-1.7: WebGL renderer is reported", typeof results.renderer === "string" && results.renderer.length > 0, results.renderer);
    check("WG-1.8: page lifecycle has no errors", errors.length === 0, errors.join(" | "));
    check(
      "SP-1.9: shell calls Rust selection",
      results.selection?.entity?.kind === "entity" && results.selection?.hub?.kind === "hub",
      JSON.stringify(results.selection),
    );
    check(
      "SP-1.10: shell records Rust prefetch plan",
      results.prefetch?.regions?.[0]?.lower?.[0] === 30
        && results.prefetch?.regions?.[1]?.lower?.[0] === 10
        && results.prefetch?.skipped?.length === 1,
      JSON.stringify(results.prefetch),
    );
    check(
      "DL-1.7: browser obtains the Rust dense fixture",
      results.dense?.nodeCount === 128 && results.dense?.edgeCount === 1025,
      JSON.stringify(results.dense),
    );
    check(
      "DL-1.8: browser records the Rust local layout",
      results.dense?.worker === true && results.dense?.remainingCollisions === 0 && results.dense?.movedEntities > 0,
      JSON.stringify(results.dense),
    );
    check(
      "DL-1.9: browser records profiling dimensions",
      results.profile?.population === 1153
        && results.profile?.visibleEntities === 1153
        && results.profile?.payloadBytes > 0
        && ["fixtureMs", "frameMs", "layoutMs", "drawMs"].every((key) => Number.isFinite(results.profile?.[key]))
        && typeof results.profile?.renderer === "string",
      JSON.stringify(results.profile),
    );
    check("DL-1.10: dense page lifecycle has no errors", errors.length === 0, errors.join(" | "));
    check(
      "AX-1.6: accessible DOM follows Rust order",
      JSON.stringify(accessibleEntityIds) === JSON.stringify(results.accessible?.entityIds)
        && JSON.stringify(accessibleEntityIds) === JSON.stringify(expectedAccessibleIds),
      JSON.stringify({ accessibleEntityIds, rust: results.accessible }),
    );
    const alphaFrame = results.frames.individual.entities.find((entity) => entity.id === "alpha");
    check(
      "AX-1.7: entity inspector returns the exact Core record",
      results.inspection?.entity?.kind === "entity"
        && JSON.stringify(results.inspection.entity.record) === JSON.stringify(alphaFrame?.record),
      JSON.stringify(results.inspection.entity),
    );
    check(
      "AX-1.8: hub inspector returns members and count",
      results.inspection?.hub?.kind === "hub"
        && results.inspection.hub.count === results.frames.hub.hubs[0].count
        && JSON.stringify(results.inspection.hub.ids) === JSON.stringify(results.frames.hub.hubs[0].ids),
      JSON.stringify(results.inspection.hub),
    );
    check("AX-1.9: accessible interactions have no errors", errors.length === 0, errors.join(" | "));
    if (graphMode) {
      check(
        "WG-2.1: Rust resolves binary and hyperedge geometry",
        results.frames.individual.edges.length === 2
          && results.edgeGeometry?.binary === 1
          && results.edgeGeometry?.hyperedges === 1
          && results.edgeGeometry?.spokes === 4,
        JSON.stringify(results.edgeGeometry),
      );
      check(
        "WG-2.2: WebGL uses four instanced draw calls",
        results.gpuDrawCalls === 4 && results.drawCalls === 9,
        JSON.stringify({ gpu: results.gpuDrawCalls, primitives: results.drawCalls }),
      );
      const visible = (pixel) => pixel?.length === 4 && pixel[3] > 0;
      check(
        "WG-2.4: binary and hyperedge pixels are actually drawn",
        visible(results.edgePixels?.binary)
          && visible(results.edgePixels?.hyperedgeCenter)
          && visible(results.edgePixels?.spoke)
          && results.edgePixels.hyperedgeCenter[0] > results.edgePixels.hyperedgeCenter[1]
          && results.edgePixels.hyperedgeCenter[1] > results.edgePixels.hyperedgeCenter[2],
        JSON.stringify(results.edgePixels),
      );
      check(
        "WG-2.5: binary-edge inspector preserves its exact record",
        edgeInspection?.is_edge === true
          && JSON.stringify(edgeInspection.record.source_ids) === JSON.stringify(["alpha"])
          && JSON.stringify(edgeInspection.record.target_ids) === JSON.stringify(["beta"]),
        JSON.stringify(edgeInspection),
      );
      check(
        "WG-2.6: hyperedge inspector preserves edge participation",
        hyperedgeInspection?.is_edge === true
          && hyperedgeInspection.record.source_ids.includes("edge-alpha-beta")
          && hyperedgeInspection.record.source_ids.length + hyperedgeInspection.record.target_ids.length === 4,
        JSON.stringify(hyperedgeInspection),
      );
      const alphaPosition = results.frames.individual.entities.find((entity) => entity.id === "alpha").screen_position;
      const betaPosition = results.frames.individual.entities.find((entity) => entity.id === "beta").screen_position;
      check(
        "WG-2.7: collision layout separates Alpha and Beta",
        Math.hypot(alphaPosition[0] - betaPosition[0], alphaPosition[1] - betaPosition[1]) >= 80,
        JSON.stringify({ alphaPosition, betaPosition }),
      );
      check(
        "WG-2.3: graph mode completes every parity flag",
        results.graphMode === true && Object.values(results.flags).every(Boolean),
        JSON.stringify(results.flags),
      );
    }
  } finally {
    await browser.close();
    server.close();
  }
  if (failures.length) process.exit(1);
  console.log(graphMode ? "\nWebGL graph baseline passed" : "\nWebGL baseline passed");
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
