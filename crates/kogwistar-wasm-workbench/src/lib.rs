//! WebAssembly entry point for the kogwistar-llm-wiki MCP server over PGlite.
//!
//! The browser loads this module next to an in-page PGlite instance. Rust
//! drives the whole store path: it builds the kogwistar SQL from the shared
//! contract, calls the in-page database across the wasm-bindgen boundary, and
//! decodes the returned rows into kogwistar contract types. The JavaScript on
//! the page only creates the PGlite instance and hands it to this module.

use std::cell::RefCell;
use wasm_bindgen::prelude::*;

pub mod transport;

pub mod data_runtime;
pub mod generation;
pub mod search_lane;

pub mod render_model;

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
}
#[wasm_bindgen]
pub fn module_marker() -> String {
    String::from("kogwistar-wasm-workbench")
}
