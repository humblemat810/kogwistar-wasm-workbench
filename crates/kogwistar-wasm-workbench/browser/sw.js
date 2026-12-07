// The Service Worker that turns the browser into the application's server.
//
// HTMX issues ordinary requests. This worker intercepts the application
// routes and asks the application's own worker for the answer.
//
// A Service Worker cannot create a Worker, and PGlite runs Postgres inside a
// Worker, so the application stack cannot live here. This worker is only the
// router: it forwards the request to the page, the page forwards it to the
// application worker, and the answer comes back the same way.

const APPLICATION_PREFIX = "/api/";

function isApplicationRequest(url) {
    return url.pathname.startsWith(APPLICATION_PREFIX);
}

function askClient(client, message) {
    return new Promise((resolve) => {
        const channel = new MessageChannel();
        channel.port1.onmessage = (event) => resolve(event.data);
        client.postMessage(message, [channel.port2]);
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
            try {
                const client = await self.clients.get(event.clientId);
                if (!client) {
                    return new Response(
                        '<div class="fragment-error">the request has no client</div>',
                        { status: 500, headers: { "Content-Type": "text/html; charset=utf-8" } },
                    );
                }
                const body =
                    event.request.method === "GET" ? "" : await event.request.clone().text();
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
                const answer = await askClient(client, {
                    type: "fragment",
                    request: {
                        // The mount point is the router's, not the
                        // application's, so it is removed here.
                        route: url.pathname.slice(APPLICATION_PREFIX.length - 1),
                        method: event.request.method,
                        params,
                    },
                });
                if (!answer || answer.ok !== true) {
                    return new Response(
                        `<div class="fragment-error">${answer ? answer.error : "the application worker did not answer"}</div>`,
                        { status: 500, headers: { "Content-Type": "text/html; charset=utf-8" } },
                    );
                }
                const response = answer.response;
                return new Response(response.html, {
                    status: response.status,
                    headers: {
                        "Content-Type": "text/html; charset=utf-8",
                        "HX-Trigger": JSON.stringify({ "fragment:served": { route: url.pathname } }),
                        "X-Kogwistar-Transport": "service-worker",
                    },
                });
            } catch (error) {
                // A rejected respondWith surfaces as a network failure with no
                // detail, so the failure is answered with its own message.
                return new Response(
                    `<div class="fragment-error">${String(error && error.stack ? error.stack : error)}</div>`,
                    { status: 500, headers: { "Content-Type": "text/html; charset=utf-8" } },
                );
            }
        })(),
    );
});
