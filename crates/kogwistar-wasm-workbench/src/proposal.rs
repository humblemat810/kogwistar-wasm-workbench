//! The proposal, validate and confirm path.
//!
//! A proposal is a mutation payload produced by the LLM (or by a human) plus
//! a generation identifier and a context fingerprint. It shares the same Core
//! authority, the same validation, and the same write path as a direct
//! mutation: the only difference is that the payload came from the LLM.
//!
//! The generation identifier ties the proposal to the query and the region
//! set that produced it. The context fingerprint ties it to the cached region
//! state. A stale proposal from a different region set or a different query is
//! detectable and rejected.

use crate::authority::authority_allows;
use crate::generation::{ContextFingerprint, GenerationId};
use crate::mutation::{apply_mutation, parse_mutation_request, MutationRequest};
use kogwistar_store::GraphScope;
use kogwistar_store_pglite::transport::PgliteTransport;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The workbench namespace for proposal mutations.
pub const PROPOSAL_NAMESPACE: &str = "workbench-proposals";

/// A proposed graph change.
///
/// The payload is the same shape as a direct mutation request. The generation
/// identifier and the context fingerprint are metadata that make stale
/// proposals detectable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    /// The mutation payload.
    pub mutation: MutationRequest,
    /// The generation identifier that ties the proposal to the query.
    pub generation: GenerationId,
    /// The context fingerprint at the time the proposal was created.
    pub fingerprint: ContextFingerprint,
    /// The schema the proposal was built against.
    pub schema: String,
}

impl Proposal {
    /// Create a proposal from a mutation payload and the current context.
    ///
    /// The generation identifier is derived from the query text, the
    /// workspace and the region keys. The context fingerprint is derived from
    /// the region key set.
    pub fn create(
        mutation_payload: &Value,
        query_text: &str,
        workspace_id: &str,
        region_keys: &[String],
        schema: &str,
    ) -> Result<Self, String> {
        let generation = GenerationId::derive(query_text, workspace_id, region_keys);
        let fingerprint = ContextFingerprint::derive(region_keys);
        let mutation = parse_mutation_request(mutation_payload)?;
        Ok(Self {
            mutation,
            generation,
            fingerprint,
            schema: schema.to_owned(),
        })
    }

    /// Validate the proposal against the shared Core contracts.
    ///
    /// The validation checks that the mutation payload has the required
    /// fields, that the entity kind maps to a known projection table, and
    /// that the capabilities the proposal requests are within the caller's
    /// authority.
    pub fn validate(
        &self,
        caller_capabilities: &[String],
        requested_capabilities: &[String],
    ) -> Result<(), String> {
        // The entity kind must map to a known projection table.
        kogwistar_store::graph_projection_table(&self.mutation.entity_kind)
            .map_err(|error| error.to_string())?;

        // The caller must hold every capability the proposal requests.
        for capability in requested_capabilities {
            if !caller_capabilities.contains(capability) {
                return Err(format!(
                    "capability expansion: the proposal requests {capability:?} but the caller does not hold it"
                ));
            }
            if !authority_allows(&self.mutation.authority, capability) {
                return Err(format!(
                    "capability expansion: the delegated authority does not carry {capability:?}"
                ));
            }
        }

        // The entity identifier must not be empty.
        if self.mutation.entity_id.trim().is_empty() {
            return Err("the proposal entity identifier must not be empty".to_owned());
        }

        // The operation must be a known one.
        if !matches!(
            self.mutation.op.as_str(),
            "UPSERT" | "REPLACE" | "TOMBSTONE" | "ADD" | "DELETE"
        ) {
            return Err(format!(
                "unsupported entity operation {:?}",
                self.mutation.op
            ));
        }

        Ok(())
    }

    /// Whether the proposal is stale.
    ///
    /// A proposal is stale when its context fingerprint does not match the
    /// current fingerprint, meaning the region set changed after the proposal
    /// was created.
    pub fn is_stale(&self, current_fingerprint: &ContextFingerprint) -> bool {
        self.fingerprint != *current_fingerprint
    }
}

/// Confirm a proposal by applying it through the mutation path.
///
/// This is the same function the direct mutation path uses: the proposal does
/// not bypass the shared validation or the shared write contracts.
pub async fn confirm_proposal<T: PgliteTransport>(
    proposal: &Proposal,
    transport: T,
) -> Result<Value, String> {
    apply_mutation(&proposal.schema, transport, &proposal.mutation).await
}

/// The scope proposal mutations write into.
pub fn proposal_scope() -> GraphScope {
    GraphScope {
        namespace: PROPOSAL_NAMESPACE.to_owned(),
        workspace_id: None,
        graph_space: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn proposal_payload() -> Value {
        json!({
            "op": "UPSERT",
            "entity_kind": "node",
            "entity_id": "proposal-node",
            "document": {"label": "Proposed"},
            "metadata": {"lifecycle_status": "active", "provenance": {"source_uri": "urn:llm"}},
            "embedding": [1.0, 0.0, 0.0],
            "authority": {
                "schema_version": 1,
                "delegated_by": "llm-principal",
                "effective_capabilities": ["graph.read", "workflow.run.write"],
            },
        })
    }

    #[test]
    fn a_proposal_can_be_created_from_a_mutation_payload() {
        let proposal = Proposal::create(
            &proposal_payload(),
            "what nodes exist?",
            "test-workspace",
            &["region-a".to_owned()],
            "test_schema",
        )
        .expect("create proposal");
        assert_eq!(proposal.mutation.entity_id, "proposal-node");
        assert_eq!(proposal.mutation.op, "UPSERT");
        assert!(
            !proposal.generation.as_hex().is_empty(),
            "the generation identifier must be set"
        );
        assert!(
            !proposal.fingerprint.as_hex().is_empty(),
            "the context fingerprint must be set"
        );
    }

    #[test]
    fn a_proposal_validates_against_the_core_contracts() {
        let proposal = Proposal::create(
            &proposal_payload(),
            "what nodes exist?",
            "test-workspace",
            &["region-a".to_owned()],
            "test_schema",
        )
        .expect("create proposal");
        let result = proposal.validate(
            &["graph.read".to_owned(), "workflow.run.write".to_owned()],
            &["workflow.run.write".to_owned()],
        );
        assert!(result.is_ok(), "the proposal must validate: {result:?}");
    }

    #[test]
    fn a_proposal_with_a_capability_expansion_is_rejected() {
        let proposal = Proposal::create(
            &proposal_payload(),
            "what nodes exist?",
            "test-workspace",
            &["region-a".to_owned()],
            "test_schema",
        )
        .expect("create proposal");
        let result = proposal.validate(&["graph.read".to_owned()], &["graph.write".to_owned()]);
        assert!(
            result.is_err(),
            "a capability expansion must be rejected: {result:?}"
        );
    }

    #[test]
    fn a_proposal_with_an_empty_entity_id_is_rejected() {
        let payload = json!({
            "op": "UPSERT",
            "entity_kind": "node",
            "entity_id": "",
            "document": {},
            "authority": {
                "schema_version": 1,
                "delegated_by": "llm-principal",
                "effective_capabilities": ["workflow.run.write"],
            },
        });
        let proposal = Proposal::create(
            &payload,
            "what nodes exist?",
            "test-workspace",
            &[],
            "test_schema",
        )
        .expect("create proposal");
        let result = proposal.validate(&["graph.read".to_owned()], &[]);
        assert!(
            result.is_err(),
            "an empty entity identifier must be rejected: {result:?}"
        );
    }

    #[test]
    fn a_proposal_with_an_unknown_operation_is_rejected() {
        let payload = json!({
            "op": "EXPLODE",
            "entity_kind": "node",
            "entity_id": "test",
            "document": {},
            "authority": {
                "schema_version": 1,
                "delegated_by": "llm-principal",
                "effective_capabilities": ["workflow.run.write"],
            },
        });
        let proposal = Proposal::create(
            &payload,
            "what nodes exist?",
            "test-workspace",
            &[],
            "test_schema",
        )
        .expect("create proposal");
        let result = proposal.validate(&["graph.read".to_owned()], &[]);
        assert!(
            result.is_err(),
            "an unknown operation must be rejected: {result:?}"
        );
    }

    #[test]
    fn a_stale_proposal_is_rejected() {
        let proposal = Proposal::create(
            &proposal_payload(),
            "what nodes exist?",
            "test-workspace",
            &["region-a".to_owned()],
            "test_schema",
        )
        .expect("create proposal");
        let current = ContextFingerprint::derive(&["region-b".to_owned()]);
        assert!(
            proposal.is_stale(&current),
            "a proposal from a different region set must be stale"
        );
        let same = ContextFingerprint::derive(&["region-a".to_owned()]);
        assert!(
            !proposal.is_stale(&same),
            "a proposal from the same region set must not be stale"
        );
    }

    #[test]
    fn the_generation_identifier_is_deterministic_for_the_same_triple() {
        let a = GenerationId::derive("query", "ws", &["r1".to_owned()]);
        let b = GenerationId::derive("query", "ws", &["r1".to_owned()]);
        assert_eq!(a, b);
        let c = GenerationId::derive("different", "ws", &["r1".to_owned()]);
        assert_ne!(a, c);
    }
}
