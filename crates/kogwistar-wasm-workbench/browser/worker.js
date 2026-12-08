// The backend worker for the browser stack.
//
// The page holds no application logic. It renders HTMX, and every request the
// page makes goes to the Service Worker, which asks this worker for the
// answer. This worker owns the WASM module and the PGlite database, so the
// whole application stack lives off the page thread.

import { PGlite } from "/vendor/pglite/index.js";

let wasm = null;
let db = null;
let runtime = null;

function ensureRuntime(databaseName, seedWorkload = true) {
    // The promise is memoized, not the result. Two requests arrive together
    // when the page loads, and memoizing the result would start a second
    // PGlite instance over the same storage name.
    if (!runtime) runtime = startRuntime(databaseName, seedWorkload);
    return runtime;
}

async function ensureWasm() {
    if (!wasm) {
        wasm = await import("/pkg/kogwistar_wasm_workbench.js");
        await wasm.default("/pkg/kogwistar_wasm_workbench_bg.wasm");
    }
    return wasm;
}

async function startRuntime(databaseName, seedWorkload = true) {
    await ensureWasm();
    db = await PGlite.create(`idb://${databaseName}`);
    wasm.bind_database(db);
    // The shared workload creates the graph schema and loads the design
    // fixture, so the fragment routes read real rows.
    if (seedWorkload) {
        await wasm.run_workflow_graph_workload("pglite_proof");
    }
    return wasm;
}

async function handleFragment(message) {
    const wasm = await ensureRuntime(message.databaseName, message.seedWorkload !== false);
    const raw = await wasm.dispatch_fragment(JSON.stringify(message.request));
    return JSON.parse(raw);
}

function responseTarget(event, message) {
    if (message?.responsePort) return message.responsePort;
    if (event.ports?.[0]) return event.ports[0];
    if (event.target && typeof event.target.postMessage === "function") return event.target;
    return null;
}

async function handleMessage(event) {
    const message = event.data;
    try {
        if (message.type === "close") {
            if (db) await db.close();
            db = null;
            runtime = null;
            responseTarget(event, message)?.postMessage({ ok: true, id: message.id });
            if (typeof SharedWorkerGlobalScope === "undefined") {
                setTimeout(() => self.close(), 0);
            }
            return;
        }
        if (message.type === "fragment") {
            const response = await handleFragment({
                ...message,
                databaseName: message.databaseName ?? "kogwistar-wasm-workbench",
            });
            responseTarget(event, message)?.postMessage({ ok: true, response });
            return;
        }
        if (message.type === "prepare") {
            await ensureRuntime(message.databaseName);
            responseTarget(event, message)?.postMessage({ ok: true });
            return;
        }
        if (message.type === "data-runtime") {
            const runtime = await ensureWasm();
            const response = JSON.parse(await runtime.data_runtime_command_json(
                JSON.stringify(message.command),
            ));
            responseTarget(event, message)?.postMessage({ ok: true, response, id: message.id });
            return;
        }
        if (message.type === "mutation-apply") {
            const runtime = await ensureRuntime(message.databaseName, false);
            const response = JSON.parse(await runtime.apply_mutation_wasm(
                message.schema,
                JSON.stringify(message.payload),
            ));
            responseTarget(event, message)?.postMessage({ ok: true, response, id: message.id });
            return;
        }
        if (message.type === "durability-read") {
            const runtime = await ensureRuntime(message.databaseName, false);
            const response = JSON.parse(await runtime.read_durability_wasm(
                message.schema,
                JSON.stringify(message.entityIds),
            ));
            responseTarget(event, message)?.postMessage({ ok: true, response, id: message.id });
            return;
        }
        if (message.type === "mutation-apply-event-failure") {
            const runtime = await ensureRuntime(message.databaseName, false);
            const response = JSON.parse(await runtime.apply_mutation_event_failure_wasm(
                message.schema,
                JSON.stringify(message.payload),
            ));
            responseTarget(event, message)?.postMessage({ ok: true, response, id: message.id });
            return;
        }
        responseTarget(event, message)?.postMessage({
            ok: false,
            error: `unknown message: ${message.type}`,
        });
    } catch (error) {
        responseTarget(event, message)?.postMessage({
            ok: false,
            error: String(error && error.stack ? error.stack : error),
            id: message.id,
        });
    }
}

const sharedWorkerMode = new URL(self.location.href).searchParams.get("mode") === "shared"
    || (typeof SharedWorkerGlobalScope !== "undefined" && self instanceof SharedWorkerGlobalScope);

if (sharedWorkerMode) {
    self.onconnect = (event) => {
        const port = event.ports[0];
        port.onmessage = handleMessage;
    };
} else {
    self.onmessage = handleMessage;
}
