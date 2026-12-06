KOGWISTAR WASM WORKBENCH
# Architecture Decision Record Pack
Browser-hosted workbench runtime · WebAssembly · PGlite · native/browser parity

Proposed baseline · 6 December 2026

# How to use this pack

This pack is the separately linked requirement for the browser layer. It is
handed to an implementation worker. It distinguishes facts that were measured
from proposed architecture. It is not permission to invent Core semantics: the
worker must read the actual Core contracts before implementing a mutation path.

The measured facts come from the compatibility audit in
`kogwistar-llm-wiki`, `doc/wasm_runtime_compatibility_audit.md`, and from the
core browser-readiness checklist in `kogwistar`,
`docs/wasm_browser_readiness_checklist.md`.

# Decision summary

One browser workbench runtime, written in Rust, compiled to WebAssembly, that
reuses the Kogwistar Core graph and store contracts unchanged.

Keep every domain semantic in Kogwistar Core: graph identity, lifecycle,
provenance, ACL, events, transactions and vector search.

Carry the shared contracts into the browser through a single platform
boundary: the PGlite transport. The `!Send` JavaScript promise work stays
behind a local task, so the shared `Send + Sync` contracts are unchanged.

Prove every browser claim against the same native run. The parity gate runs
the same Rust functions with the same golden fixtures on both sides.

Do not claim a browser capability from a compile result. A capability is
proven only when a real browser executed it.

# Measured compatibility

| Area | Measured state | ADR consequence |
|------|----------------|------------------|
| Core domain crates | `contracts`, `runtime`, `store`, `store-memory`, `store-sql`, `store-pglite`, `engine`, `agent` compile for `wasm32-unknown-unknown` and `wasm32-wasip1` | The domain layer is shared, not rewritten |
| Parity evidence | 45 of 45 shared scenario checks pass in Chromium and Firefox and agree with the native run check by check | The shared layer is semantically equivalent, not merely compatible |
| `PgliteStore` write path | The store creates a pgvector-free schema but its trait upsert inlined a pgvector cast | Fixed in the core: the trait upsert now uses the shared statement builder |
| Agent harness | `WorkflowRuntimeLike` had no production implementation | The core now ships `kogwistar-agent-pglite`, a production runtime over the shared transport |
| `Send` and `Sync` | Every store trait is `Send + Sync` with `impl Future + Send` | The browser keeps those bounds; the boundary is the transport, not the trait |
| `tokio` | The multi-thread runtime does not compile for wasm; `current_thread` does | The browser runtime is single-threaded by construction |
| `std::thread` | Compiles, panics at runtime | No OS threads in the browser layer |
| `reqwest` blocking | The module does not exist for wasm | The browser uses the fetch backend |
| `hostname` | Does not compile for wasm | Host identity is injected |
| `uuid` v4 | Needs the `js` feature for a browser randomness source | The browser feature is explicit |
| Chroma over HTTP | The browser fetch backend yields `!Send` futures against the `+ Send` store traits | Chroma stays native-only in the current trait shape |
| Native-only crates | postgres, graph, api, python, sqlite | They stay native; the browser uses PGlite |
| WASI | Compile-checked only; no WASI runtime was executed | WASI is reported separately and is never inferred from the browser |

# Illustration

```mermaid
flowchart TB
    subgraph browser["Browser tab or worker"]
        page["Workbench page<br/>HTML + JS shell"]
        adapter["Browser adapters<br/>PGlite transport, OTLP over fetch,<br/>injected config and identity"]
        wasm["Rust WASM workbench runtime<br/>kogwistar-wasm-workbench"]
        store["PGlite<br/>Postgres compiled to WebAssembly<br/>IndexedDB or OPFS"]
        page --> adapter --> wasm --> store
    end

    subgraph shared["Shared Rust, unchanged"]
        contracts["kogwistar-contracts<br/>identity, delegation, event contracts"]
        engine["kogwistar-engine<br/>event reducer, canonical embedding"]
        agent["kogwistar-agent<br/>harness, attenuation, hooks"]
        storetraits["kogwistar-store<br/>Send + Sync store traits"]
        sql["kogwistar-store-sql<br/>the single SQL contract"]
        wasm --> contracts
        wasm --> engine
        wasm --> agent
        wasm --> storetraits
        wasm --> sql
    end

    subgraph native["Native, unchanged"]
        pg["kogwistar-store-postgres"]
        chroma["kogwistar-store-chroma"]
        llm["kogwistar-llm-wiki<br/>product orchestration and MCP"]
        storetraits -.same traits.-> pg
        storetraits -.same traits.-> chroma
        llm --> contracts
    end

    subgraph parity["Parity gate"]
        audit["kogwistar-wasm-audit<br/>same scenarios, same fixtures"]
        audit --> shared
    end

    style shared fill:#e8f5e9,stroke:#2e7d32
    style native fill:#eceff1,stroke:#607d8b
    style browser fill:#fff8e1,stroke:#f9a825
    style parity fill:#e3f2fd,stroke:#1565c0
```

# ADR-WBW-001 -- One browser runtime, two transports, one semantics

**Status:** Proposed
**Decision scope:** Repository boundary, the browser platform boundary, and the
parity contract.

## Context

The Kogwistar workbench ADR pack in `kogwistar-llm-wiki` defines a browser
client and application contract for interactive graph exploration. Its Phase 2
and Phase 3 need a browser data runtime and a renderer.

The measured audit shows the graph, store and agent contracts already compile
for the browser and already behave identically to the native path. The
remaining work is therefore a **browser layer**, not a second graph
implementation.

The browser layer also has a different lifecycle from the product: static
hosting, no Python runtime, no container, a browser-capable CI runner and a
static release. Keeping it in the product repository would make the product's
release pipeline carry a browser runtime it does not otherwise need.

## Decision

Build the browser workbench runtime in its own repository,
`kogwistar-wasm-workbench`, as a sibling of `kogwistar` and
`kogwistar-llm-wiki`.

1. **The repository owns only the browser layer.** The Rust/WASM workbench
   runtime, the browser page, the JavaScript platform adapters, the browser CI
   gate and the static release.
2. **The repository owns no domain semantics.** Graph identity, lifecycle,
   provenance, ACL, events, transactions and vector search stay in Core.
3. **The PGlite transport is the only platform boundary.** The shared
   `Send + Sync` store traits and the `impl Future + Send` signatures are
   unchanged. The browser transport keeps the `JsValue` handle in a thread
   local and moves the `!Send` promise work into a local task, so the shared
   contract only ever sees `Send` values.
4. **Native and browser are the same Rust.** The native socket transport and
   the browser wasm-bindgen transport both satisfy
   `kogwistar_store_pglite::transport::PgliteTransport`.
5. **Parity is a gate, not a claim.** `kogwistar-wasm-audit` runs the same
   scenarios with the same embedded golden fixtures on both sides and compares
   the reports check by check.

## Consequences

- The core and the product repositories do not gain a browser build of their
  own and their CI does not gain browser-runner cost.
- A change to a shared contract that breaks the browser fails the parity gate
  in this repository.
- The browser cannot serve TCP. A browser-hosted MCP endpoint needs a
  transport decision that is deliberately **not** taken in this pack; see
  Phase 4.

# ADR-WBW-002 -- The transport is the platform boundary

**Status:** Proposed
**Decision scope:** How a `!Send` platform reaches a `Send` shared contract.

## Context

Every Kogwistar store trait is `Send + Sync`, and every async method returns
`impl Future + Send`. That is the native concurrency guarantee. The browser
has no OS threads, and the JavaScript promise API is `!Send` because it holds
a `JsValue`.

Two designs were available. The first removes `Send` from the shared traits
so browser code can hold JavaScript handles directly. The second keeps the
shared traits unchanged and moves the `!Send` work behind a local task.

## Decision

Keep the shared traits unchanged. Use the second design.

- The browser transport is zero-sized. The `JsValue` database handle lives in
  a thread local, not in the transport, so the transport stays `Send + Sync`.
- The `!Send` promise await runs inside
  `wasm_bindgen_futures::spawn_local`.
- The `Send` future the shared contract sees awaits a `Send`
  `futures_channel::oneshot` receiver.

## Consequences

- No native guarantee is weakened. The native runtime keeps its threads, its
  pools and its concurrency.
- The browser runtime is single-threaded by construction. The `current_thread`
  Tokio runtime or `spawn_local` is the only executor.
- The `!Send` work is confined to one adapter. Every other crate keeps the
  shared contract verbatim.

# ADR-WBW-003 -- Parity is measured, not asserted

**Status:** Proposed
**Decision scope:** The evidence a browser capability requires.

## Context

A WASM build that compiles proves very little. The audit already showed one
case where a crate compiled for the browser and failed at runtime: the
`PgliteStore` trait upsert inlined a pgvector cast that the browser database
did not have. The same Rust passed natively because the native PGlite server
installs pgvector.

## Decision

1. Every scenario lives in one target-agnostic module and is called by both
   the native test and the browser export.
2. The shared golden fixtures are embedded with `include_str!`, so both sides
   consume byte-identical inputs.
3. The native run and the browser run are compared check by check: same
   scenario, same check name, same outcome, same count.
4. The statuses are independent. **Compiles**, **public API available**,
   **runtime tested in a browser**, **semantically equivalent to native** and
   **operationally reliable** are five different claims.
5. A skipped or unrun case is not a pass. `cargo test --no-run` is a compile
   check, not a runtime test.

## Consequences

- The gate catches the class of defect that compilation cannot: a platform
  capability the shared code silently assumed.
- Every new browser capability needs a matching native case, so the native
  contract stays the reference.

# ADR-WBW-004 -- The browser has no server, and that is a contract

**Status:** Proposed
**Decision scope:** What the browser layer may claim about serving.

## Context

The Kogwistar product exposes MCP over stdio and over HTTP. The browser can
neither listen on a TCP socket nor host a CPython process. A browser-hosted
MCP endpoint therefore needs a transport that the browser does not own.

## Decision

The browser layer does not claim an MCP server role in this pack. It provides:

- a browser-hosted **client** surface for a remote Kogwistar or LLM-Wiki
  endpoint, and
- a browser-local **agent and workbench** runtime over PGlite.

A browser-hosted MCP endpoint is deferred to Phase 4 and has to name its
transport before it is implemented: a Service Worker, a static-hosting proxy,
or the browser acting only as the client.

## Consequences

- The Phase 1 slice is honest about what it is.
- The MCP transport decision is made once, with evidence, instead of being
  implied by a demo.

# ADR-WBW-005 -- The browser layer is an MCP client

**Status:** Accepted
**Decision scope:** The browser's MCP transport role.

## Context

The Kogwistar product exposes MCP over stdio and HTTP. A browser cannot listen
on a TCP socket, run the CPython MCP host or expose a Service Worker as a
general MCP endpoint.

## Decision

The browser layer does not host an MCP server. It is an MCP client for a
remote Kogwistar or LLM-Wiki endpoint, while its local agent and workbench
runtime use the shared PGlite store directly. A future hosted MCP endpoint
must name a browser-reachable transport outside this repository.

## Consequences

- The local browser path does not pretend that MCP is its graph authority.
- Remote MCP remains a product integration rather than a browser server
  responsibility.

# ADR-WBW-006 -- HTMX SSE is backed by the application worker

**Status:** Accepted
**Decision scope:** The browser event-stream transport.

## Context

The official HTMX SSE extension creates its stream through the public
`htmx.createEventSource` hook. A Service Worker cannot create the dedicated
Worker that owns WASM and PGlite, and the SSE extension 2.2.2 calls the htmx 2
`api.swap` contract that htmx 1.9.12 does not expose.

## Decision

The page installs a synthetic EventSource through `htmx.createEventSource`
before the SSE extension loads. The synthetic source exchanges explicit
subscription, open, event, error and unsubscribe messages directly with the
application Worker. The Service Worker is not part of the stream path.

The browser harness uses htmx 2.0.8 with the official SSE extension 2.2.2.
The adapter carries transport messages only; graph, agent, conversation and
memory semantics remain in the shared Rust and Core contracts.

## Consequences

- The stream uses the same Worker-owned runtime and database as ordinary HTMX
  fragment requests.
- Browser cleanup releases the worker subscription without opening a native
  HTTP EventSource connection.
- A consuming application must use the htmx 2 SSE extension contract.

# ADR-WBW-007 -- One writer fences each namespace

**Status:** Accepted
**Decision scope:** Browser synchronization and write ownership.

## Context

Core event sequences are namespace-local and monotonic. A browser PGlite
projection can replay those events, but a shared namespace cannot safely have
an independent server writer and an independent browser writer. A lost tab or
stale worker can also continue using an old authority after ownership has
moved.

## Decision

Each namespace has one effect owner and at most one active writer lease. The
lease carries a monotonically increasing epoch, and the effect owner fences
the previous epoch before granting a new writer. Browsers without that lease
are projection-only consumers.

Consumers advance a durable namespace-local cursor. A gap stops progress, a
replay is idempotent recovery, and the event append, projection update and
cursor advance share the local Core transaction. Browser storage durability
is reported separately from SQL transaction atomicity.

The wire details and failure cases are defined in
`doc/browser_sync_protocol.md`.

## Consequences

- Two browser tabs cannot silently become concurrent writers.
- A stale worker is rejected by epoch instead of relying on tab liveness.
- The browser cannot mint broader authority; the effect owner derives the
  `DelegationAuthorityV1` from the parent authority.
- The protocol still requires native and browser execution tests before it is
  a runtime capability claim.

# ADR-WBW-008 -- The browser derives authority, it does not mint it

**Status:** Accepted
**Decision scope:** Browser delegation and graph-write authority.

## Context

The workbench mutation path previously accepted a caller-supplied principal
identifier. That identifies the author of a write but does not prove that the
browser may perform the write. The Core already owns the versioned
`DelegationAuthorityV1` and non-expansion attenuation contract.

## Decision

The effect owner supplies a parent authority. The browser derives an
equal-or-narrower child through the shared Core contract and never chooses a
broader capability set. The graph mutation path requires the shared
`workflow.run.write` capability before it opens a store, derives the persisted
principal from the child's `delegated_by`, and rejects a caller-supplied
`principal_id`.

The browser export is a platform adapter over the same Core contract. It does
not contain a JavaScript authority model.

## Consequences

- A caller cannot spoof the mutation principal by changing a JSON field.
- An unauthorized browser mutation fails before any store call.
- The parent authority remains the effect owner's responsibility; the browser
  only attenuates it.
- Browser and native paths consume the same delegation semantics.

# Phases

## Phase 1 -- The browser workbench runtime (first slice)

1. Move the browser workbench module out of the product repository into this
   repository.
2. Keep the shared Core semantics: the workflow workload, the graph read, the
   vector query and the transaction boundary all come from Core.
3. Serve PGlite from the node install instead of vendoring the package into
   git.
4. Prove the slice in a real browser: load the module, bind the database, run
   the workflow workload, read the server version.
5. Keep the native/browser parity gate green.

**Exit gate:** the browser proof passes in a real browser and the parity gate
reports the native and the browser runs agreeing on every shared check.

## Phase 2 -- The browser data runtime

1. Implement the viewport planner and the region keys.
2. Implement the worker-owned cache and the in-flight request deduplication.
3. Implement cancellation, priority and prefetch.
4. Implement the event watermark and the gap recovery.
5. Implement the cache budget and the eviction metrics.

**Exit gate:** drag and pan is not blocked by a slow query, and the cache is
bounded.

## Phase 3 -- The renderer

1. Implement the camera and the selection.
2. Implement the level-of-detail aggregation and the hyperedge hub rendering.
3. Implement the stable positioning and the local layout.
4. Implement the WebGL baseline and profile before WebGPU.
5. Implement the accessible entity list and the inspector.

**Exit gate:** the performance benchmark passes on the representative target
hardware and the dense graph fixtures.

## Phase 4 -- Capabilities and the MCP transport decision

1. Add the lexical and semantic search lanes.
2. Add the generation identifiers, the cancellation and the context
   fingerprints.
3. Decide the browser MCP transport with evidence.
4. Add the direct CR operations over the shared Core authority.
5. Add the LLM-Wiki proposal, validate and confirm path over the same
   authority.

**Exit gate:** the direct and the assisted mutation share the Core authority
and the same conformance tests.

# Required test graph fixtures

- sparse graph with millions of nodes
- dense cluster with high-degree hubs
- multi-participant hyperedges
- edge-to-edge relationships
- tombstone-heavy history
- redirect chains and cycles, following the Core-defined behaviour
- split and merge lineage
- ACL-separated workspaces and namespaces
- concurrent updates while paging
- high-churn event stream with intentional gaps
- large payloads and large evidence and provenance arrays

# Required performance dimensions

- total graph population
- visible entities
- degree distribution
- hyperedge participant count
- page size and bytes
- network latency and jitter
- event rate
- cache memory ceiling
- zoom level and label density
- LLM latency and cancellation frequency

# Implementation worker rules

Read the actual Core contracts before coding a mutation path.

Do not re-implement graph, identity, lifecycle, provenance, ACL, event,
transaction or vector semantics in this repository.

Do not remove a `Send` or `Sync` bound from a shared trait to make a browser
build compile.

Do not put graph-scale CPU work on the browser main thread.

Do not treat the browser output as committed graph state.

Do not treat a redirect as an identity rewrite.

Do not treat a tombstone as a physical deletion.

Do not flatten hyperedges.

Do not assume WebGPU is available.

Do not claim scalability from small response payloads; measure the backend
work.

Do not report a browser capability from a compile result.

# Repository references reviewed

Kogwistar Core README: https://github.com/humblemat810/kogwistar/blob/main/README.md

Core PGlite proof: https://github.com/humblemat810/kogwistar/blob/main/docs/wasm_pglite_poc.md

Core browser readiness checklist:
https://github.com/humblemat810/kogwistar/blob/main/docs/wasm_browser_readiness_checklist.md

WASM compatibility audit:
https://github.com/humblemat810/kogwistar-llm-wiki/blob/main/doc/wasm_runtime_compatibility_audit.md

LLM-Wiki workbench ADR pack:
https://github.com/humblemat810/kogwistar-llm-wiki/blob/main/doc/Kogwistar_Workbench_ADR_Pack.md

LLM-Wiki MCP and agent gateway:
https://github.com/humblemat810/kogwistar-llm-wiki/blob/main/doc/adr_agent_gateway_and_otel.md

Kogwistar agent runtime:
https://github.com/humblemat810/kogwistar/tree/main/rust/crates/kogwistar-agent-pglite
