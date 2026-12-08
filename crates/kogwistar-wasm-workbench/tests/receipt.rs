#![cfg(feature = "native")]

//! The mutation receipt and stale revision rejection tests.

use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use kogwistar_store_pglite::transport::tcp::PgliteTcpTransport;
use kogwistar_wasm_workbench::mutation::{apply_mutation, parse_mutation_request};
use serde_json::json;

const PORT: u16 = 18993;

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
        .map(|v| v.as_nanos())
        .unwrap_or_default();
    let path = std::env::temp_dir().join(format!("workbench-receipt-{label}-{unique}"));
    std::fs::create_dir_all(&path).expect("temporary data directory");
    path
}

async fn connect() -> PgliteTcpTransport {
    let dsn = format!("host=127.0.0.1 port={PORT} user=postgres password=postgres dbname=postgres");
    PgliteTcpTransport::connect(&dsn)
        .await
        .expect("the native pglite transport")
}

fn mutation_json(op: &str, id: &str, revision: i64) -> serde_json::Value {
    json!({
        "op": op, "entity_kind": "node", "entity_id": id,
        "document": {"label": id},
        "metadata": {"lifecycle_status": "active", "entity_revision": revision},
        "embedding": [1.0, 0.0, 0.0],
        "entity_revision": revision,
        "authority": {
            "schema_version": 1,
            "delegated_by": "receipt-test",
            "effective_capabilities": ["workflow.run.write"],
        },
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mutation_receipt_matrix() {
    let data_dir = temporary_data_dir("matrix");
    let Some(server) = PgliteServer::start(&data_dir, PORT) else {
        eprintln!("environment-blocked: the PGlite server dependencies are not installed");
        return;
    };
    let transport = connect().await;
    let mut failures = Vec::new();

    // I1: the mutation returns a receipt with the event seq and the revision.
    let first = apply_mutation(
        "receipt_test",
        transport.clone(),
        &parse_mutation_request(&mutation_json("UPSERT", "receipt-node", 1)).unwrap(),
    )
    .await;
    match &first {
        Ok(value) => {
            let has_seq = value["event_seq"].as_i64() == Some(1);
            let has_rev = value["entity_revision"].as_i64().is_some_and(|r| r >= 1);
            if has_seq && has_rev {
                println!("PASS  I1 the mutation returns a receipt");
            } else {
                println!("FAIL  I1 -> {value}");
                failures.push("I1");
            }
        }
        Err(reason) => {
            println!("FAIL  I1 -> {reason}");
            failures.push("I1");
        }
    }

    // I2: replaying the same mutation with the same revision is rejected as
    // stale. The event sequence does not advance because the mutation was
    // not applied.
    let replay = apply_mutation(
        "receipt_test",
        transport.clone(),
        &parse_mutation_request(&mutation_json("UPSERT", "receipt-node", 1)).unwrap(),
    )
    .await;
    match &replay {
        Err(reason) if reason.contains("stale revision") => {
            println!("PASS  I2 replaying the same mutation is rejected as stale");
        }
        Err(reason) => {
            println!("FAIL  I2 -> unexpected error: {reason}");
            failures.push("I2");
        }
        Ok(_) => {
            println!("FAIL  I2 a replay should be rejected as stale");
            failures.push("I2");
        }
    }

    // I3: a stale revision is rejected.
    let stale = apply_mutation(
        "receipt_test",
        transport.clone(),
        &parse_mutation_request(&mutation_json("REPLACE", "receipt-node", 1)).unwrap(),
    )
    .await;
    match &stale {
        Err(reason) if reason.contains("stale revision") => {
            println!("PASS  I3 a stale revision is rejected")
        }
        Err(reason) => {
            println!("FAIL  I3 -> unexpected error: {reason}");
            failures.push("I3");
        }
        Ok(_) => {
            println!("FAIL  I3 a stale revision should be rejected");
            failures.push("I3");
        }
    }

    // I4: a current revision is accepted.
    let current = apply_mutation(
        "receipt_test",
        transport.clone(),
        &parse_mutation_request(&mutation_json("REPLACE", "receipt-node", 2)).unwrap(),
    )
    .await;
    match &current {
        Ok(value) => {
            if value["entity_revision"] == json!(2) && value["event_seq"] == json!(2) {
                println!("PASS  I4 a current revision is accepted");
            } else {
                println!("FAIL  I4 -> {value}");
                failures.push("I4");
            }
        }
        Err(reason) => {
            println!("FAIL  I4 -> {reason}");
            failures.push("I4");
        }
    }

    server.stop();
    assert!(
        failures.is_empty(),
        "{} receipt case(s) failed: {}",
        failures.len(),
        failures.join(", ")
    );
}
