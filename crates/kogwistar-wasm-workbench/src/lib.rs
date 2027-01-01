//! WebAssembly entry point for the kogwistar-llm-wiki MCP server over PGlite.
//!
//! The browser loads this module next to an in-page PGlite instance. Rust
//! drives the whole store path: it builds the kogwistar SQL from the shared
//! contract, calls the in-page database across the wasm-bindgen boundary, and
//! decodes the returned rows into kogwistar contract types. The JavaScript on
//! the page only creates the PGlite instance and hands it to this module.

use kogwistar_store_pglite::transport::PgliteTransport;
use kogwistar_store_pglite::workload::run_workflow_graph_workload as run_shared_workload;
use kogwistar_store_pglite::Statement;
use serde_json::Value;
use std::cell::Cell;
use std::cell::RefCell;
use std::collections::VecDeque;
use transport::PgliteWasmTransport;
use wasm_bindgen::prelude::*;

pub mod transport;

pub mod authority;
pub mod browser_services;
pub mod data_runtime;
pub mod durability;
pub mod port_contracts;

/// Apply a mutation through the same transaction used by proposal confirmation.
#[wasm_bindgen]
pub async fn apply_mutation_wasm(schema: String, payload_json: String) -> Result<String, JsValue> {
    let payload: Value = serde_json::from_str(&payload_json)
        .map_err(|error| JsValue::from_str(&format!("invalid mutation payload: {error}")))?;
    let request =
        mutation::parse_mutation_request(&payload).map_err(|error| JsValue::from_str(&error))?;
    let result = mutation::apply_mutation(&schema, transport::PgliteWasmTransport::new(), &request)
        .await
        .map_err(|error| JsValue::from_str(&error))?;
    serde_json::to_string(&result).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Inject an event-append failure to prove the mutation transaction rolls back.
#[wasm_bindgen]
pub async fn apply_mutation_event_failure_wasm(
    schema: String,
    payload_json: String,
) -> Result<String, JsValue> {
    let payload: Value = serde_json::from_str(&payload_json)
        .map_err(|error| JsValue::from_str(&format!("invalid mutation payload: {error}")))?;
    let request =
        mutation::parse_mutation_request(&payload).map_err(|error| JsValue::from_str(&error))?;
    let result = durability::apply_mutation_with_event_failure(
        &schema,
        transport::PgliteWasmTransport::new(),
        &request,
    )
    .await
    .map_err(|error| JsValue::from_str(&error))?;
    serde_json::to_string(&result).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Read durable mutation, event and active-vector evidence through Core.
#[wasm_bindgen]
pub async fn read_durability_wasm(
    schema: String,
    entity_ids_json: String,
) -> Result<String, JsValue> {
    let entity_ids: Vec<String> = serde_json::from_str(&entity_ids_json)
        .map_err(|error| JsValue::from_str(&format!("invalid entity ids: {error}")))?;
    let report = durability::read_durability_report(
        &schema,
        transport::PgliteWasmTransport::new(),
        entity_ids,
    )
    .await
    .map_err(|error| JsValue::from_str(&error))?;
    serde_json::to_string(&report).map_err(|error| JsValue::from_str(&error.to_string()))
}
pub mod generation;
pub mod search_lane;
pub mod sync;

pub mod render_model;

thread_local! {
    static DATA_RUNTIME: RefCell<data_runtime::BrowserDataRuntime> =
        RefCell::new(data_runtime::BrowserDataRuntime::new(2));
}

#[derive(serde::Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum DataRuntimeCommand {
    Configure {
        budget: usize,
    },
    Request {
        key: data_runtime::RegionKey,
        priority: data_runtime::PrefetchPriority,
    },
    Next,
    Complete {
        key: data_runtime::RegionKey,
        payload: Value,
        watermark: i64,
    },
    Cancel {
        key: data_runtime::RegionKey,
    },
    Event {
        seq: i64,
    },
    Metrics,
}

/// Execute one command against the Worker-owned persistent data runtime.
#[wasm_bindgen]
pub fn data_runtime_command_json(command_json: String) -> Result<String, JsValue> {
    let command: DataRuntimeCommand = serde_json::from_str(&command_json)
        .map_err(|error| JsValue::from_str(&format!("invalid data runtime command: {error}")))?;
    DATA_RUNTIME.with(|runtime| {
        let mut runtime = runtime.borrow_mut();
        let response = match command {
            DataRuntimeCommand::Configure { budget } => {
                *runtime = data_runtime::BrowserDataRuntime::new(budget);
                serde_json::json!({"configured": true})
            }
            DataRuntimeCommand::Request { key, priority } => {
                serde_json::to_value(runtime.request(key, priority))
                    .map_err(|error| JsValue::from_str(&error.to_string()))?
            }
            DataRuntimeCommand::Next => serde_json::json!({"key": runtime.next_request()}),
            DataRuntimeCommand::Complete {
                key,
                payload,
                watermark,
            } => serde_json::json!({
                "accepted": runtime.complete_request(key, payload, watermark),
            }),
            DataRuntimeCommand::Cancel { key } => {
                serde_json::json!({"cancelled": runtime.cancel_request(&key)})
            }
            DataRuntimeCommand::Event { seq } => {
                serde_json::json!({"recovery": runtime.apply_event(seq)})
            }
            DataRuntimeCommand::Metrics => serde_json::json!({
                "cache": runtime.cache_metrics(),
                "queued": runtime.queued_len(),
                "in_flight": runtime.in_flight_len(),
                "last_seq": runtime.last_seq(),
            }),
        };
        serde_json::to_string(&response).map_err(|error| JsValue::from_str(&error.to_string()))
    })
}

/// Select an entity or hub in a Rust-owned render frame.
#[wasm_bindgen]
pub fn select_render_frame_json(
    frame_json: String,
    screen_x: f64,
    screen_y: f64,
    hit_radius: f64,
) -> Result<String, JsValue> {
    let frame: render_model::RenderFrame = serde_json::from_str(&frame_json)
        .map_err(|error| JsValue::from_str(&format!("invalid render frame: {error}")))?;
    let selection = render_model::select_render_frame(&frame, screen_x, screen_y, hit_radius);
    serde_json::to_string(&selection).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Plan prefetch regions with the Rust-owned priority and cache policy.
#[wasm_bindgen]
pub fn plan_prefetch_json(
    request_json: String,
    cached_keys_json: String,
) -> Result<String, JsValue> {
    let requests: Vec<data_runtime::PrefetchRequest> = serde_json::from_str(&request_json)
        .map_err(|error| JsValue::from_str(&format!("invalid prefetch request: {error}")))?;
    let cached_keys: Vec<data_runtime::RegionKey> = serde_json::from_str(&cached_keys_json)
        .map_err(|error| JsValue::from_str(&format!("invalid cached keys: {error}")))?;
    let plan = data_runtime::plan_prefetch(&requests, &cached_keys);
    serde_json::to_string(&plan).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Return the deterministic dense workload used by native and browser profiling.
#[wasm_bindgen]
pub fn dense_fixture_json() -> Result<String, JsValue> {
    serde_json::to_string(&render_model::dense_region_payload())
        .map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Return a deterministic dense workload with an explicit shape.
#[wasm_bindgen]
pub fn dense_fixture_with_shape_json(
    node_count: u32,
    edges_per_node: u32,
    hyperedge_participants: u32,
) -> Result<String, JsValue> {
    if node_count < 3 {
        return Err(JsValue::from_str(
            "a dense fixture needs at least three nodes",
        ));
    }
    serde_json::to_string(&render_model::dense_region_payload_with_shape(
        node_count as usize,
        edges_per_node as usize,
        hyperedge_participants as usize,
    ))
    .map_err(|error| JsValue::from_str(&error.to_string()))
}

#[wasm_bindgen]
pub fn scale_fixture_with_shape_json(
    node_count: u32,
    edges_per_node: u32,
    hyperedge_count: u32,
) -> Result<String, JsValue> {
    if node_count < 3 || edges_per_node < 1 || hyperedge_count < 1 {
        return Err(JsValue::from_str(
            "scale fixtures need three nodes, binary edges and a hyperedge",
        ));
    }
    serde_json::to_string(&render_model::scale_region_payload_with_shape(
        node_count as usize,
        edges_per_node as usize,
        hyperedge_count as usize,
    ))
    .map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Apply the deterministic local collision layout in Rust.
#[wasm_bindgen]
pub fn local_layout_json(frame_json: String, min_separation: f64) -> Result<String, JsValue> {
    let frame: render_model::RenderFrame = serde_json::from_str(&frame_json)
        .map_err(|error| JsValue::from_str(&format!("invalid render frame: {error}")))?;
    let layout = render_model::local_layout(&frame, min_separation);
    let layout_json =
        serde_json::to_string(&layout).map_err(|error| JsValue::from_str(&error.to_string()))?;
    cache_render_frame(&layout_json, &layout.frame);
    Ok(layout_json)
}

/// Return the visible, ordered accessibility model for a render frame.
#[wasm_bindgen]
pub fn accessible_render_frame_json(frame_json: String) -> Result<String, JsValue> {
    let frame: render_model::RenderFrame = serde_json::from_str(&frame_json)
        .map_err(|error| JsValue::from_str(&format!("invalid render frame: {error}")))?;
    let list = render_model::accessible_render_frame(&frame);
    serde_json::to_string(&list).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Inspect an entity or hub without projecting away its Core record.
#[wasm_bindgen]
pub fn inspect_render_frame_json(
    frame_json: String,
    target_json: String,
) -> Result<String, JsValue> {
    let target: render_model::InspectionTarget = serde_json::from_str(&target_json)
        .map_err(|error| JsValue::from_str(&format!("invalid inspection target: {error}")))?;
    let cached = RENDER_FRAME_CACHE.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|(json, _)| json == &frame_json)
            .map(|(_, frame)| render_model::inspect_render_frame(frame, &target))
    });
    let inspection = match cached {
        Some(inspection) => inspection,
        None => {
            let frame: render_model::RenderFrame = serde_json::from_str(&frame_json)
                .map_err(|error| JsValue::from_str(&format!("invalid render frame: {error}")))?;
            let inspection = render_model::inspect_render_frame(&frame, &target);
            cache_render_frame(&frame_json, &frame);
            inspection
        }
    };
    serde_json::to_string(&inspection).map_err(|error| JsValue::from_str(&error.to_string()))
}

thread_local! {
    static RENDER_FRAME_CACHE: RefCell<VecDeque<(String, render_model::RenderFrame)>> =
        RefCell::new(VecDeque::with_capacity(4));
}

fn cache_render_frame(frame_json: &str, frame: &render_model::RenderFrame) {
    RENDER_FRAME_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(index) = cache.iter().position(|(json, _)| json == frame_json) {
            cache.remove(index);
        }
        cache.push_front((frame_json.to_owned(), frame.clone()));
        while cache.len() > 4 {
            cache.pop_back();
        }
    });
}

thread_local! {
    static NEXT_RENDER_FRAME_HANDLE: Cell<u32> = const { Cell::new(1) };
    static RENDER_FRAME_HANDLE_CACHE: RefCell<VecDeque<(u32, render_model::RenderFrame)>> =
        RefCell::new(VecDeque::with_capacity(4));
}

#[wasm_bindgen]
pub fn render_frame_with_handle_json(
    region_json: String,
    viewport_width: f64,
    viewport_height: f64,
    zoom: f64,
) -> Result<String, JsValue> {
    let region_payload: serde_json::Value = serde_json::from_str(&region_json)
        .map_err(|error| JsValue::from_str(&format!("invalid region payload: {error}")))?;
    let frame =
        render_model::render_frame(&region_payload, [viewport_width, viewport_height], zoom);
    let handle = NEXT_RENDER_FRAME_HANDLE.with(|next| {
        let handle = next.get();
        next.set(handle + 1);
        handle
    });
    RENDER_FRAME_HANDLE_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.push_front((handle, frame.clone()));
        while cache.len() > 4 {
            cache.pop_back();
        }
    });
    serde_json::to_string(&serde_json::json!({ "handle": handle, "frame": frame }))
        .map_err(|error| JsValue::from_str(&error.to_string()))
}

#[wasm_bindgen]
pub fn inspect_render_frame_handle_json(
    handle: u32,
    target_json: String,
) -> Result<String, JsValue> {
    let target: render_model::InspectionTarget = serde_json::from_str(&target_json)
        .map_err(|error| JsValue::from_str(&format!("invalid inspection target: {error}")))?;
    let inspection = RENDER_FRAME_HANDLE_CACHE.with(|cache| {
        cache
            .borrow()
            .iter()
            .find(|(cached_handle, _)| *cached_handle == handle)
            .map(|(_, frame)| render_model::inspect_render_frame(frame, &target))
    });
    let Some(inspection) = inspection else {
        return Err(JsValue::from_str("render frame handle is not cached"));
    };
    serde_json::to_string(&inspection).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Build a browser render frame without running graph semantics in JavaScript.
#[wasm_bindgen]
pub fn render_frame_json(
    region_json: String,
    viewport_width: f64,
    viewport_height: f64,
    zoom: f64,
) -> Result<String, JsValue> {
    let region_payload: serde_json::Value = serde_json::from_str(&region_json)
        .map_err(|error| JsValue::from_str(&format!("invalid region payload: {error}")))?;
    let frame =
        render_model::render_frame(&region_payload, [viewport_width, viewport_height], zoom);
    let frame_json =
        serde_json::to_string(&frame).map_err(|error| JsValue::from_str(&error.to_string()))?;
    cache_render_frame(&frame_json, &frame);
    Ok(frame_json)
}

pub mod fragment;

pub mod mutation;

pub mod proposal;

pub mod telemetry;

/// The workbench deployment configuration.
///
/// The namespace and schema are deployment-time constants, not runtime
/// parameters: they determine which database tables the workbench reads and
/// writes, and changing them mid-session would break the cache consistency.
#[derive(Clone, Debug)]
pub struct WorkbenchConfig {
    /// The graph namespace the workbench reads and writes.
    pub namespace: String,
    /// The database schema the workbench uses.
    pub schema: String,
    /// The embedding dimension the workbench schema was created with.
    pub embedding_dim: usize,
}

impl Default for WorkbenchConfig {
    fn default() -> Self {
        Self {
            namespace: String::from("pglite-workflow-graph"),
            schema: String::from("pglite_proof"),
            embedding_dim: 3,
        }
    }
}

/// Create a proposal from a mutation payload and the current context.
#[wasm_bindgen]
pub fn create_proposal_wasm(
    mutation_payload: String,
    query_text: String,
    workspace_id: String,
    region_keys_json: String,
    schema: String,
) -> Result<String, JsValue> {
    let region_keys: Vec<String> = serde_json::from_str(&region_keys_json)
        .map_err(|error| JsValue::from_str(&format!("invalid region keys: {error}")))?;
    let payload: serde_json::Value = serde_json::from_str(&mutation_payload)
        .map_err(|error| JsValue::from_str(&format!("invalid mutation payload: {error}")))?;
    let proposal =
        proposal::Proposal::create(&payload, &query_text, &workspace_id, &region_keys, &schema)
            .map_err(|error| JsValue::from_str(&error))?;
    serde_json::to_string(&proposal)
        .map_err(|error| JsValue::from_str(&format!("cannot serialize the proposal: {error}")))
}

/// Validate a proposal against the caller's authority.
#[wasm_bindgen]
pub fn validate_proposal_wasm(
    proposal_json: String,
    caller_capabilities_json: String,
    requested_capabilities_json: String,
) -> Result<String, JsValue> {
    let proposal: proposal::Proposal = serde_json::from_str(&proposal_json)
        .map_err(|error| JsValue::from_str(&format!("invalid proposal: {error}")))?;
    let caller: Vec<String> = serde_json::from_str(&caller_capabilities_json)
        .map_err(|error| JsValue::from_str(&format!("invalid caller capabilities: {error}")))?;
    let requested: Vec<String> = serde_json::from_str(&requested_capabilities_json)
        .map_err(|error| JsValue::from_str(&format!("invalid requested capabilities: {error}")))?;
    proposal
        .validate(&caller, &requested)
        .map(|_| String::from("valid"))
        .map_err(|error| JsValue::from_str(&error))
}

/// Confirm a proposal by applying it through the mutation path.
#[wasm_bindgen]
pub async fn confirm_proposal_wasm(proposal_json: String) -> Result<String, JsValue> {
    let proposal: proposal::Proposal = serde_json::from_str(&proposal_json)
        .map_err(|error| JsValue::from_str(&format!("invalid proposal: {error}")))?;
    let transport = transport::PgliteWasmTransport::new();
    let result = proposal::confirm_proposal(&proposal, transport)
        .await
        .map_err(|error| JsValue::from_str(&error))?;
    serde_json::to_string(&result)
        .map_err(|error| JsValue::from_str(&format!("cannot serialize the result: {error}")))
}

pub mod search_dispatch;

pub use telemetry::{configure_otel, flush_otel, otel_status, record_otel_event};

/// Return the shared conversation operation registry as JSON.
#[wasm_bindgen]
pub fn conversation_operations_json() -> Result<String, JsValue> {
    browser_services::conversation_operations_json().map_err(|error| JsValue::from_str(&error))
}

/// Execute one conversation operation through the shared Core runtime.
#[wasm_bindgen]
pub fn execute_conversation_step_json(request_json: String) -> Result<String, JsValue> {
    browser_services::execute_conversation_step_json(&request_json)
        .map_err(|error| JsValue::from_str(&error))
}

/// Capture memory records through the extracted memory crate.
#[wasm_bindgen]
pub fn capture_memory_json(payload_json: String) -> Result<String, JsValue> {
    browser_services::capture_memory_json(&payload_json).map_err(|error| JsValue::from_str(&error))
}

/// Recall memory records through the extracted memory crate.
#[wasm_bindgen]
pub fn recall_memory_json(
    workspace_id: String,
    query_text: String,
    include_inferred: bool,
    limit: Option<usize>,
) -> Result<String, JsValue> {
    browser_services::recall_memory_json(&workspace_id, &query_text, include_inferred, limit)
        .map_err(|error| JsValue::from_str(&error))
}

/// Derive a browser child authority from an effect-owner parent authority.
#[wasm_bindgen]
pub fn derive_browser_authority_json(
    parent_json: String,
    delegated_by: String,
    requested_json: String,
) -> Result<String, JsValue> {
    let parent = authority::parse_parent_authority(&parent_json)
        .map_err(|error| JsValue::from_str(&error))?;
    let requested_values: Vec<String> = serde_json::from_str(&requested_json)
        .map_err(|error| JsValue::from_str(&format!("invalid requested capabilities: {error}")))?;
    let requested = requested_values
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>();
    let child = authority::derive_browser_authority(&parent, &delegated_by, Some(&requested))
        .map_err(|error| JsValue::from_str(&error))?;
    serde_json::to_string(&child).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Apply one contiguous sync batch and return the durable checkpoint.
#[wasm_bindgen]
pub fn apply_sync_batch_json(lease_json: String, batch_json: String) -> Result<String, JsValue> {
    let lease: sync::WriterLease = serde_json::from_str(&lease_json)
        .map_err(|error| JsValue::from_str(&format!("invalid sync writer lease: {error}")))?;
    let batch: sync::SyncBatch = serde_json::from_str(&batch_json)
        .map_err(|error| JsValue::from_str(&format!("invalid sync batch: {error}")))?;
    let mut state = sync::NamespaceSyncState::new(lease)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let checkpoint = state
        .apply_batch(&batch)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    serde_json::to_string(&checkpoint).map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Dispatch an HTMX fragment request and return the response as JSON.
///
/// The browser's HTMX transport posts the request here and swaps the returned
/// fragment into the page, exactly as the server-rendered app does.
#[wasm_bindgen]
pub async fn dispatch_fragment(request_json: String) -> Result<String, JsValue> {
    let request: fragment::FragmentRequest = serde_json::from_str(&request_json)
        .map_err(|error| JsValue::from_str(&format!("invalid fragment request: {error}")))?;
    let router = fragment::browser_router();
    let response = router.dispatch(request).await;
    serde_json::to_string(&fragment::response_value(&response))
        .map_err(|error| JsValue::from_str(&error.to_string()))
}

/// The fragment routes the browser stack serves.
#[wasm_bindgen]
pub fn fragment_routes() -> String {
    serde_json::to_string(&fragment::browser_router().routes())
        .unwrap_or_else(|_| String::from("[]"))
}

thread_local! {}

thread_local! {
    static DOC_ID_COUNTER: RefCell<u64> = const { RefCell::new(0) };
}

/// Bind the in-page PGlite instance used by every subsequent call.
#[wasm_bindgen]
pub fn bind_database(database: JsValue) -> Result<(), JsValue> {
    if !database.is_object() {
        return Err(JsValue::from_str(
            "bind_database expects the PGlite instance object",
        ));
    }
    transport::bind_database(database);
    Ok(())
}

/// Report whether a PGlite database is bound.
#[wasm_bindgen]
pub fn database_bound() -> bool {
    transport::database_is_bound()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_lifecycle_reports_unbound_initially() {
        assert!(!transport::database_is_bound());
    }

    #[test]
    fn module_marker_is_correct() {
        assert_eq!(module_marker(), "kogwistar-wasm-workbench");
    }

    #[test]
    fn frame_handles_preserve_records_and_expire() {
        let response = render_frame_with_handle_json(
            serde_json::json!({"nodes": [{"id": "alpha", "label": "Alpha"}]}).to_string(),
            800.0,
            600.0,
            1.0,
        )
        .unwrap();
        let response: Value = serde_json::from_str(&response).unwrap();
        let handle = response["handle"].as_u64().unwrap() as u32;
        let inspection = inspect_render_frame_handle_json(
            handle,
            serde_json::json!({"entity": "alpha"}).to_string(),
        )
        .unwrap();
        let inspection: Value = serde_json::from_str(&inspection).unwrap();
        assert_eq!(inspection["record"]["label"], "Alpha");
        for _ in 0..4 {
            render_frame_with_handle_json(
                serde_json::json!({"nodes": [{"id": "alpha"}]}).to_string(),
                800.0,
                600.0,
                1.0,
            )
            .unwrap();
        }
        assert!(RENDER_FRAME_HANDLE_CACHE.with(|cache| {
            !cache
                .borrow()
                .iter()
                .any(|(cached_handle, _)| *cached_handle == handle)
        }));
    }
}
#[wasm_bindgen]
pub fn module_marker() -> String {
    String::from("kogwistar-wasm-workbench")
}

/// Ask the bound PGlite for its server version.
#[wasm_bindgen]
pub async fn server_version() -> Result<String, JsValue> {
    let transport = PgliteWasmTransport::new();
    let statement = Statement {
        sql: String::from("SELECT version() AS version"),
        params: Vec::new(),
    };
    let rows = transport
        .query(&statement)
        .await
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    rows.first()
        .and_then(|row| row.get("version"))
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| JsValue::from_str("PGlite did not report a server version"))
}

/// Run the default workflow graph workload against the bound PGlite.
#[wasm_bindgen]
pub async fn run_workflow_graph_workload(schema: String) -> Result<JsValue, JsValue> {
    run_shared_workload(&PgliteWasmTransport::new(), &schema)
        .await
        .map_err(|error| JsValue::from_str(&error.to_string()))
        .and_then(|report| {
            let value = serde_json::json!({
                "workflow_id": report.workflow_id,
                "nodes_loaded": report.nodes_loaded,
                "edges_loaded": report.edges_loaded,
                "node_ids": report.node_ids,
                "edge_id": report.edge_id,
                "edge_source_ids": report.edge_source_ids,
                "edge_target_ids": report.edge_target_ids,
                "edge_relation": report.edge_relation,
                "endpoints_resolve": report.endpoints_resolve,
                "edge_is_hyperedge": report.edge_is_hyperedge,
                "edge_evidence_accepted": report.edge_evidence_accepted,
                "missing_evidence_rejected": report.missing_evidence_rejected,
                "consistent": report.consistent,
            });
            serde_wasm_bindgen::to_value(&value)
                .map_err(|error| JsValue::from_str(&error.to_string()))
        })
}
