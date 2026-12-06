# WASM Workbench Layer Goal

Spawned at the end of the browser-layer move · 6 December 2026

This is the goal the browser layer has to satisfy. It is separate from the
ADR pack: the ADR pack decides **how**; this goal states **what must be true**
and how it will be measured.

Requirement source: `doc/Kogwistar_Wasm_Workbench_ADR_Pack.md`, and the
measured compatibility audit in `kogwistar-llm-wiki`,
`doc/wasm_runtime_compatibility_audit.md`.

# The goal

The Kogwistar workbench must run in a browser with **no Python runtime, no
container and no TCP server**, and it must read and write the same graph
through the same Kogwistar Core contracts that the native path uses.

# Acceptance dimensions

Each dimension is reported independently. A dimension that is not measured is
not claimed.

| # | Dimension | Claim | Evidence required |
|---|-----------|-------|-------------------|
| G1 | **Shared semantics** | The browser uses the Core contracts unchanged | The browser runtime calls the Core crates; no local graph, identity, lifecycle, provenance, ACL, event, transaction or vector implementation exists in this repository |
| G2 | **Native/browser parity** | The browser behaves like the native path | The parity gate runs the same scenarios with the same fixtures on both sides and compares them check by check |
| G3 | **Real browser execution** | The capability actually runs | A browser executed the scenario. A compile result is not evidence |
| G4 | **Durable state** | A committed revision survives | The state is read back after a page reload and after an abrupt page termination |
| G5 | **Transaction atomicity** | A partial group leaves no partial write | The rolled back group leaves neither a row nor an advanced event sequence |
| G6 | **Authority** | The ACL and provenance contract holds | The authorized principal sees the graph, the unauthorized principal sees nothing, and the provenance survives the round trip |
| G7 | **Vector and events** | Search and event ordering hold | The vector query returns the stored projections and the events replay in order |
| G8 | **Agent orchestration** | The agent harness runs over the shared store | The harness runs a workflow, attenuates the child capabilities and resumes from a checkpoint |
| G9 | **Concurrency preserved** | The native guarantees are intact | No shared trait lost a `Send` or `Sync` bound. The `!Send` JavaScript work is behind one local task |
| G10 | **No domain drift** | The browser cannot diverge silently | Every new browser capability has a matching native case in the parity gate |

# Frozen acceptance set for the first slice

The first slice is the browser workbench runtime. Its acceptance set is
frozen here before the implementation. Later tests may be added only for a
reproduced regression or an approved contract change, and the reason has to be
recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| S1 | `node scripts/proof_e2e.mjs --browser chromium` | browser | the page loads the wasm module, binds the database, runs the workflow workload and reads the server version, and every step reports `pass` |
| S2 | `node scripts/proof_e2e.mjs --browser firefox` | browser | the same sequence passes in Firefox |
| S3 | `cargo test --manifest-path crates/kogwistar-wasm-audit/Cargo.toml --test native_parity` | native | every shared scenario passes against a real PGlite server |
| S4 | `node crates/kogwistar-wasm-audit/browser/audit_e2e.mjs` | browser | the browser runs every shared scenario and the report agrees with the native report check by check |
| S5 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the workbench runtime compiles for the browser target |
| S6 | `cargo clippy --manifest-path crates/kogwistar-wasm-audit/Cargo.toml --all-targets --locked -- -D warnings` | native | the gate has no lint findings |

A skipped or unrun case is not a pass.

# Progress

| Slice | Frozen count | Passed | Failed | Unrun | State |
|-------|---------------|--------|--------|-------|-------|
| First slice | 6 | 6 | 0 | 0 | PASS |

**First slice result.** 6 of 6 frozen cases pass.

- S1 PASS: the browser proof passes in Chromium. The page loads the wasm
  module, binds the PGlite database, runs the shared workflow workload and
  reads the server version, and every step reports `pass`.
- S2 PASS: the same sequence passes in Firefox.
- S3 PASS: the native parity gate passes 45 of 45 shared scenario checks
  against a real PGlite server.
- S4 PASS: the browser runs the same 45 shared scenario checks and the report
  agrees with the native report check by check. The committed node and event
  survive a page reload and an abrupt page termination.
- S5 PASS: the workbench runtime compiles for `wasm32-unknown-unknown`.
- S6 PASS: the gate has no clippy findings, and both crates are formatted.

The PGlite package is installed from npm rather than vendored into git. The
previous product repository carried 329 vendored PGlite files; this repository
serves the same package from `node_modules`.

# What this goal does not claim

- It does not claim a browser-hosted MCP server. The browser cannot listen on
  a TCP socket; the transport decision is Phase 4 in the ADR pack.
- It does not claim a WASI runtime. WASI is compile-checked separately and is
  never inferred from the browser.
- It does not claim the workbench renderer, the viewport planner or the
  worker cache. Those are Phase 2 and Phase 3.
- It does not claim the native-only capabilities: the Postgres store, the
  Chroma store in its current trait shape, the axum API and the CPython
  bridge.

# Next slice, when the first slice closes

Phase 2 of the ADR pack: the browser data runtime. Its acceptance set has to
be frozen here before the implementation, with the same discipline: the exact
selectors, the target, the baseline, and an explicit unrun count.
