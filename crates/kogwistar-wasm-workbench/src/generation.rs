//! The generation contract.
//!
//! A generation ties a search result set to a query, a workspace and a
//! region set. A generation identifier is deterministic for the same triple,
//! so stale results from an earlier generation are detectable. Cancellation is
//! per generation: cancelling one does not cancel another.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// A generation identifier.
///
/// It is a hash over the query text, the workspace id and the region key set,
/// so the same triple always produces the same identifier.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GenerationId(String);

impl GenerationId {
    /// Derive a generation identifier from its inputs.
    pub fn derive(query_text: &str, workspace_id: &str, region_keys: &[String]) -> Self {
        let canonical = serde_json::json!({
            "query": query_text,
            "workspace": workspace_id,
            "regions": region_keys,
        });
        let canonical = serde_json::to_string(&canonical).unwrap_or_default();
        let digest = Sha256::digest(canonical.as_bytes());
        Self(
            digest[..16]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        )
    }

    /// The identifier as a hex string.
    pub fn as_hex(&self) -> &str {
        &self.0
    }
}

/// A context fingerprint that tracks the cached region state.
///
/// The fingerprint changes when a region key is added or removed, so a stale
/// result set from a different region set is detectable.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContextFingerprint(String);

impl ContextFingerprint {
    /// Derive a fingerprint from the region key set.
    pub fn derive(region_keys: &[String]) -> Self {
        let mut sorted = region_keys.to_vec();
        sorted.sort();
        let canonical = serde_json::json!({ "regions": sorted });
        let canonical = serde_json::to_string(&canonical).unwrap_or_default();
        let digest = Sha256::digest(canonical.as_bytes());
        Self(
            digest[..16]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
        )
    }

    /// The fingerprint as a hex string.
    pub fn as_hex(&self) -> &str {
        &self.0
    }
}

/// A generation cancellation registry.
///
/// Each generation is cancelled independently. Cancelling one generation does
/// not affect any other.
#[derive(Clone, Debug, Default)]
pub struct GenerationCancellations {
    cancelled: std::collections::BTreeSet<String>,
}

impl GenerationCancellations {
    /// Create an empty cancellation registry.
    pub fn new() -> Self {
        Self::default()
    }

    /// Cancel one generation.
    pub fn cancel(&mut self, id: &GenerationId) {
        self.cancelled.insert(id.as_hex().to_owned());
    }

    /// Report whether a generation is cancelled.
    pub fn is_cancelled(&self, id: &GenerationId) -> bool {
        self.cancelled.contains(id.as_hex())
    }

    /// Cancel a generation from a JSON payload.
    pub fn cancel_from_json(&mut self, payload: &Value) {
        if let Some(hex) = payload.get("generation_id").and_then(Value::as_str) {
            self.cancelled.insert(hex.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const Q1: &str = "how does the graph work";
    const WS: &str = "ws-1";

    #[test]
    fn the_generation_id_is_stable_for_the_same_inputs() {
        let a = GenerationId::derive(Q1, WS, &["region-a".to_owned()]);
        let b = GenerationId::derive(Q1, WS, &["region-a".to_owned()]);
        assert_eq!(a, b, "the same triple must produce the same identifier");
    }

    #[test]
    fn the_generation_id_changes_with_the_query() {
        let a = GenerationId::derive(Q1, WS, &[]);
        let b = GenerationId::derive("different query", WS, &[]);
        assert_ne!(
            a, b,
            "a different query must produce a different identifier"
        );
    }

    #[test]
    fn the_generation_id_changes_with_the_workspace() {
        let a = GenerationId::derive(Q1, WS, &[]);
        let b = GenerationId::derive(Q1, "ws-2", &[]);
        assert_ne!(
            a, b,
            "a different workspace must produce a different identifier"
        );
    }

    #[test]
    fn the_generation_id_changes_with_the_region_set() {
        let a = GenerationId::derive(Q1, WS, &["region-a".to_owned()]);
        let b = GenerationId::derive(Q1, WS, &["region-b".to_owned()]);
        assert_ne!(
            a, b,
            "a different region set must produce a different identifier"
        );
    }

    #[test]
    fn cancelling_one_generation_does_not_affect_another() {
        let a = GenerationId::derive("query-a", WS, &[]);
        let b = GenerationId::derive("query-b", WS, &[]);
        let mut cancellations = GenerationCancellations::new();
        cancellations.cancel(&a);
        assert!(cancellations.is_cancelled(&a));
        assert!(!cancellations.is_cancelled(&b));
    }

    #[test]
    fn the_context_fingerprint_changes_with_the_region_set() {
        let a = ContextFingerprint::derive(&["region-a".to_owned()]);
        let b = ContextFingerprint::derive(&["region-a".to_owned(), "region-b".to_owned()]);
        assert_ne!(
            a, b,
            "a different region set must produce a different fingerprint"
        );
    }

    #[test]
    fn the_context_fingerprint_is_stable_for_the_same_region_set() {
        let a = ContextFingerprint::derive(&["region-b".to_owned(), "region-a".to_owned()]);
        let b = ContextFingerprint::derive(&["region-a".to_owned(), "region-b".to_owned()]);
        assert_eq!(
            a, b,
            "the fingerprint must be stable regardless of insertion order"
        );
    }

    #[test]
    fn cancelling_from_a_json_payload_works() {
        let id = GenerationId::derive("query", WS, &[]);
        let mut cancellations = GenerationCancellations::new();
        let payload = serde_json::json!({ "generation_id": id.as_hex() });
        cancellations.cancel_from_json(&payload);
        assert!(cancellations.is_cancelled(&id));
    }
}
