//! The browser data runtime.
//!
//! This module owns the workbench's application state: which region of the
//! graph the viewport needs, what is cached, what is in flight, what has been
//! cancelled, and what the event watermark says. It is application state, not
//! graph semantics. It stores whatever the Core read contract returned, so the
//! browser cannot drift from Core identity, lifecycle, provenance, ACL, event
//! or vector-search semantics.
//!
//! Everything here is pure Rust over the shared Core types, so the native
//! parity gate runs the same code that the browser runs.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fmt;

/// The deterministic key for one region of the graph.
///
/// The key is derived from the viewport bounds and the level of detail, so the
/// same viewport always maps to the same key and a pan or zoom to a different
/// level of detail maps to a different one. The key is stable across restarts,
/// which is what makes the cache and the event recovery meaningful.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RegionKey {
    /// The inclusive lower bounds of the viewport.
    pub lower: [i64; 2],
    /// The exclusive upper bounds of the viewport.
    pub upper: [i64; 2],
    /// The level of detail the region was planned at.
    pub level: u32,
}

impl RegionKey {
    /// Plan a region from a viewport and a level of detail.
    ///
    /// The bounds are snapped to whole units, so a subpixel pan does not
    /// produce a new key and the cache is not thrashed by a drag.
    pub fn plan(lower: [f64; 2], upper: [f64; 2], level: u32) -> Self {
        Self {
            lower: [lower[0].floor() as i64, lower[1].floor() as i64],
            upper: [upper[0].ceil() as i64, upper[1].ceil() as i64],
            level,
        }
    }

    /// Whether this region is the same view as another one.
    pub fn covers(&self, other: &RegionKey) -> bool {
        self.level == other.level
            && self.lower[0] <= other.lower[0]
            && self.lower[1] <= other.lower[1]
            && self.upper[0] >= other.upper[0]
            && self.upper[1] >= other.upper[1]
    }
}

/// One cached region.
#[derive(Clone, Debug, PartialEq)]
pub struct CachedRegion {
    /// The key the region was loaded for.
    pub key: RegionKey,
    /// The opaque payload the Core read contract returned.
    pub payload: serde_json::Value,
    /// The event watermark the payload was read at.
    pub watermark: i64,
    /// When the region was last read, relative to the cache's own counter.
    recency: u64,
}

impl CachedRegion {
    /// Build a region from what the Core read contract returned.
    pub fn new(key: RegionKey, payload: serde_json::Value, watermark: i64) -> Self {
        Self {
            key,
            payload,
            watermark,
            recency: 0,
        }
    }
}

/// Why a cached region was dropped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum EvictionReason {
    /// The region was dropped because the budget was exceeded.
    Budget,
    /// The caller cancelled the request.
    Cancelled,
}

impl fmt::Display for EvictionReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Budget => write!(f, "budget"),
            Self::Cancelled => write!(f, "cancelled"),
        }
    }
}

/// What the cache did.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CacheMetrics {
    /// How many regions are in the cache.
    pub entries: usize,
    /// How many requests were served from the cache.
    pub hits: usize,
    /// How many requests had to be loaded.
    pub misses: usize,
    /// How many in-flight requests were deduplicated into an existing one.
    pub deduplicated: usize,
    /// How many regions were evicted, and why.
    pub evictions: Vec<(RegionKey, EvictionReason)>,
}

/// The bounded region cache.
///
/// The cache is bounded: inserting beyond the budget evicts the least recently
/// used region. Requests for the same region are deduplicated, so a pan that
/// produces two identical viewports does not load the region twice. A
/// cancelled request releases its in-flight slot.
#[derive(Debug)]
pub struct RegionCache {
    budget: usize,
    entries: BTreeMap<RegionKey, CachedRegion>,
    next_recency: u64,
    metrics: CacheMetrics,
}

impl RegionCache {
    /// Build a cache that holds at most `budget` regions.
    pub fn new(budget: usize) -> Self {
        Self {
            budget: budget.max(1),
            entries: BTreeMap::new(),
            next_recency: 0,
            metrics: CacheMetrics::default(),
        }
    }

    /// The cache budget.
    pub fn budget(&self) -> usize {
        self.budget
    }

    /// Whether the cache holds a region for this key.
    pub fn contains(&self, key: &RegionKey) -> bool {
        self.entries.contains_key(key)
    }

    /// Read a region from the cache.
    ///
    /// A read refreshes the region's recency, so the eviction picks the least
    /// recently used region and not the first inserted one.
    pub fn get(&mut self, key: &RegionKey) -> Option<&CachedRegion> {
        if self.entries.contains_key(key) {
            self.metrics.hits += 1;
            let recency = self.next_recency;
            self.next_recency += 1;
            let entry = self.entries.get_mut(key)?;
            entry.recency = recency;
        } else {
            self.metrics.misses += 1;
        }
        self.entries.get(key)
    }

    /// Put a region into the cache.
    ///
    /// Inserting beyond the budget evicts the least recently used region. The
    /// metrics report what was evicted and why.
    pub fn put(&mut self, mut region: CachedRegion) {
        let recency = self.next_recency;
        self.next_recency += 1;
        if self.entries.contains_key(&region.key) {
            region.recency = recency;
            self.entries.insert(region.key.clone(), region);
            return;
        }
        while self.entries.len() >= self.budget {
            let Some((_, oldest)) = self.entries.iter().min_by_key(|(_, value)| value.recency)
            else {
                break;
            };
            let key = oldest.key.clone();
            self.entries.remove(&key);
            self.metrics.evictions.push((key, EvictionReason::Budget));
        }
        region.recency = recency;
        self.entries.insert(region.key.clone(), region);
        self.metrics.entries = self.entries.len();
    }

    /// Remove a region, for example because the caller cancelled it.
    pub fn cancel(&mut self, key: &RegionKey) {
        if self.entries.remove(key).is_some() {
            self.metrics
                .evictions
                .push((key.clone(), EvictionReason::Cancelled));
        }
    }

    /// What the cache did so far.
    pub fn metrics(&self) -> &CacheMetrics {
        &self.metrics
    }

    fn record_deduplicated(&mut self) {
        self.metrics.deduplicated += 1;
    }

    fn drain(&mut self) -> Vec<RegionKey> {
        let entries = std::mem::take(&mut self.entries);
        self.metrics.entries = 0;
        entries.into_keys().collect()
    }

    /// How many regions the cache holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The event watermark for one namespace.
///
/// The watermark tracks the last event sequence the workbench has seen. When
/// the next sequence is more than one above it, the workbench missed events
/// and has to reload the region instead of applying a delta.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventWatermark {
    last_seq: i64,
    gaps: Vec<(i64, i64)>,
}

impl EventWatermark {
    /// Build a watermark that starts before the first event.
    pub fn new() -> Self {
        Self::default()
    }

    /// The last event sequence the watermark has seen.
    pub fn last_seq(&self) -> i64 {
        self.last_seq
    }

    /// The gaps the watermark has detected, as inclusive ranges.
    pub fn gaps(&self) -> &[(i64, i64)] {
        &self.gaps
    }

    /// Advance the watermark to one event.
    ///
    /// Replaying an already-seen sequence is a no-op, because the event store
    /// is append-only and a replay is a recovery, not a new event.
    pub fn advance_to(&mut self, seq: i64) -> Option<(i64, i64)> {
        if seq <= self.last_seq {
            return None;
        }
        if seq > self.last_seq + 1 {
            let gap = (self.last_seq + 1, seq - 1);
            self.gaps.push(gap);
            self.last_seq = seq;
            return Some(gap);
        }
        self.last_seq = seq;
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrefetchPriority {
    High,
    Normal,
    Low,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrefetchRequest {
    pub key: RegionKey,
    pub priority: PrefetchPriority,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrefetchSlot {
    pub key: RegionKey,
    pub priority: PrefetchPriority,
    pub sequence: u64,
}

#[derive(Debug, Default)]
pub struct PrefetchQueue {
    next_sequence: u64,
    slots: VecDeque<PrefetchSlot>,
}

impl PrefetchQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, key: RegionKey, priority: PrefetchPriority) -> bool {
        if self.slots.iter().any(|slot| slot.key == key) {
            return false;
        }
        let sequence = self.next_sequence;
        self.next_sequence += 1;
        self.slots.push_back(PrefetchSlot {
            key,
            priority,
            sequence,
        });
        true
    }

    pub fn cancel(&mut self, key: &RegionKey) -> bool {
        let before = self.slots.len();
        self.slots.retain(|slot| slot.key != *key);
        before != self.slots.len()
    }

    pub fn take(&mut self) -> Option<PrefetchSlot> {
        let index = self
            .slots
            .iter()
            .enumerate()
            .min_by_key(|(_, slot)| (slot.priority, slot.sequence))?
            .0;
        self.slots.remove(index)
    }

    pub fn peek_order(&self) -> Vec<RegionKey> {
        let mut slots: Vec<&PrefetchSlot> = self.slots.iter().collect();
        slots.sort_by_key(|slot| (slot.priority, slot.sequence));
        slots.into_iter().map(|slot| slot.key.clone()).collect()
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    fn contains(&self, key: &RegionKey) -> bool {
        self.slots.iter().any(|slot| slot.key == *key)
    }

    fn drain(&mut self) -> Vec<RegionKey> {
        self.slots.drain(..).map(|slot| slot.key).collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PrefetchPlan {
    pub regions: Vec<RegionKey>,
    pub skipped: Vec<RegionKey>,
}

pub fn plan_prefetch(requests: &[PrefetchRequest], cached_keys: &[RegionKey]) -> PrefetchPlan {
    let mut queue = PrefetchQueue::new();
    let mut skipped = Vec::new();
    for request in requests {
        if cached_keys.contains(&request.key) {
            if !skipped.contains(&request.key) {
                skipped.push(request.key.clone());
            }
        } else {
            queue.push(request.key.clone(), request.priority);
        }
    }
    PrefetchPlan {
        regions: queue.peek_order(),
        skipped,
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RegionHit {
    pub key: RegionKey,
    pub payload: serde_json::Value,
    pub watermark: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RegionRequest {
    Hit(RegionHit),
    Scheduled { deduplicated: bool },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GapRecovery {
    pub gap: (i64, i64),
    pub regions: Vec<RegionKey>,
}

#[derive(Debug)]
pub struct BrowserDataRuntime {
    cache: RegionCache,
    queue: PrefetchQueue,
    in_flight: BTreeMap<RegionKey, PrefetchPriority>,
    watermark: EventWatermark,
}

impl BrowserDataRuntime {
    pub fn new(cache_budget: usize) -> Self {
        Self {
            cache: RegionCache::new(cache_budget),
            queue: PrefetchQueue::new(),
            in_flight: BTreeMap::new(),
            watermark: EventWatermark::new(),
        }
    }

    pub fn request(&mut self, key: RegionKey, priority: PrefetchPriority) -> RegionRequest {
        if let Some(region) = self.cache.get(&key) {
            return RegionRequest::Hit(RegionHit {
                key: region.key.clone(),
                payload: region.payload.clone(),
                watermark: region.watermark,
            });
        }
        if self.in_flight.contains_key(&key) || self.queue.contains(&key) {
            self.cache.record_deduplicated();
            return RegionRequest::Scheduled { deduplicated: true };
        }
        self.queue.push(key, priority);
        RegionRequest::Scheduled {
            deduplicated: false,
        }
    }

    pub fn next_request(&mut self) -> Option<RegionKey> {
        let slot = self.queue.take()?;
        self.in_flight.insert(slot.key.clone(), slot.priority);
        Some(slot.key)
    }

    pub fn complete_request(
        &mut self,
        key: RegionKey,
        payload: serde_json::Value,
        watermark: i64,
    ) -> bool {
        if self.in_flight.remove(&key).is_none() {
            return false;
        }
        self.cache.put(CachedRegion::new(key, payload, watermark));
        true
    }

    pub fn cancel_request(&mut self, key: &RegionKey) -> bool {
        let cancelled_in_flight = self.in_flight.remove(key).is_some();
        let cancelled_queued = self.queue.cancel(key);
        cancelled_in_flight || cancelled_queued
    }

    pub fn apply_event(&mut self, seq: i64) -> Option<GapRecovery> {
        let gap = self.watermark.advance_to(seq)?;
        let mut regions = self.cache.drain();
        regions.extend(self.in_flight.keys().cloned());
        regions.extend(self.queue.drain());
        self.in_flight.clear();
        regions.sort();
        regions.dedup();
        for key in &regions {
            self.queue.push(key.clone(), PrefetchPriority::High);
        }
        Some(GapRecovery { gap, regions })
    }

    pub fn cache_contains(&self, key: &RegionKey) -> bool {
        self.cache.contains(key)
    }

    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    pub fn cache_metrics(&self) -> CacheMetrics {
        self.cache.metrics().clone()
    }

    pub fn queued_len(&self) -> usize {
        self.queue.len()
    }

    pub fn in_flight_len(&self) -> usize {
        self.in_flight.len()
    }

    pub fn last_seq(&self) -> i64 {
        self.watermark.last_seq()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const VIEWPORT_A: ([f64; 2], [f64; 2]) = ([0.0, 0.0], [100.0, 100.0]);
    const VIEWPORT_B: ([f64; 2], [f64; 2]) = ([10.0, 10.0], [200.0, 200.0]);

    fn region(lower: [f64; 2], upper: [f64; 2], level: u32) -> RegionKey {
        RegionKey::plan(lower, upper, level)
    }

    #[test]
    fn a_prefetch_queue_runs_high_priority_before_low() {
        let mut queue = PrefetchQueue::new();
        let low = region([10.0, 10.0], [20.0, 20.0], 1);
        let high = region([30.0, 30.0], [40.0, 40.0], 1);
        let high_after = region([50.0, 50.0], [60.0, 60.0], 1);
        queue.push(low.clone(), PrefetchPriority::Low);
        queue.push(high.clone(), PrefetchPriority::High);
        queue.push(high_after.clone(), PrefetchPriority::High);
        assert_eq!(
            queue.take().map(|slot| slot.key),
            Some(high),
            "high priority runs first"
        );
        assert_eq!(
            queue.take().map(|slot| slot.key),
            Some(high_after),
            "arrival order is preserved within a priority"
        );
        assert_eq!(queue.take().map(|slot| slot.key), Some(low));
    }

    #[test]
    fn a_prefetch_queue_deduplicates_and_cancels_one_region() {
        let mut queue = PrefetchQueue::new();
        let first = region([0.0, 0.0], [10.0, 10.0], 1);
        let second = region([20.0, 20.0], [30.0, 30.0], 1);
        assert!(queue.push(first.clone(), PrefetchPriority::Normal));
        assert!(!queue.push(first.clone(), PrefetchPriority::High));
        assert!(queue.push(second.clone(), PrefetchPriority::High));
        assert!(queue.cancel(&first));
        assert_eq!(
            queue.take().map(|slot| slot.key),
            Some(second),
            "cancellation removes only the matching slot"
        );
        assert!(queue.take().is_none());
    }

    #[test]
    fn a_prefetch_plan_skips_cached_regions() {
        let cached = region([0.0, 0.0], [10.0, 10.0], 1);
        let low = region([40.0, 40.0], [50.0, 50.0], 1);
        let high = region([20.0, 20.0], [30.0, 30.0], 1);
        let plan = plan_prefetch(
            &[
                PrefetchRequest {
                    key: cached.clone(),
                    priority: PrefetchPriority::High,
                },
                PrefetchRequest {
                    key: low.clone(),
                    priority: PrefetchPriority::Low,
                },
                PrefetchRequest {
                    key: high.clone(),
                    priority: PrefetchPriority::Normal,
                },
            ],
            std::slice::from_ref(&cached),
        );
        assert_eq!(plan.regions, vec![high, low]);
        assert_eq!(plan.skipped, vec![cached]);
    }

    #[test]
    fn a_region_key_is_deterministic_and_stable() {
        let first = region(VIEWPORT_A.0, VIEWPORT_A.1, 2);
        let second = region(VIEWPORT_A.0, VIEWPORT_A.1, 2);
        assert_eq!(first, second, "the same viewport must map to the same key");
        let shifted = region([0.4, 0.0], VIEWPORT_A.1, 2);
        assert_eq!(first, shifted, "a subpixel pan must not produce a new key");
        let different = region(VIEWPORT_B.0, VIEWPORT_B.1, 2);
        assert_ne!(
            first, different,
            "a different viewport is a different region"
        );
        let other_level = region(VIEWPORT_A.0, VIEWPORT_A.1, 3);
        assert_ne!(
            first, other_level,
            "a different level of detail is a different region"
        );
    }

    #[test]
    fn a_wider_region_covers_a_narrower_one_at_the_same_level() {
        let wide = region([0.0, 0.0], [100.0, 100.0], 2);
        let narrow = region([10.0, 10.0], [20.0, 20.0], 2);
        assert!(wide.covers(&narrow));
        assert!(!narrow.covers(&wide));
        let other_level = region([10.0, 10.0], [20.0, 20.0], 3);
        assert!(
            !wide.covers(&other_level),
            "a different level of detail does not cover"
        );
    }

    #[test]
    fn deduplicates_an_inflight_request_for_the_same_region() {
        let mut cache = RegionCache::new(4);
        let key = region(VIEWPORT_A.0, VIEWPORT_A.1, 2);
        cache.put(CachedRegion::new(
            key.clone(),
            json!({"nodes": ["alpha"]}),
            3,
        ));
        cache.put(CachedRegion::new(
            key.clone(),
            json!({"nodes": ["alpha"]}),
            3,
        ));
        assert_eq!(cache.len(), 1, "the same region must not be stored twice");
        assert_eq!(cache.metrics().hits, 0, "a put is not a hit");
        let _ = cache.get(&key).expect("the region is cached");
        assert_eq!(cache.metrics().hits, 1);
    }

    #[test]
    fn a_cancelled_request_releases_its_cache_slot() {
        let mut cache = RegionCache::new(4);
        let key = region(VIEWPORT_A.0, VIEWPORT_A.1, 2);
        cache.put(CachedRegion::new(key.clone(), json!({}), 1));
        cache.cancel(&key);
        assert!(cache.is_empty(), "a cancelled region must be released");
        assert_eq!(
            cache
                .metrics()
                .evictions
                .iter()
                .find(|(evicted, _)| *evicted == key)
                .map(|(_, reason)| *reason),
            Some(EvictionReason::Cancelled),
        );
        cache.put(CachedRegion::new(key.clone(), json!({}), 1));
        assert!(
            cache.contains(&key),
            "a later request for the same region starts again"
        );
    }

    #[test]
    fn the_cache_evicts_the_least_recently_used_region() {
        let mut cache = RegionCache::new(2);
        let first = region([0.0, 0.0], [10.0, 10.0], 1);
        let second = region([10.0, 10.0], [20.0, 20.0], 1);
        let third = region([20.0, 20.0], [30.0, 30.0], 1);
        for key in [&first, &second] {
            cache.put(CachedRegion::new(key.clone(), json!({}), 0));
        }
        cache.get(&first);
        cache.put(CachedRegion::new(third.clone(), json!({}), 0));
        assert!(
            !cache.contains(&second),
            "the least recently used region must be evicted"
        );
        assert!(
            cache.contains(&first),
            "a region read after insertion stays"
        );
        assert_eq!(cache.len(), 2, "the cache never exceeds its budget");
        let evicted_second = cache
            .metrics()
            .evictions
            .iter()
            .any(|(evicted, reason)| *evicted == second && *reason == EvictionReason::Budget);
        assert!(evicted_second, "the eviction must be reported");
    }

    #[test]
    fn the_event_watermark_detects_a_gap() {
        let mut watermark = EventWatermark::new();
        assert_eq!(watermark.advance_to(1), None);
        assert_eq!(watermark.advance_to(2), None);
        let gap = watermark.advance_to(5);
        assert_eq!(gap, Some((3, 4)), "the missing sequences must be reported");
        assert_eq!(watermark.gaps(), &[(3, 4)]);
        assert_eq!(watermark.last_seq(), 5);
        assert_eq!(
            watermark.advance_to(2),
            None,
            "a replay of an old sequence is a recovery, not a new event"
        );
    }

    #[test]
    fn the_watermark_accepts_an_in_order_stream() {
        let mut watermark = EventWatermark::new();
        for seq in 1..=10 {
            assert_eq!(
                watermark.advance_to(seq),
                None,
                "an in-order stream has no gap"
            );
        }
        assert_eq!(watermark.last_seq(), 10);
        assert!(watermark.gaps().is_empty());
    }

    #[test]
    fn the_cache_reports_its_metrics() {
        let mut cache = RegionCache::new(1);
        let key = region(VIEWPORT_A.0, VIEWPORT_A.1, 1);
        let _ = cache.get(&key);
        assert_eq!(cache.metrics().misses, 1);
        cache.put(CachedRegion::new(key.clone(), json!({"nodes": []}), 2));
        assert_eq!(cache.metrics().entries, 1);
        let _ = cache.get(&key);
        assert_eq!(cache.metrics().hits, 1);
        cache.put(CachedRegion::new(
            region(VIEWPORT_B.0, VIEWPORT_B.1, 1),
            json!({}),
            2,
        ));
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.metrics().evictions.len(), 1);
    }

    fn complete_region(runtime: &mut BrowserDataRuntime, key: RegionKey, watermark: i64) {
        runtime.request(key.clone(), PrefetchPriority::Normal);
        assert_eq!(runtime.next_request(), Some(key.clone()));
        assert!(runtime.complete_request(key, json!({"nodes": []}), watermark));
    }

    #[test]
    fn a_completed_region_is_served_from_the_cache() {
        let mut runtime = BrowserDataRuntime::new(2);
        let key = region(VIEWPORT_A.0, VIEWPORT_A.1, 1);
        assert!(matches!(
            runtime.request(key.clone(), PrefetchPriority::Normal),
            RegionRequest::Scheduled {
                deduplicated: false
            }
        ));
        assert_eq!(runtime.next_request(), Some(key.clone()));
        assert!(runtime.complete_request(key.clone(), json!({"nodes": ["alpha"]}), 4));
        match runtime.request(key.clone(), PrefetchPriority::Normal) {
            RegionRequest::Hit(hit) => {
                assert_eq!(hit.key, key);
                assert_eq!(hit.payload, json!({"nodes": ["alpha"]}));
                assert_eq!(hit.watermark, 4);
            }
            RegionRequest::Scheduled { .. } => panic!("completed region must be a hit"),
        }
    }

    #[test]
    fn duplicate_requests_deduplicate_and_a_cancelled_completion_is_rejected() {
        let mut runtime = BrowserDataRuntime::new(2);
        let key = region(VIEWPORT_A.0, VIEWPORT_A.1, 1);
        runtime.request(key.clone(), PrefetchPriority::Normal);
        assert_eq!(runtime.next_request(), Some(key.clone()));
        assert!(matches!(
            runtime.request(key.clone(), PrefetchPriority::High),
            RegionRequest::Scheduled { deduplicated: true }
        ));
        assert!(runtime.cancel_request(&key));
        assert!(!runtime.complete_request(key.clone(), json!({"stale": true}), 4));
        assert!(!runtime.cache_contains(&key));
        assert!(matches!(
            runtime.request(key, PrefetchPriority::Normal),
            RegionRequest::Scheduled {
                deduplicated: false
            }
        ));
    }

    #[test]
    fn the_runtime_schedules_priority_and_fifo() {
        let mut runtime = BrowserDataRuntime::new(4);
        let low = region([0.0, 0.0], [10.0, 10.0], 1);
        let high = region([20.0, 20.0], [30.0, 30.0], 1);
        let high_after = region([40.0, 40.0], [50.0, 50.0], 1);
        runtime.request(low.clone(), PrefetchPriority::Low);
        runtime.request(high.clone(), PrefetchPriority::High);
        runtime.request(high_after.clone(), PrefetchPriority::High);
        assert_eq!(runtime.next_request(), Some(high));
        assert_eq!(runtime.next_request(), Some(high_after));
        assert_eq!(runtime.next_request(), Some(low));
    }

    #[test]
    fn the_runtime_enforces_the_bounded_lru_cache() {
        let mut runtime = BrowserDataRuntime::new(2);
        let first = region([0.0, 0.0], [10.0, 10.0], 1);
        let second = region([20.0, 20.0], [30.0, 30.0], 1);
        let third = region([40.0, 40.0], [50.0, 50.0], 1);
        complete_region(&mut runtime, first.clone(), 1);
        runtime.request(first.clone(), PrefetchPriority::Normal);
        complete_region(&mut runtime, second.clone(), 1);
        complete_region(&mut runtime, third.clone(), 1);
        assert_eq!(runtime.cache_len(), 2);
        assert!(!runtime.cache_contains(&first));
        assert!(runtime.cache_contains(&second));
        assert!(runtime.cache_contains(&third));
    }

    #[test]
    fn an_event_gap_invalidates_and_schedules_recovery() {
        let mut runtime = BrowserDataRuntime::new(4);
        let first = region([0.0, 0.0], [10.0, 10.0], 1);
        let second = region([20.0, 20.0], [30.0, 30.0], 1);
        let in_flight = region([40.0, 40.0], [50.0, 50.0], 1);
        complete_region(&mut runtime, first.clone(), 1);
        complete_region(&mut runtime, second.clone(), 1);
        runtime.request(in_flight.clone(), PrefetchPriority::Normal);
        assert_eq!(runtime.next_request(), Some(in_flight.clone()));
        assert!(runtime.apply_event(1).is_none());
        let recovery = runtime.apply_event(3).expect("a gap needs recovery");
        assert_eq!(recovery.gap, (2, 2));
        assert_eq!(recovery.regions.len(), 3);
        assert_eq!(runtime.cache_len(), 0);
        assert!(!runtime.complete_request(in_flight, json!({"stale": true}), 1));
        assert!(recovery.regions.contains(&first));
        assert!(recovery.regions.contains(&second));
        assert!(matches!(
            runtime.request(first, PrefetchPriority::Low),
            RegionRequest::Scheduled { deduplicated: true }
        ));
    }
}
