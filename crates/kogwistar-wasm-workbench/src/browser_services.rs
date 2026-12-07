//! Browser adapters for the extracted conversation and memory crates.

use kogwistar_conversation::registry as conversation_registry;
use kogwistar_llm_wiki_memory::{JsonObject, MemoryService, MemoryServiceConfig};
use kogwistar_runtime::{execute_native_step_with_registry, RuntimeNativeStepRequest};
use std::cell::RefCell;

thread_local! {
    static MEMORY_SERVICE: RefCell<MemoryService> = RefCell::new(MemoryService::new(
        MemoryServiceConfig {
            enabled: true,
            max_records_per_capture: 8,
            max_recall_records: 12,
        },
    ));
}

/// Return the shared conversation operation registry.
pub fn conversation_operations_json() -> Result<String, String> {
    let registry = conversation_registry().map_err(|error| error.to_string())?;
    serde_json::to_string(&registry.registered_operations()).map_err(|error| error.to_string())
}

/// Execute one conversation operation through the shared Core runtime.
pub fn execute_conversation_step_json(request_json: &str) -> Result<String, String> {
    let request: RuntimeNativeStepRequest = serde_json::from_str(request_json)
        .map_err(|error| format!("invalid conversation request: {error}"))?;
    let registry = conversation_registry().map_err(|error| error.to_string())?;
    let effect = execute_native_step_with_registry(&request, &registry)
        .map_err(|error| error.to_string())?;
    serde_json::to_string(&effect).map_err(|error| error.to_string())
}

/// Capture memory records through the extracted memory crate.
pub fn capture_memory_json(payload_json: &str) -> Result<String, String> {
    let payload: Vec<JsonObject> = serde_json::from_str(payload_json)
        .map_err(|error| format!("invalid memory capture payload: {error}"))?;
    let result = MEMORY_SERVICE.with(|service| {
        service
            .borrow_mut()
            .capture(payload)
            .map_err(|error| error.to_string())
    })?;
    serde_json::to_string(&result).map_err(|error| error.to_string())
}

/// Recall memory records through the extracted memory crate.
pub fn recall_memory_json(
    workspace_id: &str,
    query_text: &str,
    include_inferred: bool,
    limit: Option<usize>,
) -> Result<String, String> {
    let result = MEMORY_SERVICE.with(|service| {
        service
            .borrow()
            .recall(workspace_id, query_text, include_inferred, limit)
            .map_err(|error| error.to_string())
    })?;
    serde_json::to_string(&result).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn the_conversation_registry_contains_native_answer_operations() {
        let operations: Vec<(String, String)> =
            serde_json::from_str(&conversation_operations_json().unwrap()).unwrap();
        assert!(operations.contains(&("memory_pin".to_owned(), "v1".to_owned())));
        assert!(operations.contains(&("aa_prepare".to_owned(), "v1".to_owned())));
        assert!(operations.contains(&(
            "aa_generate_answer_with_citations".to_owned(),
            "v1".to_owned()
        )));
    }

    #[test]
    fn the_conversation_step_executes_through_the_shared_registry() {
        let request = json!({
            "executor_target": "rust-native",
            "operation": "aa_prepare",
            "op_version": "v1",
            "run_id": "runtime-run",
            "workflow_id": "agentic_answering.v2",
            "node_id": "prepare",
            "conversation_id": "conv-1",
            "turn_node_id": null,
            "token_id": "token-1",
            "parent_token_id": null,
            "step_seq": 1,
            "state": {
                "conversation_id": "conv-1",
                "run_id": "run-1",
                "run_step_seq": 2,
                "attempt_seq": 1,
                "iter_idx": 3,
                "max_candidates": 12,
                "materialize_depth": "deep",
                "prev_turn_meta_summary": {
                    "prev_node_char_distance_from_last_summary": 90,
                    "prev_node_distance_from_last_summary": 4,
                    "tail_turn_index": 2
                },
                "_rt_graph_scope": {
                    "storage_namespace": "ns-a",
                    "workspace": "ws-a",
                    "graph_space": "conversation"
                }
            },
            "runtime_routes": []
        });
        let effect: Value =
            serde_json::from_str(&execute_conversation_step_json(&request.to_string()).unwrap())
                .unwrap();
        assert_eq!(effect["result"]["final_state"]["run_id"], "run-1");
        assert_eq!(
            effect["graph_mutation_batch_v2"]["mutations"][0]["payload"]["metadata"]["entity_type"],
            "agent_run"
        );
    }

    #[test]
    fn memory_capture_and_recall_use_the_portable_memory_crate() {
        let capture = json!([{
            "workspace_id": "ws-1",
            "statement": "decide to proceed",
            "rationale": "risk is acceptable",
            "kind": "decision",
            "confidence": "verified"
        }]);
        let captured: Value =
            serde_json::from_str(&capture_memory_json(&capture.to_string()).unwrap()).unwrap();
        assert_eq!(captured["status"], "captured");

        let recalled: Value =
            serde_json::from_str(&recall_memory_json("ws-1", "decide", true, None).unwrap())
                .unwrap();
        assert_eq!(recalled["count"], 1);
        assert_eq!(recalled["verified"][0]["statement"], "decide to proceed");
    }
}
