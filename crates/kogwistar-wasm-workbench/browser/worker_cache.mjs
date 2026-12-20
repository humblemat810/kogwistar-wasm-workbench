// LRU cache in the Web Worker with size budget and hit/miss stats.

export function createWorkerCache({ budgetBytes = 50 * 1024 * 1024 } = {}) {
  const entries = new Map(); // key -> { key, data, size, accessedAt, createdAt, priority }
  let bytes = 0;
  let hits = 0;
  let misses = 0;
  let evictions = 0;

  const estimateSize = (data) => {
    if (data === null || data === undefined) return 0;
    if (typeof data === 'string') return data.length * 2;
    if (ArrayBuffer.isView(data)) return data.byteLength;
    try { return new TextEncoder().encode(JSON.stringify(data)).length; } catch { return 1024; }
  };

  const evictIfNeeded = () => {
    while (bytes > budgetBytes && entries.size > 0) {
      // LRU with priority boost: lowest priority first, then oldest accessed
      let victimKey = null;
      let victimScore = Infinity;
      for (const [key, entry] of entries) {
        const age = Date.now() - entry.accessedAt;
        const score = entry.priority * 1e9 + age;
        if (score < victimScore) {
          victimScore = score;
          victimKey = key;
        }
      }
      if (victimKey) {
        const removed = entries.get(victimKey);
        bytes -= removed.size;
        entries.delete(victimKey);
        evictions += 1;
      }
    }
  };

  const get = (key) => {
    const entry = entries.get(key);
    if (!entry) { misses += 1; return null; }
    entry.accessedAt = Date.now();
    hits += 1;
    return entry.data;
  };

  const set = (key, data, { priority = 1 } = {}) => {
    const size = estimateSize(data);
    const now = Date.now();
    if (entries.has(key)) {
      const old = entries.get(key);
      bytes -= old.size;
    }
    entries.set(key, { key, data, size, accessedAt: now, createdAt: now, priority });
    bytes += size;
    evictIfNeeded();
  };

  const has = (key) => entries.has(key);

  const del = (key) => {
    const entry = entries.get(key);
    if (!entry) return false;
    bytes -= entry.size;
    entries.delete(key);
    return true;
  };

  const stats = () => ({
    hits,
    misses,
    hitRate: hits / Math.max(hits + misses, 1),
    entries: entries.size,
    bytes,
    budgetBytes,
    evictions,
  });

  const clear = () => {
    entries.clear();
    bytes = 0;
  };

  return { get, set, has, delete: del, stats, clear };
}

