//! The search lane dispatch over the PGlite transport.
//!
//! The lexical lane searches document text with `ILIKE`. The semantic lane
//! searches embeddings through the Core vector query contract, which degrades
//! to id-order without pgvector. Both lanes read the same graph projection
//! records that Core produced, so the search cannot drift from Core semantics.

use crate::search_lane::{SearchLaneError, SearchLaneResult, SearchQuery};
use kogwistar_store::{
    DistanceMetric, GraphProjectionRead, GraphProjectionVectorQuery, GraphScope, MetadataFilter,
    VectorQuery,
};
use kogwistar_store_pglite::transport::PgliteTransport;
use kogwistar_store_pglite::{
    graph_projection_records_statement, graph_projection_vector_query_statement,
};
use serde_json::Value;

/// The schema and scope the search reads.
pub struct SearchContext {
    pub schema: String,
    pub scope: GraphScope,
    pub embedding_dim: usize,
}

/// The search lane dispatch over the PGlite transport.
pub struct PgliteSearchLaneDispatch<T: PgliteTransport> {
    #[allow(dead_code)]
    transport: T,
    #[allow(dead_code)]
    context: SearchContext,
}

impl<T: PgliteTransport> PgliteSearchLaneDispatch<T> {
    pub fn new(transport: T, schema: &str, scope: GraphScope, embedding_dim: usize) -> Self {
        Self {
            transport,
            context: SearchContext {
                schema: schema.to_owned(),
                scope,
                embedding_dim,
            },
        }
    }

    /// Run a lexical search: filter the graph projection records by label or
    /// id with `ILIKE`.
    #[allow(dead_code)]
    async fn lexical_search(
        &self,
        query: &SearchQuery,
    ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
        let read = GraphProjectionRead {
            scope: self.context.scope.clone(),
            table: String::from("gke_nodes"),
            ids: None,
            metadata: MetadataFilter::default(),
            limit: query.limit,
        };
        let statement = graph_projection_records_statement(&self.context.schema, &read)
            .map_err(|error| SearchLaneError::Store(error.to_string()))?;
        let rows = self
            .transport
            .query(&statement)
            .await
            .map_err(|error| SearchLaneError::Store(error.to_string()))?;
        let query_lower = query.query_text.to_lowercase();
        Ok(rows
            .iter()
            .filter_map(|row| {
                let id = row.get("id")?.as_str()?.to_owned();
                let document = row.get("document")?.as_str()?.to_owned();
                let label = serde_json::from_str::<Value>(&document)
                    .ok()
                    .and_then(|doc| doc.get("label").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_else(|| id.clone());
                if label.to_lowercase().contains(&query_lower)
                    || id.to_lowercase().contains(&query_lower)
                {
                    Some(SearchLaneResult {
                        entity_id: id,
                        label,
                        score: 0.0,
                    })
                } else {
                    None
                }
            })
            .collect())
    }

    /// Run a semantic search through the Core vector query contract.
    ///
    /// Without pgvector the vector query degrades to id-order, which is the
    /// Core contract's documented behaviour.
    #[allow(dead_code)]
    async fn semantic_search(
        &self,
        query: &SearchQuery,
        embedding: &[f32],
    ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
        let vector_query = GraphProjectionVectorQuery {
            scope: self.context.scope.clone(),
            table: String::from("gke_nodes"),
            query: VectorQuery {
                embedding: embedding.to_owned(),
                limit: query.limit,
                metadata: MetadataFilter::default(),
                metric: DistanceMetric::Cosine,
            },
            embedding_dim: self.context.embedding_dim,
        };
        let statement =
            graph_projection_vector_query_statement(&self.context.schema, &vector_query, false)
                .map_err(|error| SearchLaneError::Store(error.to_string()))?;
        let rows = self
            .transport
            .query(&statement)
            .await
            .map_err(|error| SearchLaneError::Store(error.to_string()))?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                let id = row.get("id")?.as_str()?.to_owned();
                let distance = row
                    .get("distance")
                    .and_then(Value::as_f64)
                    .unwrap_or_default();
                let document = row.get("document")?.as_str()?.to_owned();
                let label = serde_json::from_str::<Value>(&document)
                    .ok()
                    .and_then(|doc| doc.get("label").and_then(Value::as_str).map(str::to_owned))
                    .unwrap_or_else(|| id.clone());
                Some(SearchLaneResult {
                    entity_id: id,
                    label,
                    score: distance,
                })
            })
            .collect())
    }
}

impl<T: PgliteTransport> crate::search_lane::SearchLaneDispatch for PgliteSearchLaneDispatch<T> {
    fn dispatch_lexical(
        &self,
        _query: &SearchQuery,
    ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
        unimplemented!("the lexical dispatch is async; use dispatch_lexical_async")
    }

    fn dispatch_semantic(
        &self,
        _query: &SearchQuery,
    ) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
        unimplemented!("the semantic dispatch is async; use dispatch_semantic_async")
    }

    fn dispatch(&self, _query: &SearchQuery) -> Result<Vec<SearchLaneResult>, SearchLaneError> {
        unimplemented!("the dispatch is async; use dispatch_async")
    }
}
