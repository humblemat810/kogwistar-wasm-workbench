//! Wasm exports for the pure contract modules of the llm-wiki port layer.
//!
//! The implementations come from `kogwistar-llm-wiki-port-contracts`, which
//! compiles the port crate's own sources for `wasm32-unknown-unknown` through
//! `#[path]` shims. Nothing is reimplemented here: each export parses JSON,
//! calls the shared Rust contract, and serializes the result.

use kogwistar_llm_wiki_port_contracts::configuration::identity::LlmWikiIdentity;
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
}
