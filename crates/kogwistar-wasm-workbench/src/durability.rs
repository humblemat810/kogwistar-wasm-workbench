use kogwistar_store::{
    DistanceMetric, EventReadStore, GraphMutationStore, GraphProjectionRead,
    GraphProjectionVectorQuery, GraphRecord, MetadataFilter, VectorMatch, VectorQuery,
};
use kogwistar_store_pglite::store::PgliteStore;
use kogwistar_store_pglite::transport::PgliteTransport;
use kogwistar_store_pglite::{PgliteSqlError, Statement};
use serde_json::json;
use serde_json::{Map, Value};
use std::future::Future;

use crate::mutation::MutationRequest;

use crate::mutation::{workbench_scope, WORKBENCH_EMBEDDING_DIMENSION, WORKBENCH_NAMESPACE};

pub struct EventAppendFailure<T> {
    inner: T,
}

impl<T> EventAppendFailure<T> {
    pub fn new(inner: T) -> Self {
        Self { inner }
    }
}

impl<T: PgliteTransport> PgliteTransport for EventAppendFailure<T> {
    fn query(
        &self,
        statement: &Statement,
    ) -> impl Future<Output = Result<Vec<Map<String, Value>>, PgliteSqlError>> + Send {
        let reject = statement.sql.trim_start().starts_with("INSERT INTO")
            && statement.sql.contains("entity_events");
        let delegated = self.inner.query(statement);
        async move {
            if reject {
                Err(PgliteSqlError::Contract(String::from(
                    "injected event append failure",
                )))
            } else {
                delegated.await
            }
        }
    }

    fn exec(&self, sql: &str) -> impl Future<Output = Result<(), PgliteSqlError>> + Send {
        self.inner.exec(sql)
    }
}

pub async fn apply_mutation_with_event_failure<T: PgliteTransport>(
    schema: &str,
    transport: T,
    request: &MutationRequest,
) -> Result<Value, String> {
    crate::mutation::apply_mutation(schema, EventAppendFailure::new(transport), request).await
}

pub fn format_durability_report(
    mut records: Vec<GraphRecord>,
    event_seq: i64,
    mut vector_matches: Vec<VectorMatch>,
) -> Value {
    records.sort_by(|left, right| left.id.cmp(&right.id));
    vector_matches.sort_by(|left, right| left.record.id.cmp(&right.record.id));
    let records: Vec<Value> = records
        .into_iter()
        .map(|record| {
            let document = record
                .document
                .as_deref()
                .and_then(|text| serde_json::from_str::<Value>(text).ok())
                .or(record.document.map(Value::String))
                .unwrap_or(Value::Null);
            json!({
                "id": record.id,
                "document": document,
                "metadata": Value::Object(record.metadata),
                "embedding": record.embedding,
            })
        })
        .collect();
    let vector_ids: Vec<String> = vector_matches
        .iter()
        .map(|matched| matched.record.id.clone())
        .collect();
    let vector_distances: Vec<f64> = vector_matches
        .iter()
        .map(|matched| matched.distance)
        .collect();
    json!({
        "event_seq": event_seq,
        "records": records,
        "vector": {
            "ids": vector_ids,
            "distances": vector_distances,
            "mode": "pglite_id_order_fallback",
        },
    })
}

pub async fn read_durability_report<T: PgliteTransport>(
    schema: &str,
    transport: T,
    entity_ids: Vec<String>,
) -> Result<Value, String> {
    let store = PgliteStore::new(schema, transport).map_err(|error| error.to_string())?;
    store
        .ensure_schema(WORKBENCH_EMBEDDING_DIMENSION)
        .await
        .map_err(|error| error.to_string())?;
    let records = store
        .graph_projection_records(GraphProjectionRead {
            scope: workbench_scope(),
            table: String::from("gke_nodes"),
            ids: Some(entity_ids),
            metadata: MetadataFilter::default(),
            limit: 100,
        })
        .await
        .map_err(|error| error.to_string())?;
    let mut active = MetadataFilter::default();
    active.equals.insert(
        String::from("lifecycle_status"),
        Value::String(String::from("active")),
    );
    let vector_matches = store
        .graph_projection_vector_query(GraphProjectionVectorQuery {
            scope: workbench_scope(),
            table: String::from("gke_nodes"),
            query: VectorQuery {
                embedding: vec![1.0, 0.0, 0.0],
                limit: 100,
                metadata: active,
                metric: DistanceMetric::Cosine,
            },
            embedding_dim: WORKBENCH_EMBEDDING_DIMENSION,
        })
        .await
        .map_err(|error| error.to_string())?;
    let event_seq = store
        .latest_event_seq(WORKBENCH_NAMESPACE)
        .await
        .map_err(|error| error.to_string())?;
    Ok(format_durability_report(records, event_seq, vector_matches))
}

#[cfg(test)]
mod tests {
    use kogwistar_store::{GraphRecord, VectorMatch};
    use kogwistar_store_pglite::transport::PgliteTransport;
    use kogwistar_store_pglite::{PgliteSqlError, Statement};
    use serde_json::{json, Map};
    use std::future::Future;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct RecordingTransport {
        statements: Arc<Mutex<Vec<String>>>,
    }

    impl PgliteTransport for RecordingTransport {
        async fn query(
            &self,
            _statement: &Statement,
        ) -> Result<Vec<Map<String, serde_json::Value>>, PgliteSqlError> {
            Ok(Vec::new())
        }

        fn exec(&self, sql: &str) -> impl Future<Output = Result<(), PgliteSqlError>> + Send {
            let statements = self.statements.clone();
            let sql = sql.to_owned();
            async move {
                statements.lock().expect("statement lock").push(sql);
                Ok(())
            }
        }
    }

    #[tokio::test]
    async fn the_event_failure_adapter_only_rejects_event_appends() {
        let transport = RecordingTransport::default();
        let adapter = super::EventAppendFailure::new(transport.clone());
        adapter
            .exec("UPDATE nodes SET document = $1")
            .await
            .expect("projection delegates");
        let error = adapter
            .query(&Statement {
                sql: String::from("INSERT INTO durability.entity_events(namespace, seq, event_id, entity_kind, entity_id, op, payload_json) VALUES ($1, $2, $3, $4, $5, $6, $7)"),
                params: Vec::new(),
            })
            .await
            .expect_err("event append fails");
        assert!(error.to_string().contains("injected event append failure"));
        adapter.exec("ROLLBACK").await.expect("rollback delegates");
        assert_eq!(
            transport.statements.lock().expect("statement lock").len(),
            2
        );
    }

    #[test]
    fn the_report_preserves_records_and_vector_evidence() {
        let mut metadata = Map::new();
        metadata.insert(String::from("lifecycle_status"), json!("active"));
        let record = GraphRecord {
            id: String::from("durable-node"),
            document: Some(json!({"label": "Original"}).to_string()),
            metadata,
            embedding: Some(vec![1.0, 0.0, 0.0]),
        };
        let report = super::format_durability_report(
            vec![record.clone()],
            7,
            vec![VectorMatch {
                record,
                distance: 0.0,
            }],
        );
        assert_eq!(report["event_seq"], 7);
        assert_eq!(report["records"][0]["document"]["label"], "Original");
        assert_eq!(
            report["records"][0]["metadata"]["lifecycle_status"],
            "active"
        );
        assert_eq!(report["records"][0]["embedding"], json!([1.0, 0.0, 0.0]));
        assert_eq!(report["vector"]["ids"], json!(["durable-node"]));
        assert_eq!(report["vector"]["distances"], json!([0.0]));
        assert_eq!(report["vector"]["mode"], "pglite_id_order_fallback");
    }
}
