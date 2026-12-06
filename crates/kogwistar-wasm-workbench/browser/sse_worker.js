self.onmessage = (event) => {
    const message = event.data;
    if (message?.type === "sse-subscribe") {
        self.postMessage({ type: "sse-open", streamId: message.streamId });
        setTimeout(() => {
            self.postMessage({
                type: "sse-event",
                streamId: message.streamId,
                event: "message",
                data: '<div id="worker-event">worker stream event</div>',
                id: "event-1",
            });
        }, 20);
        return;
    }
    if (message?.type === "sse-unsubscribe") {
        self.postMessage({
            type: "sse-unsubscribe-observed",
            streamId: message.streamId,
        });
    }
};
