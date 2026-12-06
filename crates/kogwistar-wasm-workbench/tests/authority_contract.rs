use std::collections::BTreeSet;

use kogwistar_wasm_workbench::authority as authority_api;

const PARENT_JSON: &str = r#"{
  "schema_version": 1,
  "delegated_by": "agent:parent",
  "effective_capabilities": ["graph.read", "workflow.run.write"]
}"#;

fn capability_set(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

mod authority {
    use super::*;

    pub mod tests {
        use super::*;

        #[test]
        fn a_parent_authority_round_trips() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON)
                .expect("the shared parent authority parses");
            assert_eq!(parent.schema_version, 1);
            assert_eq!(parent.delegated_by, "agent:parent");
            assert_eq!(
                parent.effective_capabilities,
                vec!["graph.read", "workflow.run.write"]
            );
        }

        #[test]
        fn an_equal_child_authority_is_derived() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON).unwrap();
            let child = authority_api::derive_browser_authority(
                &parent,
                "browser:child",
                Some(&capability_set(&["graph.read", "workflow.run.write"])),
            )
            .expect("an equal child authority");
            assert_eq!(child.delegated_by, "browser:child");
            assert_eq!(child.effective_capabilities, parent.effective_capabilities);
        }

        #[test]
        fn a_narrower_child_authority_is_derived() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON).unwrap();
            let child = authority_api::derive_browser_authority(
                &parent,
                "browser:child",
                Some(&capability_set(&["graph.read"])),
            )
            .expect("a narrower child authority");
            assert_eq!(child.effective_capabilities, vec!["graph.read"]);
        }

        #[test]
        fn a_capability_expansion_is_rejected() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON).unwrap();
            let result = authority_api::derive_browser_authority(
                &parent,
                "browser:child",
                Some(&capability_set(&["service.manage"])),
            );
            assert!(result.is_err(), "the browser must not expand authority");
        }

        #[test]
        fn an_empty_delegating_subject_is_rejected() {
            let parent = authority_api::parse_parent_authority(PARENT_JSON).unwrap();
            let result = authority_api::derive_browser_authority(
                &parent,
                "",
                Some(&capability_set(&["graph.read"])),
            );
            assert!(result.is_err(), "the browser child subject must be named");
        }
    }
}
