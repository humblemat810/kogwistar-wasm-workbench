#!/usr/bin/env node

import { spawn } from "node:child_process";
import { mkdir } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..");
const port = Number(process.env.PORT ?? 8000);
const origin = `http://127.0.0.1:${port}`;
const server = spawn(process.execPath, ["scripts/serve.mjs", "--port", String(port)], { cwd: repoRoot, stdio: ["ignore", "pipe", "pipe"] });
server.stdout.on("data", (chunk) => process.stdout.write(chunk));
server.stderr.on("data", (chunk) => process.stderr.write(chunk));

async function loadPlaywright() {
  const candidates = process.env.PLAYWRIGHT_MODULE ? [process.env.PLAYWRIGHT_MODULE] : [pathToFileURL(resolve(repoRoot, "../kogwistar-llm-wiki/frontend/node_modules/playwright/index.mjs")).href, "playwright"];
  for (const candidate of candidates) { try { return await import(candidate); } catch {} }
  throw new Error("playwright module not found; set PLAYWRIGHT_MODULE");
}
async function waitForServer() {
  for (let attempt = 0; attempt < 50; attempt += 1) {
    try { if ((await fetch(`${origin}/tutorial.html`)).ok) return; } catch {}
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error("tutorial server did not start");
}
const failures = [];
function check(name, condition) {
  const ok = Boolean(condition);
  console.log(`${ok ? "PASS" : "FAIL"}  ${name}`);
  if (!ok) failures.push(name);
}

async function main() {
  await waitForServer();
  const playwright = await loadPlaywright();
  const executablePath = process.env.PLAYWRIGHT_EXECUTABLE_PATH;
  const browser = await playwright.chromium.launch(executablePath ? { executablePath } : {});
  try {
    const page = await (await browser.newContext({ viewport: { width: 1440, height: 1100 } })).newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    await page.goto(`${origin}/tutorial.html`, { waitUntil: "load" });
    check("tutorial renders as HTML", await page.locator("h1").innerText() === "Interactive browser tutorial");
    check("execution architecture diagram renders", await page.locator("#architecture-diagram").evaluate((image) => image.complete && image.naturalWidth > 0));
    check("tutorial flow diagram renders", await page.locator("#tutorial-flow-diagram").evaluate((image) => image.complete && image.naturalWidth > 0));
    await page.locator("#next").click();
    await page.locator("#next").click();
    check("interactive step initially blocks Next", await page.locator("#next").isDisabled());
    const app = page.frameLocator("#app-frame");
    await app.locator("#loadBtn").waitFor({ state: "visible", timeout: 30000 });
    check("real PGlite sandbox is embedded", await page.locator("#app-frame").evaluate((frame) => frame.src.includes("browser_test.html")));
    await app.locator("#loadBtn").click();
    await app.locator("#bindBtn:not([disabled])").waitFor({ state: "visible", timeout: 60000 });
    await app.locator("#bindBtn.tutorial-spotlight-target").waitFor({ state: "visible" });
    check("spotlight follows the next real control", await app.locator("#bindBtn").evaluate((element) => element.classList.contains("tutorial-spotlight-target")));
    await app.locator("#bindBtn").click();
    await page.waitForFunction(() => !document.querySelector("#next").disabled);
    await page.locator("#next").click();
    await app.locator("#workloadBtn").click();
    await app.locator("#results").filter({ hasText: "\"consistent\":true" }).waitFor({ timeout: 60000 });
    await page.waitForFunction(() => !document.querySelector("#next").disabled);
    check("real workload unlocks the walkthrough", true);
    await page.locator("#next").click();
    await page.waitForFunction(() => document.querySelector("#app-frame")?.src.includes("webgl_test.html"));
    const webglApp = page.frameLocator("#app-frame");
    await webglApp.locator("#results").waitFor({ state: "visible", timeout: 30000 });
    await webglApp.locator("body").evaluate(() => new Promise((resolve, reject) => { const started = Date.now(); const poll = () => window.__WEBGL_RESULTS__?.pass === true ? resolve() : Date.now() - started > 60000 ? reject(new Error("WebGL result timeout")) : setTimeout(poll, 100); poll(); }));
    await webglApp.locator("#accessible-entities button[data-entity-id=alpha]").click();
    await webglApp.locator("body").evaluate(() => new Promise((resolve, reject) => { const started = Date.now(); const poll = () => window.__WEBGL_RESULTS__?.inspection?.entity?.kind === "entity" ? resolve() : Date.now() - started > 60000 ? reject(new Error("entity inspection timeout")) : setTimeout(poll, 100); poll(); }));
    await webglApp.locator("#accessible-hubs button").first().click();
    await webglApp.locator("body").evaluate(() => new Promise((resolve, reject) => { const started = Date.now(); const poll = () => window.__WEBGL_RESULTS__?.inspection?.hub?.kind === "hub" ? resolve() : Date.now() - started > 60000 ? reject(new Error("hub inspection timeout")) : setTimeout(poll, 100); poll(); }));
    await page.waitForFunction(() => !document.querySelector("#next").disabled);
    check("sandbox requires real entity and hub inspection", true);
    await mkdir(join(repoRoot, "doc", "assets"), { recursive: true });
    await page.screenshot({ path: join(repoRoot, "doc", "assets", "browser-interactive-tutorial.png"), fullPage: false });
    await page.locator("#next").click();
    check("simulation is explicitly labelled", await page.locator("#simulation-panel").innerText().then((text) => text.includes("SIMULATED APPLICATION")));
    await page.locator("#sim-load").click();
    await page.locator("#sim-bind").click();
    await page.locator("#sim-run").click();
    check("simulation stays distinct from executable evidence", (await page.locator("#sim-status").innerText()).includes("not executable evidence"));
    await page.locator("#next").click();
    await page.locator("#next").click();
    check("tutorial reaches completion", await page.locator("#next").innerText() === "Completed");
    await page.goto(`${origin}/tutorial.html`, { waitUntil: "load" });
    await page.locator("#tour-mode").click();
    await page.locator("#next").click();
    await page.locator("#next").click();
    check("watch-only tour allows observation", await page.locator("#step-title").innerText() === "Load and bind");
    check("no uncaught page errors", errors.length === 0);
  } finally {
    await browser.close();
  }
  if (failures.length) process.exit(1);
  console.log("Interactive tutorial checks passed");
}

main().catch((error) => { console.error(error); process.exitCode = 1; }).finally(() => server.kill());
