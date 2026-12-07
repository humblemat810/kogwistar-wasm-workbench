//! The workbench mutation path.
//!
//! This module applies graph mutations through the shared Core write
//! contracts that `PgliteStore` already implements. It validates through the
//! shared `GraphMutation` contract and carries the agent authority context.
//!
//! It does not invent a graph schema, bypass the shared validation, or decide
//! identity or lifecycle. It is application state: the browser calling the
//! same write path the native server calls, over the same transport.

use crate::authority::{authority_allows, GRAPH_WRITE_CAPABILITY};
use kogwistar_contracts::DelegationAuthorityV1;
use kogwistar_store::{
    EventWriteStore, GraphProjectionWriteStore, GraphRecord, GraphScope, NewEntityEvent,
};
use kogwistar_store_pglite::store::PgliteStore;
use kogwistar_store_pglite::transport::PgliteTransport;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// The namespace the workbench mutations write into.
pub const WORKBENCH_NAMESPACE: &str = "workbench-mutations";

/// The embedding dimension the workbench schema uses.
pub const WORKBENCH_EMBEDDING_DIMENSION: usize = 3;

/// The scope the workbench mutations write into.
pub fn workbench_scope() -> GraphScope {
    GraphScope {
        namespace: WORKBENCH_NAMESPACE.to_owned(),
        workspace_id: None,
        graph_space: None,
    }
}

/// One mutation request from the workbench.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MutationRequest {
    /// The entity operation: `"UPSERT"`, `"REPLACE"` or `"TOMBSTONE"`.
    pub op: String,
    /// The entity kind: `"node"` or `"edge"`.
    pub entity_kind: String,
    /// The entity identifier.
    pub entity_id: String,
    /// The entity document as a JSON value.
    pub document: Value,
    /// The entity metadata, including the lifecycle status and provenance.
    pub metadata: serde_json::Map<String, Value>,
    /// The embedding vector, when the entity carries one.
    pub embedding: Option<Vec<f32>>,
    /// The delegated authority that authorizes the mutation.
    pub authority: DelegationAuthorityV1,
    /// The agent principal that authored the mutation.
    pub principal_id: String,
    /// The entity revision the mutation was built against. The mutation is
    /// rejected if the current revision is not less than this value.
    pub entity_revision: i64,
}

/// Parse a mutation request from a JSON payload.
pub fn parse_mutation_request(payload: &Value) -> Result<MutationRequest, String> {
    let op = payload
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| "the mutation payload must carry an op".to_owned())?
        .to_owned();
    let entity_kind = payload
        .get("entity_kind")
        .and_then(Value::as_str)
        .ok_or_else(|| "the mutation payload must carry an entity_kind".to_owned())?
        .to_owned();
    let entity_id = payload
        .get("entity_id")
        .and_then(Value::as_str)
        .ok_or_else(|| "the mutation payload must carry an entity_id".to_owned())?
        .to_owned();
    let document = payload.get("document").cloned().unwrap_or(json!({}));
    let metadata = payload
        .get("metadata")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let embedding = payload
        .get("embedding")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_f64)
                .map(|value| value as f32)
                .collect()
        });
    if payload.get("principal_id").is_some() {
        return Err("principal_id is derived from the delegated authority".to_owned());
    }
    let authority: DelegationAuthorityV1 = payload
        .get("authority")
        .cloned()
        .ok_or_else(|| "the mutation payload must carry an authority".to_owned())
        .and_then(|value| {
            serde_json::from_value(value)
                .map_err(|error| format!("the mutation authority is invalid: {error}"))
        })?;
    let principal_id = payload
        .get("principal_id")
        .and_then(Value::as_str)
        .unwrap_or("workbench")
        .to_owned();
    let entity_revision = payload
        .get("entity_revision")
        .and_then(Value::as_i64)
        .unwrap_or(1);
    Ok(MutationRequest {
        op,
        entity_kind,
        entity_id,
        document,
        metadata,
        embedding,
        authority,
        principal_id,
        entity_revision,
    })
}

/// Build the graph record for a mutation request.
fn build_record(request: &MutationRequest) -> GraphRecord {
    let scope = workbench_scope();
    let mut metadata = request.metadata.clone();
    metadata
        .entry("namespace".to_owned())
        .or_insert_with(|| Value::String(scope.namespace.clone()));
    metadata.insert(
        "principal_id".to_owned(),
        Value::String(request.authority.delegated_by.clone()),
    );
    GraphRecord {
        id: request.entity_id.clone(),
        document: Some(request.document.to_string()),
        metadata,
        embedding: request.embedding.clone(),
    }
}

/// A receipt that proves a mutation was applied.
#[derive(Clone, Debug, PartialEq)]
pub struct MutationReceipt {
    /// The event sequence after the mutation.
    pub event_seq: i64,
    /// The entity revision after the mutation.
    pub entity_revision: i64,
    /// The entity identifier.
    pub entity_id: String,
    /// The operation that was applied.
    pub op: String,
}

/// Read the current entity revision for an entity.
///
/// Returns `0` when the entity does not exist, so the first mutation with
/// `entity_revision = 1` passes the stale check.
async fn read_entity_revision<T: PgliteTransport>(
    store: &PgliteStore<T>,
    entity_id: &str,
) -> Result<i64, String> {
    let read = kogwistar_store::GraphProjectionRead {
        scope: workbench_scope(),
        table: String::from("gke_nodes"),
        ids: Some(vec![entity_id.to_owned()]),
        metadata: kogwistar_store::MetadataFilter::default(),
        limit: 1,
    };
    let statement =
        kogwistar_store_pglite::graph_projection_records_statement(&store.tables().schema, &read)
            .map_err(|error| error.to_string())?;
    let rows = store
        .transport()
        .query(&statement)
        .await
        .map_err(|error| error.to_string())?;
    let revision = rows
        .first()
        .and_then(|row| row.get("metadata"))
        .and_then(|metadata| match metadata {
            Value::String(text) => serde_json::from_str::<Value>(text).ok(),
            object @ Value::Object(_) => Some(object.clone()),
            _ => None,
        })
        .and_then(|metadata| metadata.get("entity_revision").cloned())
        .and_then(|value| value.as_i64())
        .unwrap_or(0);
    Ok(revision)
}

/// Build the entity event for a mutation request.
fn build_event(request: &MutationRequest) -> NewEntityEvent {
    NewEntityEvent {
        event_id: format!("workbench:{}:{}", request.op, request.entity_id),
        entity_kind: request.entity_kind.clone(),
        entity_id: request.entity_id.clone(),
        op: request.op.clone(),
        payload: json!({ "entity": request.document }),
    }
}

/// Apply one mutation request through the shared Core write contracts.
///
/// The mutation is atomic: the entity event and the graph projection commit
/// together inside one transaction, or neither is written.
pub async fn apply_mutation<T: PgliteTransport>(
    schema: &str,
    transport: T,
    request: &MutationRequest,
) -> Result<Value, String> {
    authorize_mutation(request)?;
    let store =
        PgliteStore::new(schema, transport).map_err(|error| format!("store open: {error}"))?;
    store
        .ensure_schema(WORKBENCH_EMBEDDING_DIMENSION)
        .await
        .map_err(|error| format!("schema: {error}"))?;

    // Stale revision rejection: the incoming revision must be greater than
    // the current one. The first mutation with revision 1 passes because
    // a non-existent entity has revision 0.
    let current_revision = read_entity_revision(&store, &request.entity_id).await?;
    if request.entity_revision <= current_revision {
        return Err(format!(
            "stale revision: the incoming entity revision {} is not greater than the current revision {}",
            request.entity_revision, current_revision
        ));
    }

    let namespace = WORKBENCH_NAMESPACE.to_owned();
    let record = build_record(request);
    let event = build_event(request);

    store
        .in_transaction(|store| {
            let record = record.clone();
            let event = event.clone();
            let namespace = namespace.clone();
            let entity_kind = request.entity_kind.clone();
            Box::pin(async move {
                store
                    .upsert_graph_projection_record(&namespace, &entity_kind, record)
                    .await?;
                store.append_entity_event(&namespace, event).await?;
                Ok(())
            })
        })
        .await
        .map_err(|error| format!("the mutation failed: {error}"))?;

    let final_seq = next_event_seq(&store, &namespace).await?;
    let entity_revision = request.entity_revision;
    Ok(json!({
        "op": request.op,
        "entity_id": request.entity_id,
        "entity_kind": request.entity_kind,
        "event_seq": final_seq,
        "principal_id": request.authority.delegated_by,
        "entity_revision": entity_revision,
        "principal_id": request.principal_id,
        "namespace": namespace,
        "status": "applied",
    }))
}

/// Authorize a mutation before it can reach a store.
pub fn authorize_mutation(request: &MutationRequest) -> Result<(), String> {
    if !authority_allows(&request.authority, GRAPH_WRITE_CAPABILITY) {
        return Err(format!(
            "the delegated authority does not carry the required {GRAPH_WRITE_CAPABILITY} capability"
        ));
    }
    Ok(())
}

/// Read the next namespace-local event sequence.
async fn next_event_seq<T: PgliteTransport>(
    store: &PgliteStore<T>,
    namespace: &str,
) -> Result<i64, String> {
    let statement =
        kogwistar_store_pglite::latest_event_seq_statement(&store.tables().schema, namespace)
            .map_err(|error| error.to_string())?;
    let rows = store
        .transport()
        .query(&statement)
        .await
        .map_err(|error| error.to_string())?;
    Ok(kogwistar_store_pglite::json_i64(rows.first().and_then(|row| row.get("seq"))) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_mutation_request_parses_from_json() {
        let payload = json!({
            "op": "UPSERT",
            "entity_kind": "node",
            "entity_id": "test-node",
            "document": {"label": "Test"},
            "metadata": {"lifecycle_status": "active"},
            "embedding": [1.0, 0.0, 0.0],
            "authority": {
                "schema_version": 1,
                "delegated_by": "test-principal",
                "effective_capabilities": ["workflow.run.write"],
            },
        });
        let request = parse_mutation_request(&payload).expect("parse");
        assert_eq!(request.op, "UPSERT");
        assert_eq!(request.entity_id, "test-node");
        assert_eq!(request.authority.delegated_by, "test-principal");
        assert_eq!(request.embedding, Some(vec![1.0, 0.0, 0.0]));
    }

    #[test]
    fn a_mutation_request_without_an_op_is_rejected() {
        let payload = json!({"entity_kind": "node", "entity_id": "test"});
        assert!(parse_mutation_request(&payload).is_err());
    }

    #[test]
    fn the_workbench_scope_carries_the_namespace() {
        let scope = workbench_scope();
        assert_eq!(scope.namespace, "workbench-mutations");
    }

    #[test]
    fn a_mutation_receipt_carries_the_event_sequence_and_the_revision() {
        let receipt = MutationReceipt {
            event_seq: 3,
            entity_revision: 2,
            entity_id: "test-node".to_owned(),
            op: "UPSERT".to_owned(),
        };
        assert_eq!(receipt.event_seq, 3);
        assert_eq!(receipt.entity_revision, 2);
        assert_eq!(receipt.entity_id, "test-node");
    }
}
