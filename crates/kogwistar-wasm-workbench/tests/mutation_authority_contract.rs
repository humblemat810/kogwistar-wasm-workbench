use std::collections::BTreeSet;

use kogwistar_contracts::DelegationAuthorityV1;
use kogwistar_wasm_workbench::authority as authority_api;
use kogwistar_wasm_workbench::mutation as mutation_api;
use serde_json::json;

const PARENT_JSON: &str = r#"{
  "schema_version": 1,
  "delegated_by": "agent:parent",
  "effective_capabilities": ["graph.read", "workflow.run.write"]
}"#;

fn capability_set(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn mutation_payload(authority: &DelegationAuthorityV1) -> serde_json::Value {
    json!({
        "op": "UPSERT",
        "entity_kind": "node",
        "entity_id": "authority-node",
        "document": {"label": "Authority node"},
        "metadata": {"lifecycle_status": "active"},
        "embedding": [1.0, 0.0, 0.0],
        "authority": authority,
    })
}

mod mutation {
    use super::*;

    pub mod tests {
        use super::*;

        #[test]
        fn a_mutation_requires_the_write_capability() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON).unwrap();
            let read_only = authority_api::derive_browser_authority(
                &parent,
                "browser:child",
                Some(&capability_set(&["graph.read"])),
            )
            .unwrap();
            let request = mutation_api::parse_mutation_request(&mutation_payload(&read_only))
                .expect("the mutation payload parses");
            let result = mutation_api::authorize_mutation(&request);
            assert!(result.is_err(), "the write capability must be required");
        }

        #[test]
        fn a_valid_authority_derives_the_principal() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON).unwrap();
            let authority = authority_api::derive_browser_authority(
                &parent,
                "browser:child",
                Some(&capability_set(&["workflow.run.write"])),
            )
            .unwrap();
            let request = mutation_api::parse_mutation_request(&mutation_payload(&authority))
                .expect("the mutation payload parses");
            mutation_api::authorize_mutation(&request).expect("the authority allows the write");
            assert_eq!(request.authority.delegated_by, "browser:child");

            let mut spoofed = mutation_payload(&authority);
            spoofed["principal_id"] = json!("spoofed-principal");
            assert!(
                mutation_api::parse_mutation_request(&spoofed).is_err(),
                "the principal must not be caller supplied"
            );
        }

        #[test]
        fn an_authority_without_the_write_capability_is_rejected_before_the_store() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON).unwrap();
            let read_only = authority_api::derive_browser_authority(
                &parent,
                "browser:child",
                Some(&capability_set(&["graph.read"])),
            )
            .unwrap();
            let request = mutation_api::parse_mutation_request(&mutation_payload(&read_only))
                .expect("the mutation payload parses");
            let reason = mutation_api::authorize_mutation(&request)
                .expect_err("the pre-store authority check must fail");
            assert!(reason.contains("workflow.run.write"));
        }
    }
}
