# Kogwistar WASM Workbench Agent Guidance

## Scope

- This repository owns the **browser layer**: the Rust/WebAssembly workbench
  runtime, the browser page, the JavaScript platform adapters, the browser CI
  gate and the static release.
- Reusable graph, runtime, workflow, budget and substrate primitives stay in
  the `kogwistar` core repository. This repository consumes them.
- Product orchestration for the LLM-Wiki product stays in
  `kogwistar-llm-wiki`. This repository consumes the parts of it that are
  browser-compatible.
- Do not re-implement graph, identity, lifecycle, provenance, ACL, event,
  transaction or vector-search semantics here. This repository may only
  provide the platform adapter that carries them into the browser.

## Dependency Direction

- The core and the application are **sibling checkouts**. Both crates are
  standalone Cargo workspaces that reference the siblings by relative path.
- CI checks out the core and the application as siblings of this repository, so
  the same relative paths work locally and on the runner.
- Never add a dependency from the core or the application back to this
  repository.

## Portability Rules

- The browser target is `wasm32-unknown-unknown`. WASI is a separate target and
  a separate report; never infer one from the other.
- Do not weaken a native `Send`/`Sync` bound to make a browser build compile.
  The browser boundary is the transport adapter: keep the `!Send` JavaScript
  work behind a local task and expose only `Send` values across the shared
  contract.
- `std::thread` and `tokio`'s multi-thread runtime do not exist in the
  browser. Use `wasm_bindgen_futures::spawn_local` or the `current_thread`
  runtime.
- The browser has no process environment. Configuration is injected.

## Testing

- The audit crate is the parity gate. It runs the **same** shared scenarios
  natively and in the browser and compares the two reports check by check.
- A scenario that is skipped or unrun is not a pass. Record skipped and unrun
  cases explicitly.
- `cargo test --no-run` is a compile check, not a runtime test.
- Browser claims require a real browser execution, not a compile.

## Worktree Discipline

- Preserve unrelated dirty files. Stage only task-specific paths.
- Commit tested slices. Batch pushes, and inspect CI after each push.
