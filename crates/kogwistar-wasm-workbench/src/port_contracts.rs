//! Wasm exports for the pure contract modules of the llm-wiki port layer.
//!
//! The implementations come from `kogwistar-llm-wiki-port-contracts`, which
//! compiles the port crate's own sources for `wasm32-unknown-unknown` through
//! `#[path]` shims. Nothing is reimplemented here: each export parses JSON,
//! calls the shared Rust contract, and serializes the result.

use kogwistar_llm_wiki_port_contracts::configuration::identity::LlmWikiIdentity;
use kogwistar_llm_wiki_port_contracts::lens_projection::{RetrievalMode, SemanticLensRequest};
use kogwistar_llm_wiki_port_contracts::{
    ids, namespace_acl, node_history, personal_write, tool_policy, write_admission,
};
use serde_json::{json, Value};
use wasm_bindgen::prelude::*;

fn js_error(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

fn parse_identity(identity_json: Option<String>) -> Result<Option<LlmWikiIdentity>, String> {
    match identity_json {
        Some(text) => Ok(Some(
            serde_json::from_str(&text).map_err(|error| error.to_string())?,
        )),
        None => Ok(None),
    }
}

fn parse_string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn parse_retrieval_mode(value: Option<&Value>) -> Result<RetrievalMode, String> {
    match value.and_then(Value::as_str).unwrap_or("auto") {
        "auto" => Ok(RetrievalMode::Auto),
        "graph" => Ok(RetrievalMode::Graph),
        "semantic" => Ok(RetrievalMode::Semantic),
        "flat" => Ok(RetrievalMode::Flat),
        other => Err(format!(
            "retrieval_mode must be auto, graph, semantic, or flat (got '{other}')"
        )),
    }
}

/// Validate and normalize a semantic lens request, mirroring the Python
/// `SemanticLensRequest` dataclass defaults and `__post_init__` validation.
/// Returns `{"ok": true, "request": <canonical wire envelope>}` or
/// `{"ok": false, "error": "..."}`. Projection itself (`project_bounded`)
/// waits on the upstream `LensNode` serde derives.
#[wasm_bindgen]
pub fn semantic_lens_request_json(request_json: &str) -> String {
    let raw: Value = match serde_json::from_str(request_json) {
        Ok(value) => value,
        Err(error) => return json!({ "ok": false, "error": error.to_string() }).to_string(),
    };
    let retrieval_mode = match parse_retrieval_mode(raw.get("retrieval_mode")) {
        Ok(mode) => mode,
        Err(error) => return json!({ "ok": false, "error": error }).to_string(),
    };
    let workspace_id = raw
        .get("workspace_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let graph_spaces = {
        let parsed = parse_string_list(raw.get("graph_spaces"));
        if parsed.is_empty() {
            vec![tool_policy::CURATED_KG_SPACE.to_owned()]
        } else {
            parsed
        }
    };
    let max_nodes = raw.get("max_nodes").and_then(Value::as_u64).unwrap_or(40) as usize;
    let similarity_threshold = raw.get("similarity_threshold").and_then(Value::as_f64);
    let source_evidence_required = raw
        .get("source_evidence_required")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let hop_limit = raw
        .get("hop_limit")
        .and_then(Value::as_u64)
        .map(|value| value.min(u32::MAX as u64) as u32)
        .unwrap_or(1);
    let pinned_node_ids = parse_string_list(raw.get("pinned_node_ids"));
    let source_watermark = raw.get("source_watermark").cloned().unwrap_or(Value::Null);
    let as_of = raw.get("as_of").cloned().filter(|value| !value.is_null());
    let mut request = match SemanticLensRequest::new(
        workspace_id,
        graph_spaces,
        retrieval_mode,
        max_nodes,
        similarity_threshold,
        source_evidence_required,
        hop_limit,
        pinned_node_ids,
        source_watermark,
        as_of,
    ) {
        Ok(request) => request,
        Err(error) => return json!({ "ok": false, "error": format!("{error:?}") }).to_string(),
    };
    request.query_text = raw
        .get("query_text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    request.semantic_retrieval = raw
        .get("semantic_retrieval")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    request.retrieval_required = raw
        .get("retrieval_required")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    request.explicit_anchor_ids = parse_string_list(raw.get("explicit_anchor_ids"));
    request.max_edges = raw.get("max_edges").and_then(Value::as_u64).unwrap_or(80) as usize;
    request.max_hyperedges = raw
        .get("max_hyperedges")
        .and_then(Value::as_u64)
        .unwrap_or(12) as usize;
    request.include_tombstones = raw
        .get("include_tombstones")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    request.coalesce_binary_edges = raw
        .get("coalesce_binary_edges")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    json!({ "ok": true, "request": request.to_dict() }).to_string()
}

/// ACL visibility metadata for a workspace graph space.
#[wasm_bindgen]
pub fn namespace_acl_metadata_json(
    workspace_id: &str,
    graph_space: &str,
    principal_id: &str,
    approved: bool,
) -> String {
    namespace_acl::workspace_acl_metadata(workspace_id, graph_space, principal_id, approved)
        .to_string()
}

/// Enforce the ACL write gate: allowed, or the fail-closed denial reason.
#[wasm_bindgen]
pub fn ensure_acl_write_allowed_json(item_id: &str, visible: bool, reason: &str) -> String {
    let decision = write_admission::AclWriteDecision {
        visible,
        reason: reason.to_owned(),
    };
    match write_admission::ensure_acl_write_allowed(item_id, &decision) {
        Ok(()) => json!({ "allowed": true }).to_string(),
        Err(denial) => json!({
            "allowed": false,
            "item_id": denial.item_id,
            "reason": denial.reason,
        })
        .to_string(),
    }
}

/// Gate an MCP tool call for an identity (None = unauthenticated caller).
#[wasm_bindgen]
pub fn authorize_tool_json(identity_json: Option<String>, tool_name: &str) -> String {
    let identity = parse_identity(identity_json);
    match identity {
        Ok(identity) => match tool_policy::authorize_tool(identity.as_ref(), tool_name) {
            Ok(()) => json!({ "authorized": true }).to_string(),
            Err(error) => json!({
                "authorized": false,
                "message": error.message,
                "status": error.status,
            })
            .to_string(),
        },
        Err(error) => json!({ "authorized": false, "message": error.to_string() }).to_string(),
    }
}

/// Pin curated-only lens arguments for an end-user identity.
#[wasm_bindgen]
pub fn curated_only_lens_arguments_json(
    identity_json: Option<String>,
    tool_name: &str,
    arguments_json: &str,
) -> Result<String, JsValue> {
    let identity = parse_identity(identity_json)?;
    let arguments: Value = serde_json::from_str(arguments_json).map_err(js_error)?;
    Ok(
        tool_policy::curated_only_lens_arguments(identity.as_ref(), tool_name, &arguments)
            .to_string(),
    )
}

/// Authorize the personal-write storage target for an identity.
#[wasm_bindgen]
pub fn personal_write_authorize_json(identity_json: &str, workspace_id: &str) -> String {
    let parsed: Result<LlmWikiIdentity, _> = serde_json::from_str(identity_json);
    match parsed {
        Ok(identity) => {
            match personal_write::authorize_personal_write_target(&identity, workspace_id) {
                Ok(target) => json!({ "target": target }).to_string(),
                Err(error) => json!({ "error": error.message, "status": error.status }).to_string(),
            }
        }
        Err(error) => json!({ "error": error.to_string() }).to_string(),
    }
}

/// Rebuild the versioned history payload for one node from its events.
#[wasm_bindgen]
pub fn build_node_history_payload_json(
    node_id: &str,
    events_json: &str,
    as_of_ms: Option<i64>,
    current_json: Option<String>,
) -> Result<String, JsValue> {
    let events: Vec<Value> = serde_json::from_str(events_json).map_err(js_error)?;
    let current = match current_json {
        Some(text) => Some(serde_json::from_str::<Value>(&text).map_err(js_error)?),
        None => None,
    };
    let payload =
        node_history::build_node_history_payload(node_id, &events, as_of_ms, current.as_ref());
    Ok(payload.to_string())
}

/// Deterministic v5 stable id, identical to the native computation.
#[wasm_bindgen]
pub fn stable_id_json(kind: &str, parts_json: &str) -> Result<String, JsValue> {
    let parts_list: Vec<String> = serde_json::from_str(parts_json).map_err(js_error)?;
    let parts: Vec<&str> = parts_list.iter().map(String::as_str).collect();
    Ok(ids::stable_id(kind, &parts).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity_json(role: &str) -> String {
        json!({
            "principal_id": "alice",
            "scopes": [],
            "role": role,
            "security_scope": "team",
            "workspaces": ["ws1"],
            "groups": [],
            "storage_ns": "",
            "claims": {},
            "auth_mode": "kogwistar_jwt",
        })
        .to_string()
    }

    #[test]
    fn acl_write_gate_allows_visible_and_denies_invisible() {
        let allowed: Value =
            serde_json::from_str(&ensure_acl_write_allowed_json("node-1", true, "visible"))
                .unwrap();
        assert_eq!(allowed["allowed"], true);
        let denied: Value = serde_json::from_str(&ensure_acl_write_allowed_json(
            "node-2",
            false,
            "private space",
        ))
        .unwrap();
        assert_eq!(denied["allowed"], false);
        assert_eq!(denied["item_id"], "node-2");
        assert_eq!(denied["reason"], "private space");
    }

    #[test]
    fn stable_id_is_deterministic_across_calls() {
        let first = stable_id_json("node", r#"["a","b"]"#).unwrap();
        let second = stable_id_json("node", r#"["a","b"]"#).unwrap();
        assert_eq!(first, second);
        let other = stable_id_json("node", r#"["a","c"]"#).unwrap();
        assert_ne!(first, other);
    }

    #[test]
    fn tool_gate_lets_curators_pass_and_blocks_end_user_writes() {
        let curator = authorize_tool_json(Some(identity_json("curator")), "graph_write");
        assert_eq!(
            serde_json::from_str::<Value>(&curator).unwrap()["authorized"],
            true
        );
        let end_user = authorize_tool_json(Some(identity_json("end_user")), "graph_write");
        assert_eq!(
            serde_json::from_str::<Value>(&end_user).unwrap()["authorized"],
            false
        );
    }

    #[test]
    fn node_history_payload_round_trips_as_json() {
        let payload = build_node_history_payload_json(
            "node-1",
            r#"[{"entity_id":"node-1","revision":1}]"#,
            None,
            None,
        )
        .unwrap();
        let parsed: Value = serde_json::from_str(&payload).unwrap();
        assert!(parsed.is_object());
    }

    #[test]
    fn namespace_acl_metadata_is_a_json_object() {
        let metadata: Value =
            serde_json::from_str(&namespace_acl_metadata_json("ws1", "team", "alice", true))
                .unwrap();
        assert!(metadata.is_object());
    }

    #[test]
    fn semantic_lens_request_applies_python_defaults() {
        let minimal: Value =
            serde_json::from_str(&semantic_lens_request_json(r#"{"workspace_id":"ws1"}"#)).unwrap();
        assert_eq!(minimal["ok"], true);
        assert_eq!(minimal["request"]["graph_spaces"], json!(["curated_kg"]));
        assert_eq!(minimal["request"]["retrieval_mode"], "auto");
        assert_eq!(minimal["request"]["hop_limit"], 1);
        assert_eq!(minimal["request"]["max_nodes"], 40);
        assert_eq!(minimal["request"]["max_edges"], 80);
        assert_eq!(minimal["request"]["max_hyperedges"], 12);
        assert_eq!(minimal["request"]["coalesce_binary_edges"], true);
        assert_eq!(minimal["request"]["include_tombstones"], false);
        assert_eq!(minimal["request"]["source_watermark"], Value::Null);
    }

    #[test]
    fn semantic_lens_request_rejects_invalid_inputs() {
        let empty_workspace: Value =
            serde_json::from_str(&semantic_lens_request_json(r#"{"workspace_id":"  "}"#)).unwrap();
        assert_eq!(empty_workspace["ok"], false);
        let bad_mode: Value = serde_json::from_str(&semantic_lens_request_json(
            r#"{"workspace_id":"ws1","retrieval_mode":"vector"}"#,
        ))
        .unwrap();
        assert_eq!(bad_mode["ok"], false);
        let threshold_conflict: Value = serde_json::from_str(&semantic_lens_request_json(
            r#"{"workspace_id":"ws1","retrieval_mode":"graph","similarity_threshold":0.5}"#,
        ))
        .unwrap();
        assert_eq!(threshold_conflict["ok"], false);
        let hop_out_of_range: Value = serde_json::from_str(&semantic_lens_request_json(
            r#"{"workspace_id":"ws1","hop_limit":9}"#,
        ))
        .unwrap();
        assert_eq!(hop_out_of_range["ok"], false);
        let pinned_exceed: Value = serde_json::from_str(&semantic_lens_request_json(
            r#"{"workspace_id":"ws1","max_nodes":1,"pinned_node_ids":["a","b"]}"#,
        ))
        .unwrap();
        assert_eq!(pinned_exceed["ok"], false);
    }

    #[test]
    fn semantic_lens_request_honors_explicit_overrides() {
        let explicit: Value = serde_json::from_str(&semantic_lens_request_json(
            r#"{"workspace_id":"ws1","graph_spaces":["team"],"query_text":"hello","retrieval_mode":"semantic","similarity_threshold":0.25,"hop_limit":3,"max_nodes":10,"coalesce_binary_edges":false,"source_watermark":7}"#,
        ))
        .unwrap();
        assert_eq!(explicit["ok"], true);
        assert_eq!(explicit["request"]["graph_spaces"], json!(["team"]));
        assert_eq!(explicit["request"]["query_text"], "hello");
        assert_eq!(explicit["request"]["retrieval_mode"], "semantic");
        assert_eq!(explicit["request"]["similarity_threshold"], 0.25);
        assert_eq!(explicit["request"]["hop_limit"], 3);
        assert_eq!(explicit["request"]["max_nodes"], 10);
        assert_eq!(explicit["request"]["coalesce_binary_edges"], false);
        assert_eq!(explicit["request"]["source_watermark"], 7);
    }
}
