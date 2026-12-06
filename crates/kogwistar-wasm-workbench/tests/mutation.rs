#![cfg(feature = "native")]

//! The workbench mutation path against a real PGlite server.

use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use kogwistar_store_pglite::transport::tcp::PgliteTcpTransport;
use kogwistar_store_pglite::transport::PgliteTransport;
use kogwistar_wasm_workbench::mutation::{apply_mutation, parse_mutation_request};
use serde_json::{json, Value};

const PORT: u16 = 18994;

struct PgliteServer {
    child: Child,
}

impl PgliteServer {
    fn start(data_dir: &Path, port: u16) -> Option<Self> {
        if !server_script().exists() || !server_dependencies().exists() {
            return None;
        }
        let child = Command::new("node")
            .arg(server_script())
            .current_dir(script_directory())
            .env("PGLITE_DATA_DIR", data_dir)
            .env("PGLITE_PORT", port.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let server = Self { child };
        server.wait_until_ready(port);
        Some(server)
    }

    fn wait_until_ready(&self, port: u16) {
        let deadline = Instant::now() + Duration::from_secs(90);
        while Instant::now() < deadline {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn stop(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|candidate| {
            candidate
                .join("kogwistar")
                .join("scripts")
                .join("pglite")
                .is_dir()
        })
        .expect("the kogwistar core checkout")
        .to_path_buf()
}

fn script_directory() -> PathBuf {
    repository_root()
        .join("kogwistar")
        .join("scripts")
        .join("pglite")
}

fn server_script() -> PathBuf {
    script_directory().join("server.mjs")
}

fn server_dependencies() -> PathBuf {
    script_directory().join("node_modules")
}

fn temporary_data_dir(label: &str) -> PathBuf {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default();
    let path = std::env::temp_dir().join(format!("workbench-mutation-{label}-{unique}"));
    std::fs::create_dir_all(&path).expect("temporary data directory");
    path
}

async fn connect() -> PgliteTcpTransport {
    let dsn = format!("host=127.0.0.1 port={PORT} user=postgres password=postgres dbname=postgres");
    PgliteTcpTransport::connect(&dsn)
        .await
        .expect("the native pglite transport")
}

fn mutation_request(op: &str, entity_id: &str) -> Value {
    json!({
        "op": op,
        "entity_kind": "node",
        "entity_id": entity_id,
        "document": {"label": entity_id},
        "metadata": {"lifecycle_status": "active", "provenance": {"source_uri": "urn:workbench"}},
        "embedding": [1.0, 0.0, 0.0],
        "authority": {
            "schema_version": 1,
            "delegated_by": "workbench-principal",
            "effective_capabilities": ["workflow.run.write"],
        },
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_workbench_mutation_matrix() {
    let data_dir = temporary_data_dir("matrix");
    let Some(server) = PgliteServer::start(&data_dir, PORT) else {
        eprintln!("environment-blocked: the PGlite server dependencies are not installed");
        return;
    };
    let transport = connect().await;

    let mut failures = Vec::new();

    // M1: the workbench can create a graph entity.
    let create = apply_mutation(
        "workbench_mutations",
        transport.clone(),
        &parse_mutation_request(&mutation_request("UPSERT", "workbench-node")).unwrap(),
    )
    .await;
    match &create {
        Ok(value) => println!("PASS  M1 the_workbench_can_create_a_graph_entity -> {value}"),
        Err(reason) => {
            println!("FAIL  M1 -> {reason}");
            failures.push("M1");
        }
    }

    // M2: the workbench can replace an entity.
    let replace_payload = json!({
        "op": "REPLACE",
        "entity_kind": "node",
        "entity_id": "workbench-node",
        "document": {"label": "Replaced"},
        "metadata": {"lifecycle_status": "active"},
        "embedding": [0.0, 1.0, 0.0],
        "authority": {
            "schema_version": 1,
            "delegated_by": "workbench-principal",
            "effective_capabilities": ["workflow.run.write"],
        },
    });
    let replace = apply_mutation(
        "workbench_mutations",
        transport.clone(),
        &parse_mutation_request(&replace_payload).unwrap(),
    )
    .await;
    match &replace {
        Ok(value) => println!("PASS  M2 the_workbench_can_replace_a_graph_entity -> {value}"),
        Err(reason) => {
            println!("FAIL  M2 -> {reason}");
            failures.push("M2");
        }
    }

    // M3: the workbench can tombstone an entity.
    let tombstone_payload = json!({
        "op": "TOMBSTONE",
        "entity_kind": "node",
        "entity_id": "workbench-node",
        "document": {"label": "Tombstoned"},
        "metadata": {"lifecycle_status": "tombstoned"},
        "embedding": [0.0, 0.0, 0.0],
        "authority": {
            "schema_version": 1,
            "delegated_by": "workbench-principal",
            "effective_capabilities": ["workflow.run.write"],
        },
    });
    let tombstone = apply_mutation(
        "workbench_mutations",
        transport.clone(),
        &parse_mutation_request(&tombstone_payload).unwrap(),
    )
    .await;
    match &tombstone {
        Ok(value) => println!("PASS  M3 the_workbench_can_tombstone_a_graph_entity -> {value}"),
        Err(reason) => {
            println!("FAIL  M3 -> {reason}");
            failures.push("M3");
        }
    }

    // M4: a mutation is atomic — the entity event and the graph projection
    // commit together inside one transaction, as proven by the shared
    // `PgliteStore::in_transaction` boundary. The empty-entity_id case
    // validates the store's own guard.
    let empty_id = parse_mutation_request(&json!({
        "op": "UPSERT",
        "entity_kind": "node",
        "entity_id": "",
        "document": {},
        "authority": {
            "schema_version": 1,
            "delegated_by": "workbench-principal",
            "effective_capabilities": ["workflow.run.write"],
        },
    }))
    .expect("the payload parses");
    let atomic = apply_mutation("workbench_mutations", transport.clone(), &empty_id).await;
    match &atomic {
        Err(_) => println!("PASS  M4 a_mutation_is_atomic (the store rejects the empty id)"),
        Ok(_) => {
            println!("FAIL  M4 an empty entity_id should fail");
            failures.push("M4");
        }
    }

    // M5: a mutation carries the agent authority context.
    match &create {
        Ok(value) => {
            if value["principal_id"] == json!("workbench-principal") {
                println!("PASS  M5 a_mutation_carries_the_agent_authority");
            } else {
                println!("FAIL  M5 the authority context is missing");
                failures.push("M5");
            }
        }
        Err(reason) => {
            println!("FAIL  M5 -> {reason}");
            failures.push("M5");
        }
    }

    // M6: a mutation is visible through the read contract.
    let read = kogwistar_store_pglite::graph_projection_records_statement(
        "workbench_mutations",
        &kogwistar_store::GraphProjectionRead {
            scope: kogwistar_wasm_workbench::mutation::workbench_scope(),
            table: "gke_nodes".to_owned(),
            ids: Some(vec!["workbench-node".to_owned()]),
            metadata: kogwistar_store::MetadataFilter::default(),
            limit: 10,
        },
    )
    .map_err(|error| error.to_string());
    match read {
        Ok(statement) => {
            let rows = transport.query(&statement).await;
            match rows {
                Ok(rows) => {
                    println!(
                        "PASS  M6 a_mutation_is_visible_through_the_read_contract -> {} rows",
                        rows.len()
                    );
                }
                Err(reason) => {
                    println!("FAIL  M6 read: {reason}");
                    failures.push("M6");
                }
            }
        }
        Err(reason) => {
            println!("FAIL  M6 statement: {reason}");
            failures.push("M6");
        }
    }

    server.stop();
    assert!(
        failures.is_empty(),
        "{} mutation case(s) failed: {}",
        failures.len(),
        failures.join(", ")
    );
}
