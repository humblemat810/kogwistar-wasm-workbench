import { createReadStream, existsSync, statSync } from "node:fs";
import { createServer } from "node:http";
import { dirname, extname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const browserRoot = dirname(fileURLToPath(import.meta.url));
const MIME = {
    ".html": "text/html; charset=utf-8",
    ".js": "text/javascript; charset=utf-8",
    ".mjs": "text/javascript; charset=utf-8",
};

function resolveAsset(urlPath) {
    const relative = urlPath === "/" ? "/sse_test.html" : urlPath;
    const asset = resolve(browserRoot, `.${relative}`);
    if (!asset.startsWith(browserRoot) || !existsSync(asset) || !statSync(asset).isFile()) {
        return null;
    }
    return asset;
}

function serve(response, status, body, contentType = "text/plain; charset=utf-8") {
    response.writeHead(status, {
        "Content-Type": contentType,
        "Cache-Control": "no-store",
    });
    response.end(body);
}

async function loadPlaywright() {
    const override = process.env.PLAYWRIGHT_MODULE;
    const candidates = override
        ? [override]
        : [
              pathToFileURL(resolve(browserRoot, "..", "..", "..", "..", "kogwistar-llm-wiki", "frontend", "node_modules", "playwright", "index.mjs")).href,
              "playwright",
          ];
    for (const candidate of candidates) {
        try {
            return await import(candidate);
        } catch {
        }
    }
    throw new Error("playwright module not found; set PLAYWRIGHT_MODULE");
}

const failures = [];

function check(name, condition, detail = "") {
    const passed = Boolean(condition);
    console.log(`${passed ? "PASS" : "FAIL"}  ${name}${detail ? ` -> ${detail}` : ""}`);
    if (!passed) {
        failures.push(name);
    }
}

async function run() {
    const requested = process.argv.includes("--browser")
        ? process.argv[process.argv.indexOf("--browser") + 1]
        : "chromium";
    const playwright = await loadPlaywright();
    const server = createServer((request, response) => {
        const url = new URL(request.url, "http://127.0.0.1");
        if (url.pathname === "/remove") {
            serve(response, 200, "");
            return;
        }
        const asset = resolveAsset(url.pathname);
        if (!asset) {
            serve(response, 404, "not found");
            return;
        }
        response.writeHead(200, {
            "Content-Type": MIME[extname(asset)] ?? "application/octet-stream",
            "Cache-Control": "no-store",
        });
        createReadStream(asset).pipe(response);
    });
    await new Promise((done) => server.listen(0, "127.0.0.1", done));
    const { port } = server.address();
    const base = `http://127.0.0.1:${port}/sse_test.html`;
    console.log(`serving ${base}`);

    const launchOrder = requested === "firefox" ? ["firefox", "chromium"] : ["chromium", "firefox"];
    let browser = null;
    let browserName = "";
    for (const name of launchOrder) {
        try {
            const launchOptions = {};
            const override = process.env[`PLAYWRIGHT_${name.toUpperCase()}_PATH`];
            if (override) {
                launchOptions.executablePath = override;
            }
            browser = await playwright[name].launch(launchOptions);
            browserName = name;
            break;
        } catch (error) {
            console.log(`browser ${name} unavailable: ${error.message.split("\n")[0]}`);
        }
    }
    if (!browser) {
        throw new Error("no usable browser");
    }

    try {
        const context = await browser.newContext();
        const page = await context.newPage();
        const errors = [];
        let networkStreamRequests = 0;
        page.on("pageerror", (error) => errors.push(String(error)));
        page.on("console", (message) => {
            if (message.type() === "error") {
                errors.push(message.text());
            }
        });
        await page.route("**/events/**", async (route) => {
            networkStreamRequests += 1;
            await route.abort();
        });

        await page.goto(base, { waitUntil: "load" });
        await page.waitForFunction(() => window.__SSE_READY__ === true, null, { timeout: 60000 });
        await page.waitForSelector("#stream #worker-event", { timeout: 60000 });

        const text = await page.textContent("#stream");
        const trace = await page.evaluate(() => window.__SSE_TEST_TRACE__);
        check("the worker event is swapped into the HTMX target", text.includes("worker stream event"), text.trim());
        check("the browser did not open a native EventSource request", networkStreamRequests === 0, String(networkStreamRequests));
        check("HTMX observed the synthetic open", trace.some((entry) => entry.type === "open"), JSON.stringify(trace));
        check("HTMX observed the synthetic message", trace.some((entry) => entry.type === "message"), JSON.stringify(trace));

        await page.click("#remove-stream");
        await page.waitForFunction(
            () => window.__SSE_TEST_TRACE__.some((entry) => entry.type === "unsubscribe-observed"),
            null,
            { timeout: 10000 },
        );
        check("removing the HTMX node unsubscribes the worker stream", true);
        check("browser: no page errors", errors.length === 0, errors.join(" | "));
        check("browser: chromium or firefox", browserName !== "", browserName);

        await context.close();
    } finally {
        await browser.close();
        server.close();
    }

    if (failures.length) {
        console.error(`\n${failures.length} browser check(s) failed: ${failures.join(", ")}`);
        process.exit(1);
    }
    console.log("\nall worker SSE bridge checks passed");
}

run().catch((error) => {
    console.error(error);
    process.exit(1);
});
