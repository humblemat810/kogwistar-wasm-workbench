// Browser end-to-end test for the LLM provider flow in the kogwistar WASM workbench.
//
// Drives: Load WASM -> Prepare evidence -> Call LLM provider -> Generate answer -> Validate citations.
// The Prepare step is pure Rust (always passes). The provider fetch step requires a reachable
// OpenAI-compatible endpoint; set NVIDIA_API_KEY (and NVIDIA_API_BASE) to exercise the real call.
// Without a provider the fetch error path is verified instead.
//
// Usage: node scripts/provider_e2e.mjs [--browser chromium|firefox]

import { createServer } from 'node:http'
import { readFile, stat } from 'node:fs/promises'
import { dirname, extname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '..')
const webDir = join(repoRoot, 'crates', 'kogwistar-wasm-workbench', 'browser')
const pgliteDist = join(repoRoot, 'node_modules', '@electric-sql', 'pglite', 'dist')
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
  if (urlPath === '/' || urlPath === '/browser_test.html') return join(webDir, 'browser_test.html')
  if (urlPath.startsWith('/pkg/')) return join(webDir, 'pkg', urlPath.slice('/pkg/'.length))
  if (urlPath.startsWith('/vendor/pglite/')) return join(pgliteDist, urlPath.slice('/vendor/pglite/'.length))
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
  const base = `http://127.0.0.1:${port}/browser_test.html`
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

  const nvidiaApiKey = process.env.NVIDIA_API_KEY || ''
  const nvidiaApiBase = process.env.NVIDIA_API_BASE || 'https://integrate.api.nvidia.com/v1/chat/completions'
  const hasProvider = nvidiaApiKey.length > 0

  try {
    const context = await browser.newContext()
    const page = await context.newPage()
    const errors = []
    page.on('pageerror', (error) => errors.push(String(error)))
    page.on('console', (message) => {
      console.log(`browser console ${message.type()}: ${message.text()}`)
      if (message.type() === 'error') errors.push(message.text())
    })

    await page.goto(base, { waitUntil: 'load' })

    // 1. Load WASM
    await page.locator('#loadBtn').click()
    await page.waitForTimeout(5000)
    const loadEntry = page.locator('#results > div').last()
    const loadClass = await loadEntry.getAttribute('class')
    check('load wasm module', loadClass === 'pass', `${loadClass}`)

    // Configure provider endpoint/model
    await page.locator('#provEndpoint').fill(nvidiaApiBase)
    await page.locator('#provModel').selectOption({ label: 'nemotron-mini' })
    if (hasProvider) {
      await page.locator('#provApiKey').fill(nvidiaApiKey)
    }

    // 2. Prepare evidence (pure Rust)
    await page.locator('#provPrepareBtn').click()
    await page.waitForTimeout(3000)
    const provEntry = page.locator('#provResult > div').last()
    const provClass = await provEntry.getAttribute('class')
    check('prepare evidence (rust)', provClass === 'pass', `${provClass}`)

    // 3. Call LLM provider
    await page.locator('#provFetchBtn').click()
    await page.waitForTimeout(15000)
    const fetchEntry = page.locator('#provResult > div').last()
    const fetchClass = await fetchEntry.getAttribute('class')
    const fetchText = await fetchEntry.textContent()

    if (hasProvider) {
      check('call llm provider (fetch)', fetchClass === 'pass', `${fetchClass}: ${fetchText.slice(0, 200)}`)
      if (fetchClass === 'pass') {
        // 4. Generate answer (Rust validates citations)
        await page.locator('#provGenerateBtn').click()
        await page.waitForTimeout(5000)
        const genEntry = page.locator('#provResult > div').last()
        const genClass = await genEntry.getAttribute('class')
        check('generate answer with citations (rust)', genClass === 'pass', `${genClass}`)

        // 5. Validate citations (Rust)
        await page.locator('#provValidateBtn').click()
        await page.waitForTimeout(5000)
        const valEntry = page.locator('#provResult > div').last()
        const valClass = await valEntry.getAttribute('class')
        check('validate citations (rust)', valClass === 'pass', `${valClass}`)
      }
    } else {
      // Without a provider, the fetch should surface a network error (expected).
      check('provider fetch surfaces network error without provider',
        fetchClass === 'fail' || /fetch|network|HTTP|Failed/.test(fetchText),
        `${fetchClass}: ${fetchText.slice(0, 200)}`)
    }

    check('browser: no page errors', errors.length === 0, errors.join(' | '))
    check('browser: chromium or firefox', browserName !== '', browserName)

    await context.close()
  } finally {
    await browser.close()
    server.close()
  }

  if (failures.length) {
    console.error(`\n${failures.length} provider e2e check(s) failed: ${failures.join(', ')}`)
    process.exit(1)
  }
  console.log('\nall provider e2e checks passed')
}

run().catch((error) => {
  console.error(error)
  process.exit(1)
})
