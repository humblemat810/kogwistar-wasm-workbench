// Browser proof for the kogwistar WASM workbench.
//
// The proof drives the real Rust module in a real browser against a real
// PGlite database. The page only creates the database and hands it to the
// Rust module.
//
// Usage: node scripts/proof_e2e.mjs [--browser chromium|firefox]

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

    for (const [button, label] of [
      ['loadBtn', 'load the wasm module'],
      ['bindBtn', 'bind the database'],
      ['workloadBtn', 'run the workflow workload'],
      ['versionBtn', 'read the server version'],
    ]) {
      const locator = page.locator(`#${button}`)
      await locator.waitFor({ state: 'visible', timeout: 30000 })
      await locator.click()
      await page.waitForTimeout(button === 'workloadBtn' ? 15000 : 5000)
      const entry = page.locator('#results > div').last()
      const text = await entry.textContent()
      const cssClass = await entry.getAttribute('class')
      check(`the page ${label}`, cssClass === 'pass', `${cssClass}: ${text}`)
      if (cssClass !== 'pass') break
    }

    const authorityResults = await page.evaluate(() => window.__AUTHORITY_RESULTS__)
    check(
      'the browser derives the shared narrowed delegation authority',
      authorityResults?.narrowed?.delegated_by === 'browser:child'
        && JSON.stringify(authorityResults?.narrowed?.effective_capabilities) === JSON.stringify(['graph.read']),
      JSON.stringify(authorityResults),
    )
    check(
      'the browser rejects a delegation capability expansion',
      authorityResults?.expansionRejected === true,
      JSON.stringify(authorityResults),
    )
    const syncResults = await page.evaluate(() => window.__SYNC_RESULTS__)
    check(
      'the browser applies the shared contiguous sync batch',
      syncResults?.checkpoint?.last_seq === 2
        && syncResults?.checkpoint?.namespace === 'browser-sync',
      JSON.stringify(syncResults),
    )
    check(
      'the browser rejects a sync sequence gap',
      syncResults?.syncGapRejected === true,
      JSON.stringify(syncResults),
    )
    const serviceResults = await page.evaluate(() => window.__BROWSER_SERVICES__)
    check(
      'the browser exposes the shared conversation operation registry',
      Array.isArray(serviceResults?.conversationOperations)
        && serviceResults.conversationOperations.some(([operation, version]) =>
          operation === 'aa_prepare' && version === 'v1'),
      JSON.stringify(serviceResults?.conversationOperations),
    )
    check(
      'the browser captures and recalls through the portable memory crate',
      serviceResults?.memoryCapture?.status === 'captured'
        && serviceResults?.memoryRecall?.count === 1
        && serviceResults?.memoryRecall?.verified?.[0]?.statement === 'browser memory decision',
      JSON.stringify({ capture: serviceResults?.memoryCapture, recall: serviceResults?.memoryRecall }),
    )
    check(
      'the browser executes a shared conversation operation',
      serviceResults?.conversationEffect?.result?.final_state?.run_id === 'run-1'
        && serviceResults?.conversationEffect?.graph_mutation_batch_v2?.mutations?.[0]
          ?.payload?.metadata?.entity_type === 'agent_run',
      JSON.stringify(serviceResults?.conversationEffect),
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
  console.log('\nall browser proof checks passed')
}

run().catch((error) => {
  console.error(error)
  process.exit(1)
})
