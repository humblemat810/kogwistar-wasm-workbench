//! Browser delegation authority derived from the shared Core contract.

use kogwistar_contracts::{
    attenuate_capabilities, DelegationAuthorityV1, DELEGATION_AUTHORITY_SCHEMA_VERSION,
};
use std::collections::BTreeSet;

/// The capability required by the browser graph-mutation path.
pub const GRAPH_WRITE_CAPABILITY: &str = "workflow.run.write";

/// Parse an effect-owner parent authority from its shared JSON contract.
pub fn parse_parent_authority(payload: &str) -> Result<DelegationAuthorityV1, String> {
    let authority: DelegationAuthorityV1 = serde_json::from_str(payload)
        .map_err(|error| format!("invalid delegation authority: {error}"))?;
    if authority.schema_version != DELEGATION_AUTHORITY_SCHEMA_VERSION {
        return Err(format!(
            "unsupported delegation authority schema version {}",
            authority.schema_version
        ));
    }
    Ok(authority)
}

/// Derive an equal-or-narrower child authority from an effect-owner parent.
pub fn derive_browser_authority(
    parent: &DelegationAuthorityV1,
    delegated_by: &str,
    requested: Option<&BTreeSet<String>>,
) -> Result<DelegationAuthorityV1, String> {
    if parent.schema_version != DELEGATION_AUTHORITY_SCHEMA_VERSION {
        return Err(format!(
            "unsupported delegation authority schema version {}",
            parent.schema_version
        ));
    }
    if delegated_by.trim().is_empty() {
        return Err("delegated_by must be a non-empty subject".to_owned());
    }
    let parent_capabilities = parent
        .effective_capabilities
        .iter()
        .cloned()
        .collect::<BTreeSet<String>>();
    let effective_capabilities = attenuate_capabilities(&parent_capabilities, requested)
        .map_err(|error| error.to_string())?;
    DelegationAuthorityV1::new(delegated_by, &effective_capabilities)
        .map_err(|error| error.to_string())
}

/// Whether an authority carries one capability.
pub fn authority_allows(authority: &DelegationAuthorityV1, capability: &str) -> bool {
    authority
        .effective_capabilities
        .iter()
        .any(|candidate| candidate == capability)
}
