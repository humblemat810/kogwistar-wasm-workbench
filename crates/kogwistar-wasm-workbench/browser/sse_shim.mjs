const CONNECTING = 0;
const OPEN = 1;
const CLOSED = 2;

let fallbackStreamCounter = 0;

function defaultCreateStreamId() {
    if (globalThis.crypto?.randomUUID) {
        return globalThis.crypto.randomUUID();
    }
    fallbackStreamCounter += 1;
    return `worker-stream-${fallbackStreamCounter}`;
}

function resolveStreamUrl(url, baseUrl) {
    const base = baseUrl ?? globalThis.location?.href ?? "http://localhost/";
    try {
        return new URL(url, base).href;
    } catch {
        return String(url);
    }
}

function createMessageEvent(eventName, data, origin, lastEventId) {
    if (typeof MessageEvent === "function") {
        return new MessageEvent(eventName, { data, origin, lastEventId });
    }
    const event = new Event(eventName);
    Object.defineProperties(event, {
        data: { value: data },
        origin: { value: origin },
        lastEventId: { value: lastEventId },
    });
    return event;
}

class WorkerStreamErrorEvent extends Event {
    constructor(error) {
        super("error");
        this.error = error;
    }
}

export class WorkerEventSource extends EventTarget {
    static CONNECTING = CONNECTING;
    static OPEN = OPEN;
    static CLOSED = CLOSED;

    constructor(worker, url, options = {}) {
        super();
        this.worker = worker;
        this.url = resolveStreamUrl(url, options.baseUrl);
        this.readyState = CONNECTING;
        this.streamId = (options.createStreamId ?? defaultCreateStreamId)();
        this.pendingEvents = [];
        this.closed = false;
        this.workerMessageHandler = (event) => {
            this.handleWorkerMessage(event.data);
        };
        this.worker.addEventListener("message", this.workerMessageHandler);
        this.worker.postMessage({
            type: "sse-subscribe",
            streamId: this.streamId,
            url: String(url),
        });
    }

    get CONNECTING() {
        return CONNECTING;
    }

    get OPEN() {
        return OPEN;
    }

    get CLOSED() {
        return CLOSED;
    }

    handleWorkerMessage(message) {
        if (this.closed || message?.streamId !== this.streamId) {
            return;
        }
        if (message.type === "sse-open") {
            this.readyState = OPEN;
            this.emit("open", new Event("open"));
            const pendingEvents = this.pendingEvents.splice(0);
            for (const event of pendingEvents) {
                this.emit(event.type, event);
            }
            return;
        }
        if (message.type === "sse-event") {
            const eventName = message.event || "message";
            const event = createMessageEvent(
                eventName,
                message.data ?? "",
                new URL(this.url).origin,
                message.id ?? "",
            );
            if (this.readyState !== OPEN) {
                this.pendingEvents.push(event);
                return;
            }
            this.emit(eventName, event);
            return;
        }
        if (message.type === "sse-error") {
            this.readyState = CLOSED;
            this.emit("error", new WorkerStreamErrorEvent(message.error ?? "stream failed"));
        }
    }

    emit(eventName, event) {
        this.dispatchEvent(event);
        const handler = this[`on${eventName}`];
        if (typeof handler === "function") {
            handler.call(this, event);
        }
    }

    close() {
        if (this.closed) {
            return;
        }
        this.closed = true;
        this.readyState = CLOSED;
        this.worker.removeEventListener("message", this.workerMessageHandler);
        this.worker.postMessage({
            type: "sse-unsubscribe",
            streamId: this.streamId,
        });
    }
}

export function installWorkerEventSource(htmx, worker, options = {}) {
    if (!htmx || typeof htmx !== "object") {
        throw new TypeError("htmx must be an object");
    }
    if (!worker || typeof worker.postMessage !== "function") {
        throw new TypeError("worker must accept postMessage");
    }
    const previousCreateEventSource = htmx.createEventSource;
    const sources = new Set();

    const installedCreateEventSource = (url) => {
        const source = new WorkerEventSource(worker, url, options);
        sources.add(source);
        const originalClose = source.close.bind(source);
        source.close = () => {
            sources.delete(source);
            originalClose();
        };
        return source;
    };
    htmx.createEventSource = installedCreateEventSource;

    return () => {
        for (const source of [...sources]) {
            source.close();
        }
        if (htmx.createEventSource === installedCreateEventSource) {
            if (previousCreateEventSource === undefined) {
                delete htmx.createEventSource;
            } else {
                htmx.createEventSource = previousCreateEventSource;
            }
        }
    };
}
