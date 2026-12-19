// Request queue: cancellation, priority, prefetch, in-flight deduplication.

export function createRequestQueue({ fetchRegion, maxConcurrency = 4 } = {}) {
  const inFlight = new Map(); // key -> Promise
  const controllers = new Map(); // key -> AbortController
  const pending = new Map(); // key -> { key, priority, resolve, reject, signal, promise }
  let running = 0;

  const abortKey = (key) => {
    const controller = controllers.get(key);
    if (controller) controller.abort();
    controllers.delete(key);
  };

  const enqueue = (key, { priority = 1 } = {}) => {
    // Dedup: if already in flight, return existing promise
    if (inFlight.has(key)) return inFlight.get(key);
    // If already pending, upgrade priority if needed
    if (pending.has(key)) {
      const existing = pending.get(key);
      if (priority < existing.priority) existing.priority = priority;
      return existing.promise;
    }

    let resolve, reject;
    const promise = new Promise((res, rej) => { resolve = res; reject = rej; });
    const controller = new AbortController();
    pending.set(key, { key, priority, resolve, reject, signal: controller.signal, promise });
    controllers.set(key, controller);
    drain();
    return promise;
  };

  const drain = async () => {
    while (running < maxConcurrency && pending.size > 0) {
      // Pick highest priority (lowest number)
      let bestKey = null;
      let bestPriority = Infinity;
      for (const [key, item] of pending) {
        if (item.priority < bestPriority) {
          bestPriority = item.priority;
          bestKey = key;
        }
      }
      if (!bestKey) break;

      const item = pending.get(bestKey);
      pending.delete(bestKey);
      running += 1;

      const p = (async () => {
        try {
          const data = await fetchRegion(bestKey, { signal: item.signal });
          if (!item.signal.aborted) {
            inFlight.delete(bestKey);
            controllers.delete(bestKey);
            running -= 1;
            resolve(data);
          } else {
            running -= 1;
            reject(new Error('aborted'));
          }
        } catch (err) {
          inFlight.delete(bestKey);
          controllers.delete(bestKey);
          running -= 1;
          if (!item.signal.aborted) reject(err);
        }
      })();

      inFlight.set(bestKey, p);
      await p;
    }
  };

  const abort = (key) => {
    abortKey(key);
    pending.delete(key);
  };

  const abortAll = () => {
    for (const key of controllers.keys()) abortKey(key);
    pending.clear();
    running = 0;
  };

  const stats = () => ({
    inFlight: inFlight.size,
    pending: pending.size,
    running,
  });

  return { enqueue, abort, abortAll, stats };
}

