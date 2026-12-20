# Phase 2 -- Browser Data Runtime (kogwistar-wasm-workbench)

## Status

Planned. Exit gate: drag and pan is not blocked by a slow query, and the cache is bounded.

## Requirements (from ADR pack)

1. Viewport planner and region keys.
2. Worker-owned cache and in-flight request deduplication.
3. Cancellation, priority, and prefetch.
4. Event watermark and gap recovery.
5. Cache budget and eviction metrics.

## Modules

- rowser/viewport_planner.mjs — world bounds, region keys, prefetch ring
- rowser/worker_cache.mjs — LRU cache, size budget, hit/miss stats
- rowser/request_queue.mjs — AbortController cancellation, priority ordering, dedup
- rowser/event_watermark.mjs — durable last_seq, gap detection + recovery

## Exit gate tests

1. Region keys stable across pan/zoom at same zoom level
2. Concurrent requests for same region return same promise (dedup)
3. Aborted requests don't store stale data
4. Visible regions (priority 0) fetch before prefetch (priority 1)
5. Adjacent regions populated after viewport stabilizes 150ms
6. Replay resumes from last_seq after reload
7. Missing sequences refetched and replayed before continuing
8. Entries evicted when bytes exceed budget, LRU order respected
9. Drag/pan frame time stays under budget during concurrent fetches
10. Cache bytes never exceed budgetBytes

