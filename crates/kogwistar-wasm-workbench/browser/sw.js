// The Service Worker that turns the browser into the application's server.
//
// HTMX issues ordinary requests. This worker intercepts the application
// routes, forwards them to the backend worker, and answers with the HTML
// fragment the WASM module rendered. HTMX itself is never modified, so its
// request semantics, out-of-band swaps and extensions keep working unchanged.

const APPLICATION_ROUTES = ["/api/"];

let backend = null;
let starting = null;

function isApplicationRequest(url) {
    return APPLICATION_ROUTES.some((prefix) => url.pathname.startsWith(prefix));
}

async function backendWorker() {
    if (backend) return backend;
    if (!starting) {
        starting = new Promise((resolve, reject) => {
            const worker = new Worker(new URL("./worker.js", self.location), { type: "module" });
            // The worker announces itself. Waiting for a reply instead would
            // deadlock: the first reply only comes after a request, and a
            // request only goes out after the worker exists.
            const onReady = (event) => {
                if (event.data && event.data.type === "ready") {
                    worker.removeEventListener("message", onReady);
                    resolve(worker);
                }
            };
            worker.addEventListener("message", onReady);
            worker.addEventListener("error", (event) => reject(new Error(event.message || "the backend worker failed to start")));
        });
    }
    backend = await starting;
    return backend;
}

function ask(worker, message) {
    return new Promise((resolve) => {
        const channel = new MessageChannel();
        channel.port1.onmessage = (event) => resolve(event.data);
        worker.postMessage(message, [channel.port2]);
    });
}

self.addEventListener("install", (event) => {
    event.waitUntil(self.skipWaiting());
});

self.addEventListener("activate", (event) => {
    event.waitUntil(self.clients.claim());
});

self.addEventListener("fetch", (event) => {
    const url = new URL(event.request.url);
    if (!isApplicationRequest(url)) return;

    event.respondWith(
        (async () => {
            const worker = await backendWorker();
            const body = event.request.method === "GET" ? "" : await event.request.clone().text();
            let params = {};
            if (body) {
                try {
                    params = JSON.parse(body);
                } catch {
                    params = Object.fromEntries(new URLSearchParams(body));
                }
            }
            for (const [key, value] of url.searchParams) {
                params[key] = value;
            }
            const answer = await ask(worker, {
                type: "fragment",
                databaseName: new URL(self.location).searchParams.get("db") ?? "kogwistar-wasm-workbench",
                request: {
                    route: url.pathname,
                    method: event.request.method,
                    params,
                },
            });
            if (!answer || answer.ok !== true) {
                return new Response(
                    `<div class="fragment-error">${answer ? answer.error : "the backend worker did not answer"}</div>`,
                    { status: 500, headers: { "Content-Type": "text/html; charset=utf-8" } },
                );
            }
            const response = answer.response;
            return new Response(response.html, {
                status: response.status,
                headers: {
                    "Content-Type": "text/html; charset=utf-8",
                    "HX-Trigger": JSON.stringify({ "fragment:served": { route: url.pathname } }),
                },
            });
        })(),
    );
});
