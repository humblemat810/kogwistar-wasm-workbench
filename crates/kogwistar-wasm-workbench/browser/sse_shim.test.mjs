import assert from "node:assert/strict";
import test from "node:test";

import {
    installWorkerEventSource,
    WorkerEventSource,
} from "./sse_shim.mjs";

class FakeWorker extends EventTarget {
    constructor() {
        super();
        this.messages = [];
    }

    postMessage(message) {
        this.messages.push(message);
    }

    emit(message) {
        this.dispatchEvent(new MessageEvent("message", { data: message }));
    }
}

function setup() {
    const htmx = {};
    const worker = new FakeWorker();
    const restore = installWorkerEventSource(htmx, worker, {
        baseUrl: "https://example.test/",
        createStreamId: () => "stream-1",
    });
    return { htmx, worker, restore };
}

test("installs the public htmx EventSource hook", () => {
    const { htmx, restore } = setup();
    const source = htmx.createEventSource("/events/run-1");

    assert.ok(source instanceof WorkerEventSource);
    assert.equal(source.url, "https://example.test/events/run-1");
    assert.equal(source.readyState, WorkerEventSource.CONNECTING);

    restore();
    assert.equal(htmx.createEventSource, undefined);
});

test("subscribes through the application worker", () => {
    const { htmx, worker, restore } = setup();
    htmx.createEventSource("/events/run-1");

    assert.deepEqual(worker.messages, [
        {
            type: "sse-subscribe",
            streamId: "stream-1",
            url: "/events/run-1",
        },
    ]);

    restore();
});

test("opens after the worker acknowledges the stream", () => {
    const { htmx, worker, restore } = setup();
    const source = htmx.createEventSource("/events/run-1");
    let openCount = 0;
    source.onopen = () => {
        openCount += 1;
    };

    worker.emit({ type: "sse-open", streamId: "stream-1" });

    assert.equal(source.readyState, WorkerEventSource.OPEN);
    assert.equal(openCount, 1);

    restore();
});

test("delivers worker events with SSE-compatible fields", () => {
    const { htmx, worker, restore } = setup();
    const source = htmx.createEventSource("/events/run-1");
    let received = null;
    source.addEventListener("message", (event) => {
        received = event;
    });

    worker.emit({ type: "sse-open", streamId: "stream-1" });
    worker.emit({
        type: "sse-event",
        streamId: "stream-1",
        event: "message",
        data: "<p>worker event</p>",
        id: "7",
    });

    assert.equal(received.type, "message");
    assert.equal(received.data, "<p>worker event</p>");
    assert.equal(received.origin, "https://example.test");
    assert.equal(received.lastEventId, "7");

    restore();
});

test("turns a worker stream failure into a terminal error", () => {
    const { htmx, worker, restore } = setup();
    const source = htmx.createEventSource("/events/run-1");
    let failure = null;
    source.onerror = (event) => {
        failure = event;
    };

    worker.emit({
        type: "sse-error",
        streamId: "stream-1",
        error: "stream failed",
    });

    assert.equal(source.readyState, WorkerEventSource.CLOSED);
    assert.equal(failure.error, "stream failed");

    restore();
});

test("closes the worker subscription and restores the hook", () => {
    const { htmx, worker, restore } = setup();
    const original = () => "original";
    const source = htmx.createEventSource("/events/run-1");
    let messageCount = 0;
    source.addEventListener("message", () => {
        messageCount += 1;
    });

    source.close();
    worker.emit({
        type: "sse-event",
        streamId: "stream-1",
        event: "message",
        data: "late",
    });

    assert.equal(source.readyState, WorkerEventSource.CLOSED);
    assert.equal(messageCount, 0);
    assert.deepEqual(worker.messages.at(-1), {
        type: "sse-unsubscribe",
        streamId: "stream-1",
    });

    htmx.createEventSource = original;
    restore();
    assert.equal(htmx.createEventSource, original);
});
