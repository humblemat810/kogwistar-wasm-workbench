//! The search lanes.
//!
//! A lane is a named search kind. The lane determines which transport method
//! the workbench calls: the lexical lane searches document text through the
//! Core full-text contract, the semantic lane searches embeddings through the
//! Core vector query contract. The lane is application state, not a search
//! implementation: both lanes call the shared Core contracts.

/// The search lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchLane {
    /// Search document text through the Core full-text contract.
    Lexical,
    /// Search embeddings through the Core vector query contract.
    Semantic,
}

/// A search query that the workbench sends to the store.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchQuery {
    /// The workspace the search runs in.
    pub workspace_id: String,
    /// The query text.
    pub query_text: String,
    /// The lane that determines which Core contract handles the query.
    pub lane: SearchLane,
    /// The maximum number of results.
    pub limit: usize,
}

/// The dispatch target for a search lane.
///
/// The workbench calls this to send a query to the store through the lane's
/// transport method. The trait is application state, not a search
/// implementation: the results come from Core.
pub trait SearchLaneDispatch {
    /// Run a lexical search through the Core full-text contract.
    fn dispatch_lexical(
        &self,
        query: &SearchQuery,
    ) -> Result<Vec<SearchLaneResult>, SearchLaneError>;

    /// Run a semantic search through the Core vector query contract.
    fn dispatch_semantic(
        &self,
        query: &SearchQuery,
    ) -> Result<Vec<SearchLaneResult>, SearchLaneError>;

    /// Dispatch a query through its lane.
    fn dispatch(&self, query: &SearchQuery) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
        match query.lane {
            SearchLane::Lexical => self.dispatch_lexical(query),
            SearchLane::Semantic => self.dispatch_semantic(query),
        }
    }
}

/// One search result.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchLaneResult {
    /// The entity identifier.
    pub entity_id: String,
    /// The label.
    pub label: String,
    /// The distance or score from the store.
    pub score: f64,
}

/// A search lane error.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SearchLaneError {
    #[error("the workspace id is required")]
    MissingWorkspace,
    #[error("the query text is required")]
    MissingQueryText,
    #[error("the store rejected the query: {0}")]
    Store(String),
}

/// Validate a search query before dispatching.
pub fn validate_query(query: &SearchQuery) -> Result<(), SearchLaneError> {
    if query.workspace_id.trim().is_empty() {
        return Err(SearchLaneError::MissingWorkspace);
    }
    if query.query_text.trim().is_empty() {
        return Err(SearchLaneError::MissingQueryText);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(lane: SearchLane) -> SearchQuery {
        SearchQuery {
            workspace_id: "ws".to_owned(),
            query_text: "hello".to_owned(),
            lane,
            limit: 5,
        }
    }

    #[test]
    fn the_lexical_lane_dispatches_to_the_lexical_method() {
        struct Probe {
            lexical: std::sync::atomic::AtomicBool,
            semantic: std::sync::atomic::AtomicBool,
        }
        impl SearchLaneDispatch for Probe {
            fn dispatch_lexical(
                &self,
                _query: &SearchQuery,
            ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
                self.lexical
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(Vec::new())
            }
            fn dispatch_semantic(
                &self,
                _query: &SearchQuery,
            ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
                self.semantic
                    .store(true, std::sync::atomic::Ordering::SeqCst);
                Ok(Vec::new())
            }
        }
        let probe = Probe {
            lexical: std::sync::atomic::AtomicBool::new(false),
            semantic: std::sync::atomic::AtomicBool::new(false),
        };
        probe
            .dispatch(&query(SearchLane::Lexical))
            .expect("dispatch");
        assert!(probe.lexical.load(std::sync::atomic::Ordering::SeqCst));
        assert!(!probe.semantic.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn the_semantic_lane_dispatches_to_the_semantic_method() {
        struct Probe;
        impl SearchLaneDispatch for Probe {
            fn dispatch_lexical(
                &self,
                _query: &SearchQuery,
            ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
                panic!("the lexical method must not be called from the semantic lane");
            }
            fn dispatch_semantic(
                &self,
                _query: &SearchQuery,
            ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
                Ok(Vec::new())
            }
        }
        Probe
            .dispatch(&query(SearchLane::Semantic))
            .expect("dispatch");
    }

    #[test]
    fn a_blank_workspace_id_is_rejected() {
        let mut q = query(SearchLane::Lexical);
        q.workspace_id = " ".to_owned();
        assert_eq!(validate_query(&q), Err(SearchLaneError::MissingWorkspace));
    }

    #[test]
    fn a_blank_query_text_is_rejected() {
        let mut q = query(SearchLane::Semantic);
        q.query_text = String::new();
        assert_eq!(validate_query(&q), Err(SearchLaneError::MissingQueryText));
    }
}
