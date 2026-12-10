# Browser UI tutorial

This guide runs the Kogwistar Rust/WASM workbench in a real browser. No
Python process, container, TCP database or native MCP server is required.

## What you can do

- Load the shared workflow graph into an in-page PGlite database and read it
  back through the same Rust Core contracts used by the native path.
- Render a small graph with WebGL and inspect an entity or an aggregated hub
  through accessible buttons.
- Verify that the displayed record retains provenance and ACL data rather than
  a JavaScript re-projection.

These pages are executable proof interfaces, not a separate TypeScript graph
implementation and not a hosted MCP server.

## Prerequisites
## Architecture

The executable path stays inside the browser: the page calls platform
adapters, the module Worker runs the Rust/WASM workbench and shared Core
contracts, and PGlite persists committed data. The optional remote MCP
endpoint is client-only.

![Browser execution architecture](assets/browser-execution-architecture.svg)

The tutorial itself distinguishes observation, required real actions, the
isolated sandbox and clearly labelled simulation.

![Interactive tutorial flow](assets/browser-tutorial-flow.svg)


- Node.js 20 or later and npm.
- Rust with the `wasm32-unknown-unknown` target. CI uses Rust 1.97.1.
- The `kogwistar` and `kogwistar-llm-wiki` repositories checked out as siblings
  of this repository. The Cargo manifests use those relative paths; CI records
  the exact compatible revisions in `.github/workflows/ci.yml`.
- A current Chromium or Firefox browser.

From the repository root:

```powershell
npm install
rustup target add wasm32-unknown-unknown
npm run build:wasm
```

The build script compiles both WASM crates and installs the lockfile-matching
`wasm-bindgen-cli` under `.tools/` on its first run.

## Start the UI

```powershell
npm run serve
```

Keep that terminal running. The server listens only on `127.0.0.1:8000`; do
not open the HTML through `file://`, because the WASM module, Worker and
PGlite assets require HTTP.

## Render and inspect a graph
## Use the interactive tutorial

Open <http://127.0.0.1:8000/tutorial.html>. It turns this guide into an
actual guided page with progress, keyboard-accessible steps and a spotlight.

| Tutorial style | What you do |
| --- | --- |
| Product tour | Enable **Watch-only tour** and observe with **Next**. |
| Spotlight tutorial | Follow the highlighted real control in each step. |
| Interactive walkthrough | **Next** stays locked until you actually load, bind and run the workload. |
| Sandbox tutorial | Perform entity and hub inspection inside the embedded real application. |
| Simulation | Compare a clearly labelled sample workflow; it is never presented as executable evidence. |

![Interactive tutorial with a spotlight and real sandbox](assets/browser-interactive-tutorial.png)


Open <http://127.0.0.1:8000/webgl_test.html?graph=1> and wait for the blue
nodes, the gray binary edge, the orange hyperedge and accessible lists.
The hyperedge includes the binary edge itself as a participant, so the display
demonstrates an edge connecting another edge rather than only node-to-node lines.

![Instanced WebGL hypergraph with an edge participating in a hyperedge](assets/browser-webgl-hypergraph.png)

1. **Accessible entities** lists Alpha, Beta and Zeta in Rust-sorted order.
2. Select **Alpha (alpha)**. The inspector shows the exact Core record,
   including `provenance.source: browser-fixture` and `acl: [reader]`.
3. Select **Hub 0,0 (5)**. The inspector reports the hub cell, all five
   member IDs and `count: 5`; it does not invent a new graph node.
4. The diagnostics below the inspector record the Rust selection, prefetch,
   Worker layout and WebGL checks. The dense layout runs in a module Worker,
   not on the page thread.

![Entity inspector in the browser](assets/browser-workbench-entity-inspector.png)

![Hub inspector in the browser](assets/browser-workbench-hub-inspector.png)

## Run the PGlite workflow proof

Open <http://127.0.0.1:8000/browser_test.html> and use the buttons in order:

1. **Load WASM** loads the Rust module and creates the in-page PGlite instance.
2. **Bind database** connects that instance to the Rust transport.
3. **Run workload** creates the shared workflow graph and reads it back. The
   result includes `consistent: true`, two nodes and one edge.
4. **Server version** reports the actual PGlite/PostgreSQL version.

Buttons remain disabled until the preceding step is ready. Green messages are
pass results; a red message contains the error to fix.

![PGlite workflow proof](assets/browser-workbench-pglite-proof.png)

## Prove it is really running

- Browser DevTools Network should load `kogwistar_wasm_workbench_bg.wasm`, the
  generated JS wrapper, PGlite and the module Worker without a 404.
- Run the real-browser checks instead of relying on a screenshot:

```powershell
npm run test:render-backend
npm run test:tutorial
npm run test:webgl
npm run test:webgl-graph
npm run test:browser
npm run test:data-runtime
npm run test:durability
npm run test:page-durability -- --browser firefox
```

- Compare native and browser shared scenarios:

```powershell
npm run test:parity
npm run test:audit
```

- Profile the three dense WebGL workloads with explicit budgets:

```powershell
npm run test:benchmark
```

The benchmark writes `artifacts/wasm-workbench-benchmark.json`. Machine-specific
artifacts are intentionally ignored by Git.

- Prove steady-state interaction with 1024 nodes, 2048 binary edges and 64
  hyperedges (257 spokes). The gate drives 120 live frames and real inspector
  clicks, with p95 <= 20 ms, p99 <= 34 ms, draw p95 <= 8 ms and inspector
  latency <= 100 ms. Initialization long tasks are reported separately.

```powershell
npm run test:scale
```

Open <http://127.0.0.1:8000/scale_test.html> for the same live workload. The
scale artifact is `artifacts/wasm-workbench-scale.json`; it records raw frame
intervals, the browser renderer and the expanded-static-buffer target class.

For background dragging, cursor-anchored zoom, node/edge/hyperedge dragging,
focus/fade and viewport culling, see [Interactive graph navigation](interactive_graph_navigation.md).
The live page is <http://127.0.0.1:8000/scale_test.html?static=1>, and its real
pointer interaction gate is:

```powershell
npm run test:navigation
```

The same page also provides a **Bounded repulsion** checkbox and an **Embedding**
selector with PCA, UMAP and t-SNE. These run in a Worker and use the explicitly
labelled `mock-embedding-v1` fixture. Verify all projection modes with:

```powershell
npm run test:projection
```

## Recreate these screenshots

The committed images were captured by real Chromium automation, not mockups:

```powershell
npm run capture:browser-ui
```

The script starts the same server on port 8000, clicks the entity and hub,
runs the PGlite buttons and writes the four images under `doc/assets/`. If
Chromium is not installed, run `npx playwright install chromium` or set
`PLAYWRIGHT_EXECUTABLE_PATH` to an existing executable.

## Troubleshooting

- **A page stays on loading:** check the browser console and confirm that
  `npm run build:wasm` completed. The generated `browser/pkg/` files are not
  tracked and must exist locally.
- **Port 8000 is already used:** run `npm run serve -- --port 8001` and change
  the URL to port 8001. For screenshots, use `$env:PORT=8001` before
  `npm run capture:browser-ui`.
- **Worker or PGlite 404:** use `npm run serve`, not an arbitrary static file
  server; it exposes the generated module, Worker and `node_modules` PGlite
  paths with the required headers.
- **An old page appears:** stop the server, rebuild, then hard-refresh the
  browser. The provided server sends `Cache-Control: no-store`.

## Scope and durability

Rendering and inspecting a frame does not itself commit graph state. Mutations
use the shared Core authority and transaction path. Committed data is tested
across clean reload and abrupt page termination in Chromium and Firefox;
browser/OS crashes, power loss, quota eviction and million-node scalability
are not claimed by this tutorial.
