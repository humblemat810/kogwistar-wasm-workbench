//! The HTML fragment contract.
//!
//! HTMX's contract is that a server returns an HTML fragment and the browser
//! swaps it into the page. This module is that server, inside the browser: a
//! route registry that turns a request into a fragment.
//!
//! The fragments are rendered by the shared Rust code, so the browser stack and
//! the server stack produce the same markup for the same contract. Nothing
//! here reimplements a domain semantic; it only renders what the shared
//! crates already decided.

use kogwistar_store::{GraphProjectionRead, GraphScope, MetadataFilter};
use kogwistar_store_pglite::transport::PgliteTransport;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::transport::PgliteWasmTransport;

/// The scope the browser graph fragments read.
pub const BROWSER_GRAPH_NAMESPACE: &str = "pglite-workflow-graph";

/// The schema the browser graph fragments read.
pub const BROWSER_GRAPH_SCHEMA: &str = "pglite_proof";

/// A fragment request, shaped like the HTMX request that produced it.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FragmentRequest {
    /// The route the request targets.
    pub route: String,
    /// The HTTP method the request used.
    #[serde(default = "default_method")]
    pub method: String,
    /// The request parameters, from the path, the query and the form body.
    #[serde(default)]
    pub params: Map<String, Value>,
}

fn default_method() -> String {
    String::from("GET")
}

impl FragmentRequest {
    /// Build a request for a route.
    pub fn get(route: &str) -> Self {
        Self {
            route: route.to_owned(),
            method: default_method(),
            params: Map::new(),
        }
    }

    /// Build a request with parameters.
    pub fn with_params(route: &str, params: Map<String, Value>) -> Self {
        Self {
            route: route.to_owned(),
            method: default_method(),
            params,
        }
    }

    /// Read one parameter.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).and_then(Value::as_str)
    }
}

/// A fragment response.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FragmentResponse {
    /// The status the server would have returned.
    pub status: u16,
    /// The HTML fragment the browser swaps in.
    pub html: String,
    /// The out-of-band swaps the fragment carries.
    ///
    /// HTMX reads these out of the markup itself, so the browser renders them
    /// the same way the server-rendered app does.
    #[serde(default)]
    pub out_of_band: Vec<Value>,
}

impl FragmentResponse {
    /// A successful fragment.
    pub fn ok(html: impl Into<String>) -> Self {
        Self {
            status: 200,
            html: html.into(),
            out_of_band: Vec::new(),
        }
    }

    /// A fragment that reports a failure.
    pub fn error(status: u16, message: &str) -> Self {
        Self {
            status,
            html: format!(
                "<div class=\"fragment-error\" data-status=\"{status}\">{}</div>",
                escape_html(message)
            ),
            out_of_band: Vec::new(),
        }
    }
}

/// The future one fragment route returns.
pub type FragmentFuture = Pin<Box<dyn Future<Output = Result<String, String>> + Send>>;

/// The handler for one fragment route.
///
/// The handler owns the request, so a route can await the database without
/// borrowing from the dispatcher.
pub type FragmentHandler = Arc<dyn Fn(FragmentRequest) -> FragmentFuture + Send + Sync>;

/// The fragment routes the browser stack serves.
#[derive(Clone, Default)]
pub struct FragmentRouter {
    routes: BTreeMap<String, FragmentHandler>,
}

impl FragmentRouter {
    /// Build an empty router.
    pub fn new() -> Self {
        Self {
            routes: BTreeMap::new(),
        }
    }

    /// Register a route.
    pub fn register(&mut self, route: &str, handler: FragmentHandler) {
        self.routes.insert(route.to_owned(), handler);
    }

    /// The registered routes.
    pub fn routes(&self) -> Vec<String> {
        self.routes.keys().cloned().collect()
    }

    /// Dispatch a request.
    pub async fn dispatch(&self, request: FragmentRequest) -> FragmentResponse {
        let Some(handler) = self.routes.get(&request.route).cloned() else {
            return FragmentResponse::error(404, &format!("unknown route: {}", request.route));
        };
        match handler(request).await {
            Ok(html) => FragmentResponse::ok(html),
            Err(message) => FragmentResponse::error(500, &message),
        }
    }
}

/// Escape a value for HTML text content.
pub fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// Build the router the browser stack serves.
///
/// The routes read the bound PGlite database through the shared transport, so
/// the fragments carry real graph state rather than placeholders.
pub fn browser_router() -> FragmentRouter {
    let mut router = FragmentRouter::new();

    router.register(
        "/fragment/health",
        Arc::new(|request: FragmentRequest| {
            Box::pin(async move {
                Ok(format!(
                    "<div class=\"fragment-health\" data-route=\"{}\" data-method=\"{}\">\
                     the wasm fragment router is serving the browser</div>",
                    escape_html(&request.route),
                    escape_html(&request.method),
                ))
            })
        }),
    );

    router.register(
        "/fragment/graph/summary",
        Arc::new(|_request: FragmentRequest| Box::pin(async move { render_graph_summary().await })),
    );

    router.register(
        "/fragment/entities",
        Arc::new(|_request: FragmentRequest| Box::pin(async move { render_entity_list().await })),
    );

    router.register(
        "/fragment/inspector",
        Arc::new(|request: FragmentRequest| {
            Box::pin(async move {
                let id = request.param("id").unwrap_or_default().to_owned();
                render_inspector(&id).await
            })
        }),
    );

    router
}

/// Render the graph summary fragment from the bound PGlite database.
pub async fn render_graph_summary() -> Result<String, String> {
    let transport = PgliteWasmTransport::new();
    let read = GraphProjectionRead {
        scope: GraphScope {
            namespace: String::from(BROWSER_GRAPH_NAMESPACE),
            workspace_id: None,
            graph_space: None,
        },
        table: String::from("gke_nodes"),
        ids: None,
        metadata: MetadataFilter::default(),
        limit: 100,
    };
    let statement =
        kogwistar_store_pglite::graph_projection_records_statement(BROWSER_GRAPH_SCHEMA, &read)
            .map_err(|error| error.to_string())?;
    let rows = transport
        .query(&statement)
        .await
        .map_err(|error| error.to_string())?;
    let ids: Vec<String> = rows
        .iter()
        .filter_map(|row| row.get("id").and_then(Value::as_str).map(str::to_owned))
        .collect();
    Ok(format!(
        "<div class=\"fragment-graph-summary\" data-nodes=\"{}\">\
         <span class=\"node-id\">{}</span></div>",
        ids.len(),
        escape_html(&ids.join(", "))
    ))
}

/// Read the graph projection records from the bound PGlite database.
async fn read_projection(table: &str) -> Result<Vec<Map<String, Value>>, String> {
    let transport = PgliteWasmTransport::new();
    let read = GraphProjectionRead {
        scope: GraphScope {
            namespace: String::from(BROWSER_GRAPH_NAMESPACE),
            workspace_id: None,
            graph_space: None,
        },
        table: table.to_owned(),
        ids: None,
        metadata: MetadataFilter::default(),
        limit: 100,
    };
    let statement =
        kogwistar_store_pglite::graph_projection_records_statement(BROWSER_GRAPH_SCHEMA, &read)
            .map_err(|error| error.to_string())?;
    transport
        .query(&statement)
        .await
        .map_err(|error| error.to_string())
}

/// Build the region payload the render model consumes from the PGlite rows.
///
/// The rows are what the Core read contract returned, so the payload carries
/// the Core record shape verbatim.
fn payload_from_rows(rows: &[Map<String, Value>], edge_rows: &[Map<String, Value>]) -> Value {
    let nodes: Vec<Value> = rows
        .iter()
        .filter_map(|row| row.get("document").and_then(Value::as_str))
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect();
    let edges: Vec<Value> = edge_rows
        .iter()
        .filter_map(|row| row.get("document").and_then(Value::as_str))
        .filter_map(|text| serde_json::from_str(text).ok())
        .collect();
    json!({ "nodes": nodes, "edges": edges })
}

/// Render the accessible entity list from the bound PGlite database.
///
/// The list is ordered by identifier and uses `role="list"` markup, so a
/// screen reader announces it as a list regardless of the visual layout.
pub async fn render_entity_list() -> Result<String, String> {
    let nodes = read_projection("gke_nodes").await?;
    let edges = read_projection("gke_edges").await?;
    let payload = payload_from_rows(&nodes, &edges);
    let entities = crate::render_model::build_render_entities(&payload);
    let items: Vec<String> = entities
        .iter()
        .map(|entity| {
            let kind = if entity.is_edge { "edge" } else { "node" };
            format!(
                "<li class=\"entity-list-item\" data-entity-id=\"{}\" data-kind=\"{}\">\
                 <span class=\"entity-id\">{}</span> \
                 <span class=\"entity-label\">{}</span></li>",
                escape_html(&entity.id),
                kind,
                escape_html(&entity.id),
                escape_html(&entity.label),
            )
        })
        .collect();
    Ok(format!(
        "<ul class=\"entity-list\" role=\"list\" data-count=\"{}\">{}</ul>",
        entities.len(),
        items.join("")
    ))
}

/// Render the inspector fragment for one entity.
///
/// The inspector carries the full Core record, so the provenance, lifecycle
/// metadata and every other field the store returned are visible without
/// leaving the browser.
pub async fn render_inspector(id: &str) -> Result<String, String> {
    if id.trim().is_empty() {
        return Err("an entity identifier is required for the inspector".to_owned());
    }
    let nodes = read_projection("gke_nodes").await?;
    let edges = read_projection("gke_edges").await?;
    let payload = payload_from_rows(&nodes, &edges);
    let entities = crate::render_model::build_render_entities(&payload);
    let entity = entities
        .iter()
        .find(|entity| entity.id == id)
        .ok_or_else(|| {
            format!("no entity with the identifier {id:?} exists in the loaded regions")
        })?;
    let record_json =
        serde_json::to_string_pretty(&entity.record).map_err(|error| error.to_string())?;
    Ok(format!(
        "<div class=\"fragment-inspector\" data-entity-id=\"{}\">\
         <h2 class=\"inspector-label\">{}</h2>\
         <dl class=\"inspector-fields\">\
         <dt>identifier</dt><dd>{}</dd>\
         <dt>kind</dt><dd>{}</dd>\
         </dl>\
         <pre class=\"inspector-record\"><code>{}</code></pre>\
         </div>",
        escape_html(&entity.id),
        escape_html(&entity.label),
        escape_html(&entity.id),
        if entity.is_edge { "edge" } else { "node" },
        escape_html(&record_json),
    ))
}

/// The JSON shape the browser and the Rust module exchange.
pub fn response_value(response: &FragmentResponse) -> Value {
    json!({
        "status": response.status,
        "html": response.html,
        "out_of_band": response.out_of_band,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn html_is_escaped() {
        assert_eq!(
            escape_html("<a href=\"x\">&</a>"),
            "&lt;a href=&quot;x&quot;&gt;&amp;&lt;/a&gt;"
        );
    }

    #[tokio::test]
    async fn an_unknown_route_reports_not_found() {
        let router = browser_router();
        let response = router
            .dispatch(FragmentRequest::get("/fragment/missing"))
            .await;
        assert_eq!(response.status, 404);
        assert!(response.html.contains("unknown route"));
    }

    #[tokio::test]
    async fn the_health_route_renders_a_fragment() {
        let router = browser_router();
        let response = router
            .dispatch(FragmentRequest::get("/fragment/health"))
            .await;
        assert_eq!(response.status, 200);
        assert!(response.html.contains("fragment-health"));
        assert!(response.html.contains("data-method=\"GET\""));
    }

    #[tokio::test]
    async fn a_route_failure_reports_the_message() {
        let mut router = FragmentRouter::new();
        router.register(
            "/fragment/fails",
            Arc::new(|_request: FragmentRequest| Box::pin(async { Err(String::from("boom")) })),
        );
        let response = router
            .dispatch(FragmentRequest::get("/fragment/fails"))
            .await;
        assert_eq!(response.status, 500);
        assert!(response.html.contains("boom"));
    }

    #[tokio::test]
    async fn a_request_carries_its_parameters() {
        let mut params = Map::new();
        params.insert("query".to_owned(), Value::String("graph".to_owned()));
        let request = FragmentRequest::with_params("/fragment/search", params);
        assert_eq!(request.param("query"), Some("graph"));
    }
}
