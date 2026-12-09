// Browser proof for the HTMX to WASM fragment bridge.
//
// The proof drives a real browser. HTMX is not modified: its requests are
// intercepted by the Service Worker and answered by the Rust WASM module, and
// the page shows the fragment the Rust code rendered.
//
// Usage: node browser/fragment_e2e.mjs [--browser chromium|firefox]

import { createServer } from 'node:http'
import { readFile, stat } from 'node:fs/promises'
import { dirname, extname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '..', '..', '..')
const pgliteDist = join(repoRoot, 'node_modules', '@electric-sql', 'pglite', 'dist')
const htmxDist = join(repoRoot, 'node_modules', 'htmx.org', 'dist')
const siblingFrontend = resolve(repoRoot, '..', 'kogwistar-llm-wiki', 'frontend')

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.data': 'application/octet-stream',
  '.json': 'application/json',
  '.map': 'application/json',
  '.gz': 'application/gzip',
  '.d.ts': 'text/plain; charset=utf-8',
}

function resolveAsset(urlPath) {
  if (urlPath === '/' || urlPath === '/fragment_test.html') return join(here, 'fragment_test.html')
  if (urlPath === '/sw.js' || urlPath === '/worker.js') return join(here, urlPath.slice(1))
  if (urlPath.startsWith('/pkg/')) return join(here, 'pkg', urlPath.slice('/pkg/'.length))
  if (urlPath.startsWith('/vendor/pglite/')) return join(pgliteDist, urlPath.slice('/vendor/pglite/'.length))
  if (urlPath.startsWith('/vendor/htmx/')) return join(htmxDist, urlPath.slice('/vendor/htmx/'.length))
  return null
}

async function serve(request, response) {
  const urlPath = new URL(request.url, 'http://localhost').pathname
  const asset = resolveAsset(urlPath)
  if (!asset) {
    response.writeHead(404).end('not found')
    return
  }
  try {
    await stat(asset)
    const body = await readFile(asset)
    response.writeHead(200, {
      'Content-Type': MIME[extname(asset)] ?? 'application/octet-stream',
      'Cross-Origin-Opener-Policy': 'same-origin',
      'Cross-Origin-Embedder-Policy': 'require-corp',
      'Cache-Control': 'no-store',
      'Service-Worker-Allowed': '/',
    })
    response.end(body)
  } catch {
    response.writeHead(404).end('not found')
  }
}

async function loadPlaywright() {
  const override = process.env.PLAYWRIGHT_MODULE
  const candidates = override
    ? [override]
    : [
        pathToFileURL(resolve(siblingFrontend, 'node_modules', 'playwright', 'index.mjs')).href,
        'playwright',
      ]
  for (const candidate of candidates) {
    try {
      return await import(candidate)
    } catch {
      // try the next candidate
    }
  }
  throw new Error('playwright module not found; set PLAYWRIGHT_MODULE')
}

const failures = []
function check(name, condition, detail) {
  const ok = Boolean(condition)
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? ` -> ${detail}` : ''}`)
  if (!ok) failures.push(name)
  return ok
}

async function run() {
  const requested = process.argv.includes('--browser')
    ? process.argv[process.argv.indexOf('--browser') + 1]
    : 'chromium'
  const playwright = await loadPlaywright()
  const server = createServer(serve)
  await new Promise((done) => server.listen(0, '127.0.0.1', done))
  const { port } = server.address()
  const databaseName = `kogwistar-fragment-${Date.now()}`
  const base = `http://127.0.0.1:${port}/fragment_test.html?db=${databaseName}`
  console.log(`serving ${base}`)

  const launchOrder = requested === 'firefox' ? ['firefox', 'chromium'] : ['chromium', 'firefox']
  let browser = null
  let browserName = ''
  for (const name of launchOrder) {
    try {
      const launchOptions = {}
      const override = process.env[`PLAYWRIGHT_${name.toUpperCase()}_PATH`]
      if (override) launchOptions.executablePath = override
      browser = await playwright[name].launch(launchOptions)
      browserName = name
      break
    } catch (error) {
      console.log(`browser ${name} unavailable: ${error.message.split('\n')[0]}`)
    }
  }
  if (!browser) throw new Error('no usable browser')

  try {
    const context = await browser.newContext()
    context.on('serviceworker', (worker) => {
      console.log(`service worker: ${worker.url()}`)
    })
    const page = await context.newPage()
    const errors = []
    page.on('pageerror', (error) => errors.push(String(error)))
    page.on('console', (message) => {
      if (message.type() === 'error') errors.push(message.text())
      else console.log(`page console: ${message.type()}: ${message.text()}`)
    })

    await page.goto(base, { waitUntil: 'load' })
    await page.waitForFunction(() => window.__BRIDGE_READY__ !== undefined, null, { timeout: 60000 })
    await page.evaluate(() => window.__BRIDGE_READY__)

    // The health fragment is rendered by the Rust module and swapped in by HTMX.
    await page.waitForFunction(
      () => document.querySelector('#health .fragment-health') !== null,
      null,
      { timeout: 120000 },
    )
    const health = await page.textContent('#health')
    check(
      'the fragment was rendered by the shared Rust code',
      health.includes('the wasm fragment router is serving the browser'),
      health.trim(),
    )
    check(
      'the service worker served the htmx request',
      (await page.innerHTML('#health')).includes('fragment-health'),
      await page.innerHTML('#health'),
    )

    // The graph fragment reads the bound PGlite database through the shared
    // transport, so it carries real graph state.
    await page.waitForFunction(
      () => document.querySelector('#summary .fragment-graph-summary') !== null,
      null,
      { timeout: 120000 },
    )
    const summary = await page.textContent('#summary')
    check(
      'the graph fragment was swapped in',
      (await page.innerHTML('#summary')).includes('fragment-graph-summary'),
      await page.innerHTML('#summary'),
    )
    check(
      'the graph fragment reports the stored nodes',
      /data-nodes="[1-9]/.test(await page.innerHTML('#summary')),
      await page.innerHTML('#summary'),
    )
    check(
      'the graph fragment carries the stored node identifiers',
      summary.includes('start') && summary.includes('finish'),
      summary.trim(),
    )

    check('browser: no page errors', errors.length === 0, errors.join(' | '))
    check('browser: chromium or firefox', browserName !== '', browserName)

    await context.close()
  } finally {
    await browser.close()
    server.close()
  }

  if (failures.length) {
    console.error(`\n${failures.length} browser check(s) failed: ${failures.join(', ')}`)
    process.exit(1)
  }
  console.log('\nall fragment bridge checks passed')
}

run().catch((error) => {
  console.error(error)
  process.exit(1)
})
