# Kogwistar WASM Workbench

The browser layer of the Kogwistar workbench.

This repository owns the Rust/WebAssembly workbench runtime, the browser page,
the JavaScript platform adapters, the browser CI gate and the static release.
It consumes the graph, runtime, workflow and store primitives from the
`kogwistar` core and the browser-compatible parts of `kogwistar-llm-wiki`. It
contains **no** graph, identity, lifecycle, provenance, ACL, event,
transaction or vector-search semantics of its own.

## Layout

    crates/kogwistar-wasm-workbench/   the browser workbench runtime (cdylib)
    crates/kogwistar-wasm-workbench/web/  the browser proof page
    crates/kogwistar-wasm-audit/       the native/browser parity gate
    doc/                               the ADR pack and the layer goal
    scripts/                           build, serve and browser drivers

Both crates are standalone Cargo workspaces. They reference the sibling
`kogwistar` and `kogwistar-llm-wiki` checkouts by relative path, so they
never join either repository's workspace manifest and never change a production
crate's public API.

## Sibling checkouts

The core and the application are expected as siblings of this repository:

    Documents/
      kogwistar/                  the core
      kogwistar-llm-wiki/         the application
      kogwistar-wasm-workbench/   this repository

CI checks them out at the same relative positions.

## Build and prove

```bash
npm install                       # PGlite and Playwright
npm run build:wasm                # cargo build + wasm-bindgen
npm run serve                     # serve the browser proof page
npm run test:browser              # the browser proof
npm run test:sse                  # the worker-backed HTMX SSE bridge
npm run test:parity               # native parity
npm run test:audit                # the native/browser parity gate
```

## Documentation

- `doc/tutorial_browser_ui.md` — browser UI steps with real screenshots.
- `doc/Kogwistar_Wasm_Workbench_ADR_Pack.md` — the decisions and the phases.
- `doc/browser_sync_protocol.md` — the single-writer browser sync protocol.
- `doc/wasm_workbench_layer_goal.md` — the goal this layer has to satisfy.

The worker-backed SSE bridge uses htmx 2.0.8 and the official SSE extension
2.2.2. The extension calls htmx 2's `api.swap` contract, which htmx 1.9.12
does not expose.

The browser delegation adapter also uses the Core
`DelegationAuthorityV1` contract directly. The browser may attenuate an
effect-owner parent authority, but it cannot mint broader authority or supply
its own graph-write principal.

The executable single-writer sync messages live in
`crates/kogwistar-wasm-workbench/src/sync.rs`. They enforce the namespace,
writer epoch and contiguous sequence rules without reimplementing Core event
or graph semantics.
