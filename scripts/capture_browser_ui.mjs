#!/usr/bin/env node

import { spawn } from "node:child_process";
import { mkdir } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..");
const port = Number(process.env.PORT ?? 8000);
const origin = `http://127.0.0.1:${port}`;
const assets = join(repoRoot, "doc", "assets");
const server = spawn(process.execPath, ["scripts/serve.mjs", "--port", String(port)], { cwd: repoRoot, stdio: ["ignore", "pipe", "pipe"] });
server.stdout.on("data", (chunk) => process.stdout.write(chunk));
server.stderr.on("data", (chunk) => process.stderr.write(chunk));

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

async function waitForServer() {
  for (let attempt = 0; attempt < 50; attempt += 1) {
    try {
      const response = await fetch(`${origin}/browser_test.html`);
      if (response.ok) return;
    } catch {}
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error("workbench server did not start");
}

async function main() {
  await mkdir(assets, { recursive: true });
  await waitForServer();
  const playwright = await loadPlaywright();
  const executablePath = process.env.PLAYWRIGHT_EXECUTABLE_PATH;
  const browser = await playwright.chromium.launch(executablePath ? { executablePath } : {});
  try {
    const page = await (await browser.newContext({ viewport: { width: 1440, height: 1200 }, deviceScaleFactor: 1 })).newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    await page.goto(`${origin}/webgl_test.html?graph=1`, { waitUntil: "load" });
    await page.waitForFunction(() => window.__WEBGL_RESULTS__?.pass === true, null, { timeout: 60000 });
    const graphScreenshot = join(assets, "browser-webgl-hypergraph.png");
    await page.screenshot({ path: graphScreenshot, fullPage: false });
    await page.locator("#accessible-entities button[data-entity-id=alpha]").click();
    await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.entity?.kind === "entity");
    const entityScreenshot = join(assets, "browser-workbench-entity-inspector.png");
    await page.screenshot({ path: entityScreenshot, fullPage: false });
    await page.locator("#accessible-hubs button").first().click();
    await page.waitForFunction(() => window.__WEBGL_RESULTS__?.inspection?.hub?.kind === "hub");
    const hubScreenshot = join(assets, "browser-workbench-hub-inspector.png");
    await page.screenshot({ path: hubScreenshot, fullPage: false });
    await page.goto(`${origin}/browser_test.html`, { waitUntil: "load" });
    await page.locator("#loadBtn").click();
    await page.waitForFunction(() => !document.querySelector("#bindBtn").disabled, null, { timeout: 60000 });
    await page.locator("#bindBtn").click();
    await page.waitForFunction(() => !document.querySelector("#workloadBtn").disabled);
    await page.locator("#workloadBtn").click();
    await page.waitForFunction(() => document.querySelector("#results").innerText.includes("consistent"), null, { timeout: 60000 });
    await page.locator("#versionBtn").click();
    await page.waitForFunction(() => document.querySelector("#results").innerText.includes("PostgreSQL"));
    const pgliteScreenshot = join(assets, "browser-workbench-pglite-proof.png");
    await page.screenshot({ path: pgliteScreenshot, fullPage: false });
    if (errors.length) throw new Error(errors.join(" | "));
    console.log(`captured ${entityScreenshot}`);
    console.log(`captured ${graphScreenshot}`);
    console.log(`captured ${hubScreenshot}`);
    console.log(`captured ${pgliteScreenshot}`);
  } finally {
    await browser.close();
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
}).finally(() => {
  server.kill();
});
