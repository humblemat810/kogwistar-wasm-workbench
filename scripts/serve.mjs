// Serve the browser workbench proof page.
//
// The page imports PGlite from the node_modules install and the wasm module
// from the generated package directory.
//
// Usage: node scripts/serve.mjs [--port 8000]

import { createServer } from 'node:http'
import { existsSync } from 'node:fs'
import { readFile, stat } from 'node:fs/promises'
import { basename, dirname, extname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '..')
const webDir = join(repoRoot, 'crates', 'kogwistar-wasm-workbench', 'browser')
const pgliteDist = join(repoRoot, 'node_modules', '@electric-sql', 'pglite', 'dist')
const htmxDist = join(repoRoot, 'node_modules', 'htmx.org', 'dist')

const portIndex = process.argv.indexOf('--port')
const port = portIndex >= 0 ? Number(process.argv[portIndex + 1]) : 8000

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.wasm': 'application/wasm',
  '.data': 'application/octet-stream',
  '.json': 'application/json',
  '.map': 'application/json',
  '.svg': 'image/svg+xml',
  '.gz': 'application/gzip',
  '.d.ts': 'text/plain; charset=utf-8',
}

function resolveAsset(urlPath) {
  if (urlPath === '/' || urlPath === '/browser_test.html') return join(webDir, 'browser_test.html')
  if (urlPath === '/webgl_test.html') return join(webDir, 'webgl_test.html')
  if (urlPath === '/scale_test.html') return join(webDir, 'scale_test.html')
  if (urlPath === '/navigation.mjs') return join(webDir, 'navigation.mjs')
  if (urlPath === '/projection.mjs') return join(webDir, 'projection.mjs')
  if (urlPath === '/projection_worker.mjs') return join(webDir, 'projection_worker.mjs')
  if (urlPath === '/viewport_planner.mjs') return join(webDir, 'viewport_planner.mjs')
  if (urlPath === '/worker_cache.mjs') return join(webDir, 'worker_cache.mjs')
  if (urlPath === '/request_queue.mjs') return join(webDir, 'request_queue.mjs')
  if (urlPath === '/lod.mjs') return join(webDir, 'lod.mjs')
  if (urlPath === '/entity_list.mjs') return join(webDir, 'entity_list.mjs')
  if (urlPath === '/event_watermark.mjs') return join(webDir, 'event_watermark.mjs')
  if (urlPath === '/webgl_layout_worker.js') return join(webDir, 'webgl_layout_worker.js')
  if (urlPath === '/tutorial.html') return join(webDir, 'tutorial.html')
  if (urlPath.startsWith('/assets/')) {
    const filename = basename(urlPath)
    const browserAsset = join(webDir, 'assets', filename)
    const documentAsset = join(repoRoot, 'doc', 'assets', filename)
    if (existsSync(documentAsset)) return documentAsset
    if (existsSync(browserAsset)) return browserAsset
    return documentAsset
  }
  if (urlPath.startsWith('/pkg/')) return join(webDir, 'pkg', urlPath.slice('/pkg/'.length))
  if (urlPath.startsWith('/vendor/pglite/')) return join(pgliteDist, urlPath.slice('/vendor/pglite/'.length))
  if (urlPath.startsWith('/vendor/htmx/')) return join(htmxDist, urlPath.slice('/vendor/htmx/'.length))
    return null
}

const server = createServer(async (request, response) => {
  const urlPath = new URL(request.url, 'http://localhost').pathname
  if (urlPath === '/favicon.ico') { response.writeHead(204).end(); return }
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
})
server.listen(port, '127.0.0.1', () => {
  console.log(`workbench proof page: http://127.0.0.1:${port}/browser_test.html`)
})



