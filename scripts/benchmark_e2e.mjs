#!/usr/bin/env node

import { createServer } from "node:http";
import { readFile, stat, mkdir, writeFile } from "node:fs/promises";
import { dirname, extname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import os from "node:os";
import { SHAPES, WARMUP_ITERATIONS, MEASURED_ITERATIONS } from "../crates/kogwistar-wasm-workbench/browser/benchmark_config.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = resolve(here, "..");
const webDir = join(repoRoot, "crates/kogwistar-wasm-workbench/browser");
const mime = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8", ".wasm": "application/wasm" };
function assetFor(pathname) {
  if (pathname === "/" || pathname === "/benchmark_test.html") return join(webDir, "benchmark_test.html");
  for (const name of ["benchmark_worker.js", "benchmark_config.mjs"]) {
    if (pathname === `/${name}`) return join(webDir, name);
  }
  if (pathname.startsWith("/pkg/")) return join(webDir, "pkg", pathname.slice(5));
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
function p95(values) {
  const sorted = [...values].sort((left, right) => left - right);
  return sorted[Math.ceil(sorted.length * 0.95) - 1];
}

async function main() {
  const requested = process.argv.includes("--browser") ? process.argv[process.argv.indexOf("--browser") + 1] : "chromium";
  const playwright = await loadPlaywright();
  const server = createServer(serve);
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const executablePath = process.env.PLAYWRIGHT_EXECUTABLE_PATH;
  const browser = await playwright[requested].launch(executablePath ? { executablePath } : {});
  let report;
  try {
    const page = await (await browser.newContext()).newPage();
    const errors = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => {
      console.log(`browser ${message.type()}: ${message.text()}`);
      if (message.type() === "error") errors.push(message.text());
    });
    await page.goto(`http://127.0.0.1:${server.address().port}/benchmark_test.html`, { waitUntil: "load" });
    await page.waitForFunction(() => window.__BENCHMARK_RESULTS__?.pass === true, null, { timeout: 300000 })
      .catch(async (error) => {
        const pageState = await page.evaluate(() => document.body.innerText);
        throw new Error(`${error.message}; page state: ${pageState}; errors: ${errors.join(" | ")}`);
      });
    const results = await page.evaluate(() => window.__BENCHMARK_RESULTS__);
    for (const run of results.runs) {
      const shape = SHAPES.find((candidate) => candidate.name === run.shape.name);
      check(
        "PF-1.3: " + shape.name + " population and collisions",
        run.iterations.length === MEASURED_ITERATIONS
          && run.iterations.every((iteration) => iteration.population === shape.expectedEntities
            && iteration.visibleEntities === shape.expectedEntities
            && iteration.remainingCollisions === 0)
          && run.drawCalls === shape.expectedEntities,
        JSON.stringify({ shape: shape.name, iterations: run.iterations.length }),
      );
      run.p95Ms = {};
      for (const phase of ["fixture", "frame", "layout"]) {
        const key = `${phase}Ms`;
        run.p95Ms[key] = p95(run.iterations.map((iteration) => iteration[key]));
        check(
          "PF-1.4: " + shape.name + " " + phase + " p95 within " + shape.budgetsMs[phase] + " ms",
          Number.isFinite(run.p95Ms[key]) && run.p95Ms[key] <= shape.budgetsMs[phase],
          `${run.p95Ms[key]} ms`,
        );
      }
      check(
        "PF-1.5: " + shape.name + " WebGL draw within budget",
        run.nonTransparentPixel?.[3] > 0 && run.glError === 0 && run.drawMs <= shape.budgetsMs.draw,
        JSON.stringify({ drawMs: run.drawMs, pixel: run.nonTransparentPixel }),
      );
    }
    const rawIterationsAreFinite = results.runs.every((run) => run.iterations.every((iteration) =>
      ["fixtureMs", "frameMs", "layoutMs"].every((key) => Number.isFinite(iteration[key])),
    ));
    check(
      "PF-1.6: report has raw iterations and browser/host environment",
      rawIterationsAreFinite && results.environment?.userAgent && results.environment?.renderer
        && results.config?.WARMUP_ITERATIONS === WARMUP_ITERATIONS,
      JSON.stringify(results.environment),
    );
    check("PF-1.8: benchmark page has no errors", errors.length === 0, errors.join(" | "));
    report = {
      schemaVersion: 1,
      generatedAt: new Date().toISOString(),
      targetClass: "debug-wasm-webgl-worker",
      config: { SHAPES, WARMUP_ITERATIONS, MEASURED_ITERATIONS },
      host: {
        platform: os.platform(),
        release: os.release(),
        arch: os.arch(),
        cpuModel: os.cpus()[0]?.model ?? "unknown",
        cpuCount: os.cpus().length,
        totalMemoryBytes: os.totalmem(),
        nodeVersion: process.version,
      },
      browser: results.environment,
      runs: results.runs,
      pass: failures.length === 0,
      failures,
    };
  } finally {
    await browser.close();
    server.close();
  }
  const artifactDirectory = join(repoRoot, "artifacts");
  await mkdir(artifactDirectory, { recursive: true });
  const artifact = join(artifactDirectory, "wasm-workbench-benchmark.json");
  await writeFile(artifact, JSON.stringify(report, null, 2) + "\n");
  console.log(`benchmark artifact: ${artifact}`);
  if (failures.length) process.exit(1);
  console.log("WebGL performance gate passed");
}
main().catch((error) => { console.error(error); process.exit(1); });
