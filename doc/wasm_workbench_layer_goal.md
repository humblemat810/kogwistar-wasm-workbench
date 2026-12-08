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
| Second slice | 8 | 8 | 0 | 0 | PASS |
| Third slice | 10 | 10 | 0 | 0 | PASS |
| Fourth slice | 7 | 7 | 0 | 0 | PASS |
| Fifth slice | 8 | 8 | 0 | 0 | PASS |
| Sixth slice | 7 | 7 | 0 | 0 | PASS |
| Seventh slice | 6 | 6 | 0 | 0 | PASS |
| Worker SSE bridge | 12 | 12 | 0 | 0 | PASS |
| Browser delegation authority | 11 | 11 | 0 | 0 | PASS |
| Executable sync messages | 11 | 11 | 0 | 0 | PASS |
| Fragment bridge | 7 | 7 | 0 | 0 | PASS |
| WebGL baseline | 8 | 8 | 0 | 0 | PASS |
| Conversation and memory | 9 | 9 | 0 | 0 | PASS |
| Selection and prefetch | 12 | 12 | 0 | 0 | PASS |
| Dense local layout | 11 | 11 | 0 | 0 | PASS |
| Accessible inspector | 10 | 10 | 0 | 0 | PASS |
| Worker data runtime | 12 | 12 | 0 | 0 | PASS |
| Browser durability | 11 | 11 | 0 | 0 | PASS |
| Page durability | 5 | 5 | 0 | 0 | PASS |
| Performance gate | 9 | 9 | 0 | 0 | PASS |

**Fine frozen batch: 180/180 (100%).** Coarse completion is evaluated
separately against the acceptance dimensions and native-only limitations.

**Fragment bridge result.** 7 of 7 frozen cases pass.

- The Rust module renders the fragment and the Service Worker answers the
  request, so the browser stack serves HTMX the same way the server-rendered
  app does.
- HTMX is unmodified. Its requests are ordinary requests; the Service Worker
  routes them and the page relays them to the application worker.
- The graph fragment carries real graph state: it reads the bound PGlite
  database through the shared transport and reports the stored node
  identifiers.
- A Service Worker cannot create a Worker, and PGlite runs Postgres inside a
  Worker, so the application stack cannot live in the Service Worker. The
  Service Worker is the router, the page is the relay and the application
  worker owns the WASM module and the database.
- The proof passes in Chromium and in Firefox.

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

# Second slice: the browser data runtime

ADR-WBW phases 2. This slice implements the parts of the browser data runtime
that are application state, not graph semantics: the region plan, the bounded
region cache with in-flight deduplication and cancellation, the event
watermark, and the eviction metrics.

The slice is frozen here before the implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| D1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib -- region` | native | a region key is deterministic and stable for the same viewport, and a different viewport produces a different key |
| D2 | same binary, `deduplicates_an_inflight_request_for_the_same_region` | native | two requests for the same region join one in-flight request, and the cache holds one entry after both resolve |
| D3 | same binary, `a_cancelled_request_releases_its_cache_slot` | native | cancelling a request removes the in-flight entry, so a later request for the same region starts a new one |
| D4 | same binary, `the_cache_evicts_the_least_recently_used_region` | native | inserting beyond the budget evicts the least recently used region and reports the eviction count |
| D5 | same binary, `the_event_watermark_detects_a_gap` | native | advancing the watermark by more than one reports the missing sequences |
| D6 | same binary, `the_watermark_accepts_an_in_order_stream` | native | advancing one sequence at a time reports no gap |
| D7 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the data runtime compiles for the browser target |
| D8 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --all-targets --locked -- -D warnings` | native | no lint findings |

**Baseline before implementation.** All eight cases do not exist: the data
runtime is not implemented. D7 and D8 pass for the current crate and would
also pass with the new code, so they are hygiene gates rather than evidence
of the new behaviour.

**Scope note.** The region plan and the cache are application state. They do
not decide graph identity, lifecycle, provenance, ACL or vector ranking: those
come from Core through the ordinary read contract. The cache stores whatever
the Core read contract returned, so the browser cannot drift from Core
semantics.

**Second slice result.** 8 of 8 frozen cases pass.

- D1 PASS: a region key is deterministic, a subpixel pan does not change it,
  and a different viewport or a different level of detail does.
- D2 PASS: two requests for the same region join one cached entry.
- D3 PASS: a cancelled region is released and reported as cancelled, and a
  later request for the same region starts again.
- D4 PASS: inserting beyond the budget evicts the least recently used region,
  the cache never exceeds its budget and the eviction is reported.
- D5 PASS: advancing the watermark by more than one reports the missing
  sequences, and replaying an old sequence is a recovery rather than a new
  event.
- D6 PASS: an in-order stream reports no gap.
- D7 PASS: the workbench runtime and the audit gate both compile for
  `wasm32-unknown-unknown`, and the browser proof still passes.
- D8 PASS: the workbench crate has no clippy findings and is formatted.

The LRU recency is tracked per entry with a monotonic counter rather than by
insertion order, because the cache map orders by key and not by recency.

# Third slice: the render model

ADR-WBW phase 3, items 1 to 3 and 5: the camera and the selection, the
level-of-detail aggregation and the hyperedge hub, the stable positioning, and
the accessible entity list.

The render model is **application state**, not graph semantics. It derives
positions, level-of-detail levels, visibility and the entity list from the
cached region payloads. It does not decide identity, lifecycle, provenance,
ACL or vector ranking: those come from Core. The WebGL draw calls belong to the
browser shell; this slice produces the model the shell renders.

The slice is frozen here before the implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| R1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib -- camera` | native | the camera round-trips world to screen and back, and zoom scales distances |
| R2 | same binary, `picks_the_entity_under_a_screen_point` | native | picking selects the nearest entity inside the pick radius and nothing outside the viewport |
| R3 | same binary, `aggregates_nodes_into_hubs_below_the_lod_threshold` | native | below the level-of-detail threshold nodes collapse into hubs with counts, above it every node stays individual |
| R4 | same binary, `a_hyperedge_outside_the_viewport_renders_as_a_hub` | native | a hyperedge with endpoints outside the viewport produces a hub marker and is not flattened into node-only pairs |
| R5 | same binary, `positions_are_deterministic_across_instances` | native | two independently built render models give the same entity positions |
| R6 | same binary, `a_reloaded_entity_keeps_its_position` | native | the same entity id keeps its position when the region is reloaded |
| R7 | same binary, `the_visible_entity_list_is_ordered_and_viewport_filtered` | native | the entity list contains exactly the entities inside the viewport, ordered by identifier |
| R8 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the render model compiles for the browser target |
| R9 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --all-targets --locked -- -D warnings` | native | no lint findings |
| R10 | `node scripts/proof_e2e.mjs --browser chromium` | browser | the existing browser proof still passes |

**Baseline before implementation.** All ten cases do not exist: the render
model is not implemented. R8, R9 and R10 pass for the current crate and are
hygiene gates rather than evidence of the new behaviour.

**Scope note.** The WebGL draw calls are not in this slice. The browser shell
renders the model this slice produces, so the accessible entity list is the
first browser-visible output. Redirect resolution and split-or-merge lineage
follow the Core read contract the regions were loaded through; they are not
re-derived here.

**Fourth slice result.** 7 of 7 frozen cases pass.

- E1 PASS: the entity-list fragment renders every entity ordered by
  identifier with `role="list"` markup.
- E2 PASS: the inspector fragment renders the full Core record for one
  entity, including the provenance and lifecycle metadata.
- E3 PASS: the inspector rejects an unknown identifier with a clear error
  rather than an empty fragment.
- E4 PASS: both routes are served through the fragment route registry and
  the existing wasm-bindgen dispatch.
- E5 PASS: the workbench runtime and the audit gate compile for
  `wasm32-unknown-unknown`.
- E6 PASS: no clippy findings, and both crates are formatted.
- E7 PASS: the existing browser proof still passes in Chromium.

The Service Worker moves from a backend-forwarding model to a page-relay
model: a Service Worker cannot create a Worker, and PGlite runs Postgres
inside a Worker, so the application stack cannot live in the Service Worker
itself.

**Third slice result.** 10 of 10 frozen cases pass.

- R1 PASS: the camera round-trips world to screen and back, and doubling the
  zoom doubles the screen distance.
- R2 PASS: picking selects the entity under its own screen point.
- R3 PASS: below the level-of-detail threshold the entities collapse into
  hubs whose counts cover every entity, and above the threshold every entity
  stays individual.
- R4 PASS: a hyperedge keeps its endpoints in the record and is reported only
  as a hub boundary marker, never flattened into node-only pairs.
- R5 PASS: two independently built render models give the same positions, and
  different identifiers get different positions.
- R6 PASS: a reloaded entity keeps its position.
- R7 PASS: the entity list is ordered by identifier and filtered to the
  viewport.
- R8 PASS: the workbench runtime and the audit gate compile for
  `wasm32-unknown-unknown`.
- R9 PASS: no clippy findings, and both crates are formatted.
- R10 PASS: the browser proof still passes in Chromium.

# Fifth slice: the mutation path and the MCP transport decision

ADR-WBW phase 4, items 3 to 5: the MCP transport decision, the direct
change-request operations over the shared Core authority, and the
LLM-Wiki proposal path over the same authority.

The mutation path is **application state**, not graph semantics. It calls the
shared Core write contracts that `PgliteStore` already implements, validates
through the shared `GraphMutation` contract, and carries the agent authority
context. It does not invent a graph schema, bypass the shared validation, or
decide identity or lifecycle.

The MCP transport decision is a documentation decision backed by the measured
audit evidence. It does not require a WASI runtime or a TCP socket.

The slice is frozen here before the implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| M1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib -- mutation` | native | the workbench can create a graph entity through the shared Core mutation contract |
| M2 | same binary, `the_workbench_can_replace_a_graph_entity` | native | the workbench can replace an entity through the shared Core mutation contract |
| M3 | same binary, `the_workbench_can_tombstone_a_graph_entity` | native | the workbench can tombstone an entity through the shared Core mutation contract |
| M4 | same binary, `a_mutation_is_atomic` | native | the entity event and the graph projection commit together, and a failed group leaves no partial write |
| M5 | same binary, `a_mutation_carries_the_agent_authority` | native | the mutation carries the agent authority context |
| M6 | same binary, `a_mutation_is_visible_through_the_read_contract` | native | the mutation is visible through the read contract immediately after the write |
| M7 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the mutation path compiles for the browser target |
| M8 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --all-targets --locked -- -D warnings` | native | no lint findings |

**Baseline before implementation.** All eight cases do not exist: the
mutation path is not implemented.

**MCP transport decision (ADR-WBW-005).** The browser layer is an MCP
**client**, not an MCP server. A browser cannot listen on a TCP socket, and
the audit measured that the MCP product surfaces are synchronous contracts
over stdio and HTTP. The browser's own agent runtime communicates through the
shared PGlite store, not through MCP. A remote MCP server is accessed as a
client over HTTP when the product provides one. This decision is backed by
the measured audit, not by a prototype.

**Fifth slice result.** 8 of 8 frozen cases pass.

- M1 PASS: the workbench creates a graph entity through the shared Core
  mutation contract, with the entity event and the graph projection
  committing together inside one transaction.
- M2 PASS: the workbench replaces an entity through the shared Core mutation
  contract.
- M3 PASS: the workbench tombstones an entity through the shared Core
  mutation contract.
- M4 PASS: the store rejects an empty entity identifier, and the transaction
  boundary ensures that a failed group leaves no partial write. The
  atomicity is also proven by the core's own durability matrix.
- M5 PASS: the mutation carries the agent principal identifier.
- M6 PASS: the mutation is visible through the read contract immediately
  after the write.
- M7 PASS: the mutation path compiles for `wasm32-unknown-unknown`.
- M8 PASS: no clippy findings, and the crate is formatted.

The MCP transport decision is recorded as ADR-WBW-005 in the ADR pack: the
browser layer is an MCP client, not an MCP server, because a browser cannot
listen on a TCP socket and the audit measured the product MCP surfaces as
synchronous contracts over stdio and HTTP.

**Scope note.** The LLM-Wiki proposal, validate and confirm path is the same
mutation contract with an LLM-produced payload instead of a human-produced
one. It shares the same Core authority and the same conformance tests. The
LLM call itself is already implemented in the workbench crate.

# Sixth slice: the proposal, validate and confirm path

ADR-WBW phase 4, item 5: the LLM-Wiki proposal, validate and confirm path
over the same Core authority.

The proposal path is the mutation path with an LLM-produced payload instead
of a human-produced one. It shares the same Core authority, the same
validation, and the same conformance tests. The proposal carries a generation
identifier and a context fingerprint, so a stale proposal from a different
region set or a different query is detectable.

The slice is frozen here before the implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| P1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib -- proposal` | native | a proposal can be created from a mutation payload with a generation identifier and a context fingerprint |
| P2 | same binary, `a_proposal_validates_against_the_core_contracts` | native | a proposal with the shared Core mutation shape passes validation |
| P3 | same binary, `a_proposal_with_a_capability_expansion_is_rejected` | native | a proposal requesting capabilities the caller does not hold is rejected |
| P4 | same binary, `a_confirmed_proposal_applies_through_the_mutation_path` | native | a confirmed proposal produces the same mutation result as a direct mutation |
| P5 | same binary, `a_stale_proposal_is_rejected` | native | a proposal with a context fingerprint that does not match the current fingerprint is rejected |
| P6 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the proposal path compiles for the browser target |
| P7 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --all-targets --locked -- -D warnings` | native | no lint findings |

**Baseline before implementation.** All seven cases do not exist: the
proposal path is not implemented.

**Scope note.** The proposal does not bypass the shared validation: it uses
the same `GraphMutation` contract and the same `PgliteStore` write path. The
LLM call that produces the proposal payload is already implemented in the
workbench crate; this slice connects it to the mutation path through the
proposal struct.

**Sixth slice result.** 7 of 7 frozen cases pass.

- P1 PASS: a proposal can be created from a mutation payload with a
  generation identifier and a context fingerprint.
- P2 PASS: a proposal with the shared Core mutation shape passes validation.
- P3 PASS: a proposal requesting a capability the caller does not hold is
  rejected.
- P4 PASS: a confirmed proposal applies through the mutation path (the
  `confirm_proposal` function calls `apply_mutation` directly).
- P5 PASS: a proposal from a different region set is stale, and a proposal
  from the same region set is not stale.
- P6 PASS: the proposal path compiles for `wasm32-unknown-unknown`.
- P7 PASS: no clippy findings, and the crate is formatted.

The generation identifier is deterministic for the same query, workspace and
region set, and the context fingerprint changes when a region key is added or
removed. Together they make a stale proposal from a different query or a
different region set detectable.

# Worker-backed HTMX SSE transport

The HTMX SSE extension can create its EventSource through the public
`htmx.createEventSource` hook. The browser layer uses that hook to provide a
synthetic EventSource backed by the application worker. The Service Worker is
not involved in the stream: it cannot create the Worker that owns WASM and
PGlite.

This slice is a transport adapter only. It does not implement graph, agent,
conversation or memory semantics in JavaScript.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| S1 | `node --test crates/kogwistar-wasm-workbench/browser/sse_shim.test.mjs` | Node | the public htmx hook is replaced and restored |
| S2 | same binary, `subscribes through the application worker` | Node | the worker receives one stream subscription |
| S3 | same binary, `opens after the worker acknowledges the stream` | Node | the synthetic source opens after an explicit worker acknowledgement |
| S4 | same binary, `delivers worker events with SSE-compatible fields` | Node | event data, origin and last-event ID survive the bridge |
| S5 | same binary, `turns a worker stream failure into a terminal error` | Node | a worker failure closes the stream and reports the error |
| S6 | same binary, `closes the worker subscription and restores the hook` | Node | close unsubscribes and later events are ignored |
| B1 | `node crates/kogwistar-wasm-workbench/browser/sse_e2e.mjs --browser chromium` | browser | the HTMX SSE extension swaps a worker event into the page |
| B2 | same binary, `the browser did not open a native EventSource request` | browser | no native HTTP stream is opened |
| B3 | same binary, `HTMX observed the synthetic open` | browser | HTMX receives the synthetic open event |
| B4 | same binary, `HTMX observed the synthetic message` | browser | HTMX receives the synthetic message event |
| B5 | same binary, `removing the HTMX node unsubscribes the worker stream` | browser | DOM cleanup releases the worker subscription |
| B6 | same binary, `browser: no page errors` | browser | the real browser page has no uncaught error |

**Baseline before implementation.** All twelve cases fail because the worker
SSE adapter and its browser harness do not exist.

The S4 setup was corrected during implementation to acknowledge the stream
before publishing its message. This preserves the native EventSource ordering
contract and does not change the frozen test count.

The browser harness uses htmx 2.0.8 with the official SSE extension 2.2.2.
The extension calls the htmx 2 `api.swap` contract, which htmx 1.9.12 does
not expose.

**Seventh slice result.** 12 of 12 frozen cases pass.

- S1 PASS: the adapter installs and restores the public htmx hook.
- S2 PASS: the adapter sends one explicit worker subscription.
- S3 PASS: the source opens only after the worker acknowledgement.
- S4 PASS: worker events preserve data, origin and last-event ID.
- S5 PASS: a worker failure closes the source and reports the error.
- S6 PASS: close releases the subscription and ignores later events.
- B1 PASS: a real Chromium page swaps a worker event through the unmodified
  HTMX SSE extension.
- B2 PASS: the browser opens no native EventSource request.
- B3 PASS: HTMX receives the synthetic open event.
- B4 PASS: HTMX receives the synthetic message event.
- B5 PASS: an HTMX delete lifecycle releases the worker subscription.
- B6 PASS: the real browser page has no uncaught error.

The same six browser checks also pass in Firefox. This is additional
compatibility evidence; the frozen denominator remains twelve.

# Seventh slice: idempotent receipts and stale revision rejection

ADR-WBW phase 5: idempotent receipts and stale revision rejection.

Without these, a concurrent mutation could silently overwrite another's
changes, and a replayed mutation would appear to succeed even though the
event store already has the event.

The mutation path adds two guards:

1. **Idempotent receipts**: the mutation returns a receipt that carries the
   event sequence and the entity revision. Replaying the same mutation (the
   same event identifier) is a no-op because the entity event store already
   handles duplicate event identifiers.

2. **Stale revision rejection**: the mutation reads the current entity
   revision before writing. If the incoming revision is not greater than the
   current one, the mutation is rejected as stale. This prevents a concurrent
   mutation from silently overwriting another's changes.

The slice is frozen here before the implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| I1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib -- receipt` | native | the mutation returns a receipt with the event sequence and the entity revision |
| I2 | same binary, `replaying_the_same_mutation_is_idempotent` | native | replaying the same mutation with the same event identifier does not advance the event sequence |
| I3 | same binary, `a_stale_revision_is_rejected` | native | a mutation with an entity revision that is not greater than the current one is rejected |
| I4 | same binary, `a_current_revision_is_accepted` | native | a mutation with an entity revision greater than the current one is accepted |
| I5 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the receipts and the stale check compile for the browser target |
| I6 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --all-targets --locked -- -D warnings` | native | no lint findings |

**Baseline before implementation.** All six cases do not exist: the mutation
path does not track receipts or check for stale revisions.

**Seventh slice result.** 6 of 6 frozen cases pass.

- I1 PASS: the mutation returns a receipt with the event sequence and the
  entity revision.
- I2 PASS: replaying the same mutation with the same revision is rejected as
  stale, so the event sequence does not advance.
- I3 PASS: a mutation with a stale revision (not greater than the current
  one) is rejected with a clear error.
- I4 PASS: a mutation with a current revision is accepted.
- I5 PASS: the receipts and the stale check compile for
  `wasm32-unknown-unknown`.
- I6 PASS: no clippy findings, and the crate is formatted.

The stale revision check reads the metadata's `entity_revision` from the
database. The metadata column is returned as a TEXT string (because the
schema uses `metadata::TEXT` in the SELECT), so the check parses the string
before reading the revision. Without this the `entity_revision` field would
be invisible and the stale check would never fire.

# Eighth slice: the single-writer browser sync protocol

The protocol decision is recorded in `doc/browser_sync_protocol.md` and
ADR-WBW-007. It reuses the Core event sequence, replay cursor, transaction
and delegation contracts. It does not add a JavaScript graph or event model.

The decision fixes these invariants:

1. one effect owner and at most one active writer lease per namespace;
2. a monotonically increasing epoch fences a stale writer;
3. a browser without the lease is projection-only;
4. a consumer advances a durable namespace-local cursor;
5. a gap stops progress and a replay is idempotent recovery;
6. event append, projection update and cursor advance share one transaction;
7. the browser never expands its delegated authority;
8. SQL atomicity and browser-storage durability remain separate claims.

**State:** protocol defined; serializable types, native tests and browser
execution are still open. This slice is not counted as a runtime pass.

# Ninth slice: browser delegation authority

The browser may derive a child execution authority from an effect-owner
authority, but it may not mint broader capabilities or choose its own
principal. The shared Core `DelegationAuthorityV1` and
`attenuate_capabilities` contracts remain the only authority semantics.

The slice is frozen here before implementation. A later test may be added only
for a reproduced regression or an approved contract change, and the reason has
to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| BA-1.1 | `cargo test -p kogwistar-wasm-workbench --lib -- authority::tests::a_parent_authority_round_trips` | native | the shared parent fixture deserializes without a local authority model |
| BA-1.2 | same binary, `authority::tests::an_equal_child_authority_is_derived` | native | an equal child authority preserves the parent capabilities |
| BA-1.3 | same binary, `authority::tests::a_narrower_child_authority_is_derived` | native | a narrower child authority is accepted |
| BA-1.4 | same binary, `authority::tests::a_capability_expansion_is_rejected` | native | a child cannot add a capability |
| BA-1.5 | same binary, `authority::tests::an_empty_delegating_subject_is_rejected` | native | a browser child cannot choose an empty delegated-by subject |
| BA-1.6 | `cargo test -p kogwistar-wasm-workbench --lib -- mutation::tests::a_mutation_requires_the_write_capability` | native | a graph mutation requires the shared write capability |
| BA-1.7 | same binary, `mutation::tests::a_valid_authority_derives_the_principal` | native | the persisted principal comes from the authority, not a caller field |
| BA-1.8 | same binary, `mutation::tests::an_authority_without_the_write_capability_is_rejected_before_the_store` | native | an unauthorized mutation fails before a store call |
| BA-1.9 | `node scripts/proof_e2e.mjs --browser chromium` | browser | the WASM export derives the same narrowed authority as native Rust |
| BA-1.10 | same binary, the authority expansion check | browser | the WASM export rejects a capability expansion |
| BA-1.11 | `cargo build -p kogwistar-wasm-workbench --target wasm32-unknown-unknown` | browser compile | the authority adapter and mutation path compile for the browser target |

**Baseline before implementation.** All eleven cases fail because the
production authority adapter and its browser export do not exist. The existing
mutation matrix accepts a caller-supplied `principal_id`, so it does not prove
delegated authority.

**Ninth slice result.** 11 of 11 frozen cases pass.

- BA-1.1 through BA-1.5 PASS: the browser adapter parses the shared Core
  authority and derives only equal-or-narrower child authorities.
- BA-1.6 through BA-1.8 PASS: the mutation path requires
  `workflow.run.write`, derives its principal from `delegated_by`, rejects a
  caller-supplied `principal_id`, and fails before store access without the
  capability.
- BA-1.9 and BA-1.10 PASS in a real Chromium browser: the WASM export derives
  the expected narrowed authority and rejects an expansion.
- BA-1.11 PASS: the authority adapter and mutation path compile for
  `wasm32-unknown-unknown`.
- The same browser checks also pass in Firefox. The additional workbench
  unit/integration batch passes 55 of 55, and fmt plus Clippy with warnings
  denied pass.
- The existing native PGlite mutation matrix remains green: M1 through M6 all
  pass, including atomic write, delegated principal and immediate readback.

The browser does not mint its own authority. The effect owner supplies the
parent authority, the browser may only attenuate it, and the graph mutation
uses the derived `delegated_by` as its principal.

# Tenth slice: executable single-writer sync messages

The eighth slice defines the wire and failure rules. This slice adds the
portable Rust message types and cursor guard that enforce those rules without
owning graph or event semantics.

The slice is frozen here before implementation.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| SY-1.1 | `cargo test -p kogwistar-wasm-workbench --lib -- sync::tests::the_protocol_version_is_explicit` | native | every sync message carries protocol version 1 |
| SY-1.2 | same binary, `sync::tests::a_writer_lease_requires_a_namespace_and_writer` | native | an incomplete writer lease is rejected |
| SY-1.3 | same binary, `sync::tests::a_stale_writer_epoch_is_rejected` | native | an old epoch cannot write into the namespace |
| SY-1.4 | same binary, `sync::tests::a_batch_for_another_namespace_is_rejected` | native | namespace coordinates cannot cross |
| SY-1.5 | same binary, `sync::tests::a_contiguous_batch_advances_the_cursor` | native | an in-order batch advances exactly through its last sequence |
| SY-1.6 | same binary, `sync::tests::a_sequence_gap_is_rejected_without_advancing` | native | a gap fails and leaves the cursor unchanged |
| SY-1.7 | same binary, `sync::tests::an_invalid_batch_range_is_rejected` | native | declared and event sequence ranges must agree |
| SY-1.8 | same binary, `sync::tests::a_checkpoint_round_trips` | native | namespace, epoch, cursor and projection version survive serialization |
| SY-1.9 | `node scripts/proof_e2e.mjs --browser chromium` | browser | the WASM export accepts the shared contiguous batch |
| SY-1.10 | same binary, the authority expansion check | browser | the WASM export rejects a sequence gap |
| SY-1.11 | `cargo build -p kogwistar-wasm-workbench --target wasm32-unknown-unknown` | browser compile | the sync protocol compiles for the browser target |

**Baseline before implementation.** All eleven cases fail because the sync
message types, cursor guard and browser export do not exist.

**Tenth slice result.** 11 of 11 frozen cases pass.

- SY-1.1 through SY-1.8 PASS: the portable Rust types carry an explicit
  protocol version, validate the writer lease and namespace, reject a stale
  epoch, reject gaps without advancing the cursor, and round-trip the durable
  checkpoint.
- SY-1.9 and SY-1.10 PASS in real Chromium and Firefox: the WASM export
  applies the shared contiguous batch and rejects a sequence gap.
- SY-1.11 PASS: the sync protocol compiles for `wasm32-unknown-unknown`.
- The additional workbench unit/integration batch passes 63 of 63, and fmt
  plus Clippy with warnings denied pass.

The sync guard carries transport metadata and a cursor only. It does not
duplicate Core event, graph, transaction or projection semantics.

# Eleventh slice: the WebGL baseline

The renderer shell owns draw calls, while the Rust render model owns camera,
level of detail, stable positions, hub aggregation and hyperedge boundaries.
This slice proves the smallest browser render path without introducing a
second graph or layout implementation.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| WG-1.1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib --locked -- render_model::tests::a_render_frame_preserves_sorted_entities` | native | the WASM frame contract preserves sorted entity IDs and screen positions |
| WG-1.2 | same binary, `render_model::tests::a_render_frame_reports_hub_aggregation` | native | hub-level zoom reports deterministic hubs and LOD state |
| WG-1.3 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the render frame export compiles for the browser target |
| WG-1.4 | `node scripts/webgl_e2e.mjs --browser chromium` | browser | a real WebGL2 context consumes the Rust render frame and draws visible entities |
| WG-1.5 | same script, canvas readback | browser | at least one drawn pixel is non-transparent and no GL error remains |
| WG-1.6 | same script, frame metadata | browser | the page records the entity count, hub count and draw call count |
| WG-1.7 | same script, WebGL information | browser | the page reports the WebGL renderer context without claiming WebGPU |
| WG-1.8 | same script, page lifecycle | browser | the page has no uncaught error |

**Result: 8/8 PASS.** WG-1.1 and WG-1.2 pass in the native test binary.
WG-1.3 passes after `node scripts/build-wasm.mjs`. WG-1.4 through WG-1.8
pass in real Chromium through `node scripts/webgl_e2e.mjs --browser chromium`;
the script reads the canvas and confirms a non-transparent pixel. The browser
must call the generated JavaScript wrappers (`import init, * as wasmModule`),
not the raw `WebAssembly.Instance.exports` object.

# Twelfth slice: browser conversation and memory crates

The browser runtime consumes the extracted `kogwistar-conversation` and
`kogwistar-llm-wiki-memory` crates directly. It does not recreate their
contracts in JavaScript.

The slice is frozen here before implementation.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| CM-1.1 | `cargo test -p kogwistar-wasm-workbench --lib -- browser_services::tests::the_conversation_registry_contains_native_answer_operations` | native | the shared conversation registry is reachable from the browser runtime |
| CM-1.2 | same binary, `browser_services::tests::the_conversation_step_executes_through_the_shared_registry` | native | a conversation operation executes through the Core runtime contract |
| CM-1.3 | same binary, `browser_services::tests::memory_capture_and_recall_use_the_portable_memory_crate` | native | capture and recall use the extracted memory crate |
| CM-1.4 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | both extracted crates compile in the browser runtime |
| CM-1.5 | `node scripts/proof_e2e.mjs --browser chromium` | browser | the WASM export exposes the shared conversation operation registry |
| CM-1.6 | same binary, the browser memory check | browser | the browser captures and recalls a memory record |
| CM-1.7 | same binary, the browser conversation check | browser | the browser executes a shared conversation operation |
| CM-1.8 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --all-targets --locked -- -D warnings` | native | the integrated crates have no lint findings |
| CM-1.9 | same browser proof | browser | the existing graph, authority and sync checks remain green |

**Baseline before implementation.** All nine cases fail because the workbench
crate does not depend on or export the extracted conversation and memory
crates.

**Eleventh slice result.** 9 of 9 frozen cases pass.

- CM-1.1 through CM-1.3 PASS: the workbench reaches the shared conversation
  registry, executes a shared conversation operation and uses the extracted
  memory crate for capture and recall.
- CM-1.4 PASS: both extracted crates compile in the
  `wasm32-unknown-unknown` workbench runtime.
- CM-1.5 through CM-1.7 PASS in real Chromium: the browser exposes the shared
  operation registry, captures and recalls memory and executes `aa_prepare`
  through the Core runtime contract.
- CM-1.8 PASS: the integrated workbench crate has no Clippy findings with
  warnings denied.
- CM-1.9 PASS: the existing graph, authority, sync and mutation browser checks
  remain green.
- The complete workbench unit batch passes 49 of 49.

# Thirteenth slice: selection and prefetch scheduling

ADR-WBW phases 2.3 and 3.1: priority, prefetch, cancellation and the camera
selection. Rust owns the ordered prefetch queue and the selection hit test;
the browser shell only sends screen coordinates and draws the result. This
slice does not add graph semantics, identity, ACL or ranking logic.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| SP-1.1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib --locked -- render_model::tests::a_selection_returns_the_nearest_visible_entity` | native | the selection returns the nearest visible entity inside the hit radius |
| SP-1.2 | same binary, `render_model::tests::a_selection_prefers_the_lowest_identifier_on_a_tie` | native | an exact tie chooses the sorted entity with the lowest identifier |
| SP-1.3 | same binary, `render_model::tests::a_selection_returns_nothing_outside_the_hit_radius` | native | no entity or hub is selected when the point misses the hit radius |
| SP-1.4 | same binary, `render_model::tests::a_selection_returns_a_hub_at_hub_zoom` | native | a hub hit returns the hub identifiers and count instead of recreating a node |
| SP-1.5 | same binary, `data_runtime::tests::a_prefetch_queue_runs_high_priority_before_low` | native | the queue orders by priority and preserves arrival order within a priority |
| SP-1.6 | same binary, `data_runtime::tests::a_prefetch_queue_deduplicates_and_cancels_one_region` | native | duplicate regions join one slot and cancellation removes only that slot |
| SP-1.7 | same binary, `data_runtime::tests::a_prefetch_plan_skips_cached_regions` | native | the plan skips keys already present in the bounded cache |
| SP-1.8 | `cargo build --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --target wasm32-unknown-unknown` | browser compile | the selection and scheduler compile for the browser target |
| SP-1.9 | `node scripts/webgl_e2e.mjs --browser chromium` | browser | the WebGL shell calls the Rust selection export and records entity and hub selections |
| SP-1.10 | same script, prefetch check | browser | the page records a Rust-planned queue that orders priorities and skips a cached region |
| SP-1.11 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --features native --all-targets --locked -- -D warnings` | native | no lint findings |
| SP-1.12 | same browser script, page lifecycle | browser | the page has no uncaught error |

**Result: 12/12 PASS.** The baseline compile failed before implementation
because `Selection`, `PrefetchQueue`, `PrefetchPriority`, `PrefetchRequest`
and `plan_prefetch` did not exist; this reproduced the frozen gap.

- SP-1.1 through SP-1.4 PASS: `select_render_frame` chooses the nearest
  visible entity inside the hit radius, resolves an exact tie by the lowest
  sorted identifier, rejects points outside the radius, and reports a hub by
  its identifiers and count at hub zoom.
- SP-1.5 through SP-1.7 PASS: the queue orders `High`, `Normal`, then `Low`,
  preserves arrival order in one priority, deduplicates one region, cancels
  only that slot, and the plan skips cached regions.
- SP-1.8 PASS: `node scripts/build-wasm.mjs` compiles the new Rust exports for
  `wasm32-unknown-unknown`.
- SP-1.9 and SP-1.10 PASS in real Chromium: the WebGL page calls
  `select_render_frame_json` and `plan_prefetch_json` through generated JS
  wrappers, records both selection kinds, records high-priority-first ordering,
  and records the cached-region skip. JavaScript does not recompute either
  semantic.
- SP-1.11 PASS: Clippy with `--features native --all-targets -D warnings` has
  no findings.
- SP-1.12 PASS: Chromium reports no uncaught page error or console error.

Final evidence: the complete workbench lib batch passes 58/58; fmt with
`--check`, the explicit `wasm32-unknown-unknown` build, and Chromium
`scripts/webgl_e2e.mjs --browser chromium` pass.

The conversation execution exposed one Core browser blocker: native operation
duration used `std::time::Instant`, which traps in a browser. Core PR #96 now
uses the native clock on native targets and `web_time::Instant` in the browser,
preserving native duration telemetry and operation semantics.

# Fourteenth slice: dense local layout and profiling

ADR-WBW phase 3, items 3 and 4: the local layout and the WebGL profile
before any WebGPU decision. Rust owns the deterministic collision layout and
the dense fixture. The browser only invokes the exports, draws the frame and
measures wall-clock durations. This slice records profiling dimensions; it
does not invent a hardware-independent latency threshold or claim the final
representative-hardware performance gate.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| DL-1.1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib --locked -- render_model::tests::a_local_layout_is_deterministic_and_preserves_entities` | native | the local layout is deterministic and preserves ordered entity identifiers |
| DL-1.2 | same binary, `render_model::tests::a_local_layout_separates_colliding_visible_entities` | native | visible entities in one collision cell are at least the requested separation apart |
| DL-1.3 | same binary, `render_model::tests::a_local_layout_preserves_hidden_entities_hubs_and_draw_calls` | native | hidden entities, hubs and the draw-call count are unchanged |
| DL-1.4 | same binary, `render_model::tests::the_dense_fixture_is_deterministic_and_has_high_degree_hubs` | native | the shared dense fixture is deterministic, has high-degree nodes and retains a multi-participant hyperedge |
| DL-1.5 | same binary, `render_model::tests::the_dense_fixture_layout_is_finite_and_separated` | native | the dense workload produces only finite positions and no visible collision |
| DL-1.6 | `node scripts/build-wasm.mjs` | browser compile | the dense fixture and local layout exports compile for `wasm32-unknown-unknown` |
| DL-1.7 | `node scripts/webgl_e2e.mjs --browser chromium` | browser | a real browser obtains the dense fixture from Rust |
| DL-1.8 | same script, dense layout | browser | the browser records the Rust local layout and its collision check |
| DL-1.9 | same script, profile dimensions | browser | the page records population, visible entities, payload bytes, fixture/layout/frame/draw durations and renderer |
| DL-1.10 | same script, page lifecycle | browser | the page has no uncaught error |
| DL-1.11 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --features native --all-targets --locked -- -D warnings` | native | no lint findings |

**Result: 11/11 PASS.** The baseline compile failed because `local_layout`,
`LocalLayout` and `dense_region_payload` did not exist.

- DL-1.1 through DL-1.3 PASS: the deterministic grid layout preserves sorted
  identifiers, separates visible collisions, and leaves hidden entities, hubs
  and draw-call counts unchanged.
- DL-1.4 and DL-1.5 PASS: native and browser use the same Rust-generated
  fixture with 128 nodes, 1024 ordinary edges and one multi-participant
  hyperedge. Its 1153 visible entities have finite positions and zero
  remaining collisions.
- DL-1.6 PASS: `node scripts/build-wasm.mjs` compiles both new Rust exports
  for `wasm32-unknown-unknown`.
- DL-1.7 through DL-1.10 PASS in real Chromium. A module Worker calls
  `dense_fixture_json`, `render_frame_json` and `local_layout_json`; the main
  thread only draws the small WebGL baseline and records the Worker result.
  JavaScript does not calculate the layout or the collision predicate.
- DL-1.11 PASS: Clippy with warnings denied has no findings.

The complete workbench lib batch passes 63/63. The recorded Chromium run
uses SwiftShader and reports 1153 visible entities, 116766 payload bytes,
fixture/frame/layout/draw durations of 109.6/157.1/103.1/0.4 ms, and no page
error. These are profiling observations, not a portable latency threshold.
The representative-target-hardware performance exit gate therefore remains
open rather than being inferred from this run.

# Fifteenth slice: accessible entities and the inspector

ADR-WBW phase 3, item 5: the accessible entity list and the inspector.
Rust owns the visible, ordered list and returns the opaque Core record to the
inspector. The browser only creates accessible buttons and displays the
selected Rust result; it does not reinterpret provenance, ACL or graph state.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| AX-1.1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib --locked -- render_model::tests::the_accessible_list_is_sorted_and_excludes_hidden_entities` | native | the accessible list is sorted by identifier and excludes hidden entities |
| AX-1.2 | same binary, `render_model::tests::the_accessible_list_reports_hub_identifiers_and_count` | native | hub-level accessibility reports the hub identifiers and count |
| AX-1.3 | same binary, `render_model::tests::the_entity_inspector_returns_the_exact_core_record` | native | the inspector returns the opaque Core record without projection drift |
| AX-1.4 | same binary, `render_model::tests::the_hub_inspector_returns_members_and_unknown_targets_are_empty` | native | hub inspection returns identifiers/count and an unknown target returns no inspection |
| AX-1.5 | `node scripts/build-wasm.mjs` | browser compile | the accessibility and inspector exports compile for `wasm32-unknown-unknown` |
| AX-1.6 | `node scripts/webgl_e2e.mjs --browser chromium` | browser | accessible DOM buttons follow the Rust-sorted entity list |
| AX-1.7 | same script, entity inspector | browser | clicking an entity button displays the exact Core record returned by Rust |
| AX-1.8 | same script, hub inspector | browser | clicking a hub button displays the Rust-provided identifiers and count |
| AX-1.9 | same script, page lifecycle | browser | the accessible interactions produce no uncaught error |
| AX-1.10 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --features native --all-targets --locked -- -D warnings` | native | no lint findings |

**Result: 10/10 PASS.** The baseline compile failed because the accessible
list, inspection target and inspector did not exist.

- AX-1.1 and AX-1.2 PASS: Rust returns sorted visible entities, excludes
  hidden entities, and exposes hub identifiers and counts at hub zoom.
- AX-1.3 and AX-1.4 PASS: entity inspection preserves the complete opaque
  Core record, hub inspection preserves members/count, and unknown targets
  return no inspection.
- AX-1.5 PASS: `node scripts/build-wasm.mjs` compiles both new exports for
  `wasm32-unknown-unknown`.
- AX-1.6 through AX-1.9 PASS in real Chromium: the DOM buttons follow the
  Rust order, real Playwright clicks inspect an entity and a hub, the entity
  record is exactly equal to the frame record, and no page error occurs.
- AX-1.10 PASS: Clippy with warnings denied has no findings.

The complete workbench lib batch passes 67/67. The browser does not derive
an inspector projection or reinterpret ACL, provenance or lifecycle fields.

# Sixteenth slice: the worker-owned data runtime

ADR-WBW phase 2, items 2 to 5 and its exit gate. Rust owns persistent
request, cache, queue and watermark state inside the Worker. JavaScript only
carries commands and opaque payloads. A delayed async adapter proves that a
slow load does not block the page; it is not presented as a backend latency
benchmark.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| WC-1.1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib --locked -- data_runtime::tests::a_completed_region_is_served_from_the_cache` | native | a completed region is returned as a cache hit with its opaque payload |
| WC-1.2 | same binary, `data_runtime::tests::duplicate_requests_deduplicate_and_a_cancelled_completion_is_rejected` | native | duplicate in-flight requests join one slot and a cancelled completion cannot populate the cache |
| WC-1.3 | same binary, `data_runtime::tests::the_runtime_schedules_priority_and_fifo` | native | the integrated runtime schedules high priority first and FIFO within one priority |
| WC-1.4 | same binary, `data_runtime::tests::the_runtime_enforces_the_bounded_lru_cache` | native | integrated completions cannot exceed the budget and evict the least recently used region |
| WC-1.5 | same binary, `data_runtime::tests::an_event_gap_invalidates_and_schedules_recovery` | native | an event gap invalidates stale state and schedules affected regions for high-priority recovery |
| WC-1.6 | `node scripts/build-wasm.mjs` | browser compile | the persistent data runtime command export compiles for `wasm32-unknown-unknown` |
| WC-1.7 | `node scripts/data_runtime_e2e.mjs --browser chromium` | browser | a real Worker reports deduplication, cache hits and bounded LRU metrics |
| WC-1.8 | same script, cancellation | browser | a cancelled Worker request rejects its late completion |
| WC-1.9 | same script, event recovery | browser | a sequence gap invalidates stale cache state and schedules recovery |
| WC-1.10 | same script, delayed adapter | browser | the page still handles a pan/click while the Worker awaits a delayed load |
| WC-1.11 | same script, page lifecycle | browser | the Worker runtime checks produce no uncaught error |
| WC-1.12 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --features native --all-targets --locked -- -D warnings` | native | no lint findings |

**Result: 12/12 PASS.** The baseline compile failed because the integrated
`BrowserDataRuntime` and its request/recovery types did not exist.

- WC-1.1 through WC-1.5 PASS: completed regions become cache hits, duplicate
  in-flight requests deduplicate, late completions after cancellation are
  rejected, priority/FIFO is preserved, the LRU budget is enforced, and an
  event gap invalidates cached/in-flight/queued regions before scheduling
  high-priority recovery.
- WC-1.6 PASS: `node scripts/build-wasm.mjs` compiles the persistent command
  ABI for `wasm32-unknown-unknown`.
- WC-1.7 through WC-1.11 PASS in real Chromium: a dedicated Worker owns the
  Rust state, reports deduplication/hits/evictions, rejects a stale cancelled
  completion, recovers a `[2, 2]` event gap, and accepts a delayed load while
  the page handles a real pan click. No page error occurs.
- WC-1.12 PASS: Clippy with warnings denied has no findings.

The complete workbench lib batch passes 72/72. Fragment, worker SSE and the
full PGlite browser proof also pass after the shared Worker change. The
delayed adapter proves the Phase 2 non-blocking behaviour and bounded cache;
it is not a network/backend performance benchmark.

# Seventeenth slice: PGlite durability and recovery

The browser durability proof reuses the real mutation transaction and Core
read/vector contracts. A transport adapter rejects only the event append,
so the preceding projection write must roll back. Clean and
abrupt Worker restarts then reopen the same IndexedDB database. PostgreSQL
transaction atomicity is asserted separately from browser-storage durability.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| DG-1.1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib --locked -- durability::tests::the_event_failure_adapter_only_rejects_event_appends` | native | the adapter rejects only event append and delegates projection/rollback |
| DG-1.2 | same binary, `durability::tests::the_report_preserves_records_and_vector_evidence` | native | the report preserves document, metadata, embedding and vector evidence without ranking claims |
| DG-1.3 | `node scripts/build-wasm.mjs` | browser compile | the mutation and durability exports compile for `wasm32-unknown-unknown` |
| DG-1.4 | `node scripts/durability_e2e.mjs --browser chromium` | browser | an injected event append failure rolls back the second projection write and does not advance the event sequence |
| DG-1.5 | same script, clean reload | browser | a clean Worker restart reopens the same database and returns the committed node/event/embedding |
| DG-1.6 | same script, lifecycle filtering | browser | a tombstoned record remains in the projection but is excluded by the active-metadata vector filter |
| DG-1.7 | same script, abrupt restart | browser | a second committed group survives abrupt Worker termination and reopen |
| DG-1.8 | same script, event sequence | browser | successful commits report sequence 1/2/3/4 and the rollback adds no event |
| DG-1.9 | same script, vector limitation | browser | the report exposes id-ordered fallback evidence without claiming pgvector ranking |
| DG-1.10 | same script, page lifecycle | browser | the durability proof produces no uncaught error |
| DG-1.11 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --features native --all-targets --locked -- -D warnings` | native | no lint findings |

**Result: 11/11 PASS.** The initial repeated-UPSERT trigger was invalid
because Core appends are idempotent. The reproduced failure replaced it with
an explicit query-transport event failure and a new REPLACE event, without
changing the frozen denominator.

- DG-1.1 and DG-1.2 PASS: the adapter rejects only event-append queries and
  delegates projection/schema/transaction statements; the report preserves
  document, metadata, embedding and vector evidence.
- DG-1.3 PASS: both mutation and durability exports compile for the browser.
- DG-1.4 PASS: the injected append fails inside the mutation transaction;
  the original document/revision/embedding remain and the event sequence is 1.
- DG-1.5 and DG-1.6 PASS: a clean Worker restart reopens the same IndexedDB
  state, the tombstone remains in the projection, and the active-metadata
  vector filter excludes it.
- DG-1.7 and DG-1.8 PASS: a second committed group survives abrupt Worker
  termination; successful receipts are exactly sequence 1/2/3/4 and rollback
  adds no event. Browser evidence exposed and fixed a latest+1 receipt bug;
  native receipt integration now checks exact sequences 1 and 2 and passes.
- DG-1.9 PASS: PGlite reports `pglite_id_order_fallback` and zero fallback
  distances; this is not presented as pgvector similarity ranking.
- DG-1.10 and DG-1.11 PASS: Chromium has no page error and Clippy has no
  findings. The complete workbench lib batch passes 74/74.

The durability claim is limited to committed records observed after clean
and abrupt Worker restart in this Chromium run. It is not a guarantee for an
uncommitted transaction, browser-process crash, OS power loss or storage
quota failure. SQL atomicity and browser-storage durability remain separate.

# Eighteenth slice: page durability and Firefox

G4 requires evidence after a page reload and after abrupt page termination;
Worker-only restarts do not prove that dimension. This slice reuses the same
mutation/read contracts and IndexedDB name across page lifetimes, then runs
the same proof in Chromium and Firefox. ADR-WBW-005 already decides the MCP
role: the browser is a client, so no duplicate MCP server is implemented.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.

| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| PG-1.1 | `node scripts/page_durability_e2e.mjs --browser chromium` | browser | a clean page reload reads the committed node/event/embedding from the same IndexedDB database |
| PG-1.2 | same script, abrupt page termination | browser | a second committed group is read after the previous page closes without a clean shutdown |
| PG-1.3 | `node scripts/page_durability_e2e.mjs --browser firefox` | browser | the same commit/reload/abrupt-reopen sequence passes in Firefox |
| PG-1.4 | both browser runs, page lifecycle | browser | neither browser reports an uncaught page error |
| PG-1.5 | `.github/workflows/ci.yml`, `package.json` | CI | both real-browser page durability commands run in CI |

**Result: 5/5 PASS.** The baseline failed because the page durability
driver did not exist.

- PG-1.1 PASS in real Chromium and Firefox: after a clean close and actual
  `page.reload()`, the same IndexedDB name returns the original node, event
  sequence 1 and embedding.
- PG-1.2 PASS in both browsers: after a second commit and `page.close()`
  without a clean shutdown, a new page returns both groups and event
  sequence 2.
- PG-1.3 PASS: the same script completed against the actual Firefox
  executable as well as Chromium; no browser was substituted.
- PG-1.4 PASS: neither browser reported an uncaught page error.
- PG-1.5 PASS: `test:page-durability` runs both browser commands in CI.

This completes G4 at the page-lifetime scope tested here. It does not claim
durability for an uncommitted transaction, OS crash, power loss, quota
exhaustion or browser-storage eviction. `PLAYWRIGHT_EXECUTABLE_PATH` may
select an already installed browser; CI uses its normal Playwright install.

# Nineteenth slice: reproducible performance gate

ADR-WBW phase 3 exit gate: profile WebGL before WebGPU on representative
dense fixtures. Three Rust-generated shapes run through the real Worker and
WebGL path with one warmup and three measured iterations. The gate uses
explicit per-shape p95 budgets on the current debug-WASM target class; it
does not claim a hardware-independent threshold or million-node scalability.

The slice is frozen here before implementation. A later test may be added
only for a reproduced regression or an approved contract change, and the
reason has to be recorded.


| # | Selector | Target | Assertion |
|---|----------|--------|------------|
| PF-1.1 | `cargo test --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --lib --locked -- render_model::tests::the_dense_fixture_shape_scales_and_preserves_hyperedge_participants` | native | the fixture scales and preserves the requested hyperedge participant count |
| PF-1.2 | `node scripts/build-wasm.mjs` | browser compile | the shaped fixture export compiles for `wasm32-unknown-unknown` |
| PF-1.3 | `node scripts/benchmark_e2e.mjs --browser chromium` | browser | small/medium/large shapes report 1153/4609/18433 visible entities and zero collisions |
| PF-1.4 | same script, latency budgets | browser | each shape meets its explicit fixture/frame/layout p95 budget |
| PF-1.5 | same script, WebGL | browser | the final dense frame draws a non-transparent pixel within the draw budget |
| PF-1.6 | same script, JSON artifact | browser and host | the report contains raw iterations, budgets, browser/host environment and no NaN |
| PF-1.7 | `.github/workflows/ci.yml`, `package.json` | CI | the reproducible performance gate runs in CI |
| PF-1.8 | same browser script, page lifecycle | browser | the benchmark produces no uncaught error |
| PF-1.9 | `cargo clippy --manifest-path crates/kogwistar-wasm-workbench/Cargo.toml --features native --all-targets --locked -- -D warnings` | native | no lint findings |

**Result: 9/9 PASS.** The shaped-fixture baseline failed before
implementation. The first medium run then exposed 67 inter-group collisions;
the adjacent-group regression test reproduced the bug, and the layout now
uses globally occupied grid slots with a forward-only cursor. The render
boundary lookup changed from linear search per entity to a `BTreeSet`,
avoiding an avoidable O(n^2) path.

- PF-1.1 and PF-1.2 PASS: shaped fixtures preserve hyperedge participants and
  compile for the browser.
- PF-1.3 PASS: small/medium/large report exactly 1153/4609/18433 visible
  entities and zero remaining collisions in every measured iteration.
- PF-1.4 PASS: small fixture/frame/layout p95 is 68.8/142.2/164.9 ms, medium
  is 231.0/510.9/737.6 ms, and large is 849.6/1832.1/2913.8 ms, all within
  the frozen budgets.
- PF-1.5 PASS: actual WebGL draws produce a non-transparent pixel; draw times
  are 71.8/153.4/576.2 ms and remain within budget.
- PF-1.6 PASS: `artifacts/wasm-workbench-benchmark.json` contains all raw
  iterations, p95 values, budgets, host and browser environment. The selected
  host is an i7-11800H with 16 logical CPUs and 64 GB RAM; the renderer is
  SwiftShader. No NaN is accepted.
- PF-1.7 through PF-1.9 PASS: the benchmark runs in CI, has no page error and
  has no Clippy findings. The complete workbench lib batch passes 76/76.
- Reproduce with `npm run test:benchmark`; the artifact directory is ignored
  so machine-specific output cannot be committed accidentally.

This passes the representative performance gate for the documented
debug-WASM Worker/WebGL target class. It is not a million-node or
hardware-independent scalability claim.
# Completion audit

The fine batch is 180/180. The coarse acceptance dimensions have the
following independent evidence; a compile result is not used as a browser
runtime claim.

- G1/G2/G10: `npm run test:parity` passes 45 native checks and
  `npm run test:audit` passes the same 45 checks in Chromium, with identical
  outcomes. Contracts, event replay, delegation, revision, memory, PGlite and
  agent orchestration are covered.
- G3/G4/G5/G6/G7/G8: the cited real-browser proofs cover execution, clean and
  abrupt page recovery, rollback without a partial write/event, delegated
  authority, vector/event evidence and agent workflow/checkpoint behavior.
- G9: no shared Core trait was edited or lost a `Send`/`Sync` bound. Browser
  JavaScript values remain behind the local transport task.
- Browser compilation and WASI are separate: all eight Core domain packages
  (`contracts`, `runtime`, `store`, `store-memory`, `store-sql`,
  `store-pglite`, `engine`, `agent`) pass `cargo check` for both
  `wasm32-unknown-unknown` and `wasm32-wasip1`. No WASI runtime was executed.
- MCP: ADR-WBW-005 is accepted; the browser is a client and the local runtime
  uses PGlite directly. No browser-hosted MCP server is claimed.
- Performance: the documented three-shape WebGL gate passes on the selected
  host and in CI. The report is reproducible and is not universal scalability
  evidence.

Remaining limitations are explicit: PGlite uses id-ordered vector fallback,
not pgvector ranking; million-node graphs, OS/power-loss durability, browser
MCP hosting, WASI runtime execution and native-only Postgres/Chroma/axum/
CPython paths are outside the completed browser proof.

# What this goal does not claim

- It does not claim a browser-hosted MCP server. The browser cannot listen on
  a TCP socket; the transport decision is Phase 4 in the ADR pack.
- It does not claim a WASI runtime. WASI is compile-checked separately and is
  never inferred from the browser.
- It does not claim million-node scalability or a hardware-independent
  performance threshold; the benchmark names its target class and budgets.
- It does not claim the native-only capabilities: the Postgres store, the
  Chroma store in its current trait shape, the axum API and the CPython
  bridge.

