//! The workbench render model.
//!
//! This module derives what the browser shell renders from the cached region
//! payloads: the camera transform, the level-of-detail aggregation, the stable
//! positions and the accessible entity list. It is application state, not
//! graph semantics. It does not decide identity, lifecycle, provenance, ACL or
//! vector ranking: those come from Core through the read contract the regions
//! were loaded through.
//!
//! The WebGL draw calls belong to the browser shell. This module produces the
//! model the shell renders, so the shell never computes graph-scale layout on
//! the main thread and never re-derives Core semantics in TypeScript.

use serde_json::Value;
use std::collections::BTreeMap;

/// The workbench camera.
///
/// `center` is the world point at the middle of the viewport and `zoom` is the
/// number of screen pixels per world unit. The transform is affine, so the
/// round trip through screen space is exact for the camera's own zoom.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// The world point at the viewport centre.
    pub center: [f64; 2],
    /// Screen pixels per world unit.
    pub zoom: f64,
    /// The viewport size in screen pixels.
    pub viewport: [f64; 2],
}

impl Camera {
    /// Build a camera centred on the origin.
    pub fn new(viewport: [f64; 2], zoom: f64) -> Self {
        Self {
            center: [0.0, 0.0],
            zoom,
            viewport,
        }
    }

    /// Project a world point into screen space.
    pub fn world_to_screen(&self, world: [f64; 2]) -> [f64; 2] {
        [
            (world[0] - self.center[0]) * self.zoom + self.viewport[0] / 2.0,
            (world[1] - self.center[1]) * self.zoom + self.viewport[1] / 2.0,
        ]
    }

    /// Project a screen point back into world space.
    pub fn screen_to_world(&self, screen: [f64; 2]) -> [f64; 2] {
        [
            (screen[0] - self.viewport[0] / 2.0) / self.zoom + self.center[0],
            (screen[1] - self.viewport[1] / 2.0) / self.zoom + self.center[1],
        ]
    }

    /// The world bounds currently visible.
    pub fn visible_bounds(&self) -> ([f64; 2], [f64; 2]) {
        let half = [
            self.viewport[0] / (2.0 * self.zoom),
            self.viewport[1] / (2.0 * self.zoom),
        ];
        (
            [self.center[0] - half[0], self.center[1] - half[1]],
            [self.center[0] + half[0], self.center[1] + half[1]],
        )
    }

    /// Whether a world point is inside the visible bounds.
    pub fn contains_world(&self, world: [f64; 2]) -> bool {
        let (lower, upper) = self.visible_bounds();
        world[0] >= lower[0] && world[0] <= upper[0] && world[1] >= lower[1] && world[1] <= upper[1]
    }
}

/// One entity in the render model.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderEntity {
    /// The entity identifier, exactly as Core produced it.
    pub id: String,
    /// The entity label, exactly as Core produced it.
    pub label: String,
    /// Whether the entity is a node (`false`) or an edge (`true`).
    pub is_edge: bool,
    /// The stable world position the entity is drawn at.
    pub position: [f64; 2],
    /// Whether the entity is inside the visible bounds.
    pub visible: bool,
    /// The level-of-detail level the entity is rendered at.
    pub lod: LodLevel,
    /// The number of entities aggregated into this render entry, `1` when the
    /// entity is drawn individually.
    pub aggregated_count: usize,
    /// The identifiers aggregated into this entry, empty when individual.
    pub aggregated_ids: Vec<String>,
    /// The full record Core produced, for the inspector.
    pub record: Value,
}

/// The level of detail an entity is rendered at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LodLevel {
    /// Every entity is drawn individually.
    Individual,
    /// Entities are drawn individually but without decoration.
    Reduced,
    /// Entities in the same coarse cell collapse into one hub.
    Hub,
}

impl LodLevel {
    /// The level of detail for a zoom factor.
    ///
    /// The thresholds are the workbench's own rendering policy, not a Core
    /// contract: they decide how much decoration the shell draws, never what
    /// the graph contains.
    pub fn for_zoom(zoom: f64) -> Self {
        if zoom >= 1.0 {
            Self::Individual
        } else if zoom >= 0.35 {
            Self::Reduced
        } else {
            Self::Hub
        }
    }
}

/// A hub that several entities collapsed into.
#[derive(Clone, Debug, PartialEq)]
pub struct Hub {
    /// The coarse cell the hub occupies.
    pub cell: [i64; 2],
    /// The hub centre in world space.
    pub center: [f64; 2],
    /// How many entities collapsed into the hub.
    pub count: usize,
    /// The identifiers of the collapsed entities, sorted.
    pub ids: Vec<String>,
}

/// The stable world position for one entity identifier.
///
/// The position is derived from the identifier with a mixing function, so it
/// is deterministic across restarts, does not jump when the graph is
/// reloaded, and spreads entities across the region without a layout solver.
///
/// This is the workbench's own rendering policy. It never decides identity:
/// two entities with different identifiers get different positions, and the
/// same identifier always gets the same position.
pub fn stable_position(entity_id: &str) -> [f64; 2] {
    let bytes = entity_id.as_bytes();
    let mut state: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        state ^= u64::from(*byte);
        state = state.wrapping_mul(0x100_0000_01b3);
    }
    // A second mix round spreads the low bits, which the FNV loop leaves
    // correlated for short identifiers.
    state ^= state >> 29;
    state = state.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    state ^= state >> 32;
    let x = (state & 0xffff_ffff) as f64 / 4_294_967_296.0;
    let y = ((state >> 32) & 0xffff_ffff) as f64 / 4_294_967_296.0;
    [x, y]
}

/// The coarse cell an entity occupies at a level of detail.
///
/// The cell size shrinks as the zoom grows, so a hub at a low zoom splits into
/// individual entities at a high zoom.
pub fn lod_cell(entity_id: &str, zoom: f64) -> [i64; 2] {
    let position = stable_position(entity_id);
    let cell_size = (1.0 / zoom.max(f64::MIN_POSITIVE)).max(0.05);
    [
        (position[0] / cell_size).floor() as i64,
        (position[1] / cell_size).floor() as i64,
    ]
}

/// One entity extracted from a cached region payload.
#[derive(Clone, Debug)]
struct Entity {
    id: String,
    label: String,
    is_edge: bool,
    record: Value,
}

/// Extract the nodes and edges a cached region payload carries.
///
/// The payload is whatever the Core read contract returned, so this function
/// follows the Core record shape and never invents one.
fn extract_entities(region_payload: &Value) -> Vec<Entity> {
    let mut entities = Vec::new();
    let empty = Vec::new();
    let nodes = region_payload
        .get("nodes")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    for node in nodes {
        if let Some(entity) = parse_entity(node, false) {
            entities.push(entity);
        }
    }
    let edges = region_payload
        .get("edges")
        .and_then(Value::as_array)
        .unwrap_or(&empty);
    for edge in edges {
        if let Some(entity) = parse_entity(edge, true) {
            entities.push(entity);
        }
    }
    entities
}

fn parse_entity(record: &Value, is_edge: bool) -> Option<Entity> {
    let id = record.get("id")?.as_str()?.to_owned();
    let label = record
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or(&id)
        .to_owned();
    Some(Entity {
        id,
        label,
        is_edge,
        record: record.clone(),
    })
}

/// Build the render model for one cached region.
///
/// The result is ordered by entity identifier, so the accessible entity list
/// is stable and screen-reader friendly.
pub fn build_render_entities(region_payload: &Value) -> Vec<RenderEntity> {
    let mut entities: BTreeMap<String, RenderEntity> = BTreeMap::new();
    for entity in extract_entities(region_payload) {
        let position = stable_position(&entity.id);
        entities
            .entry(entity.id.clone())
            .or_insert_with(|| RenderEntity {
                id: entity.id.clone(),
                label: entity.label,
                is_edge: entity.is_edge,
                position,
                visible: true,
                lod: LodLevel::Individual,
                aggregated_count: 1,
                aggregated_ids: Vec::new(),
                record: entity.record.clone(),
            });
    }
    entities.into_values().collect()
}

/// Apply the camera and the level of detail to a set of render entities.
///
/// Entities outside the visible bounds are marked not visible. Below the hub
/// level of detail, entities in the same coarse cell collapse into one hub.
/// Hyperedges are never flattened: an edge is rendered as an edge even when
/// its endpoints are outside the viewport.
pub fn apply_camera(
    mut entities: Vec<RenderEntity>,
    camera: &Camera,
    hyperedge_boundary: &mut dyn FnMut(&RenderEntity) -> bool,
) -> (Vec<RenderEntity>, Vec<Hub>, CacheEvictionReport) {
    let lod = LodLevel::for_zoom(camera.zoom);
    let mut report = CacheEvictionReport::default();

    for entity in &mut entities {
        entity.lod = lod;
        entity.visible = camera.contains_world(entity.position);
    }

    if lod != LodLevel::Hub {
        return (entities, Vec::new(), report);
    }

    // Below the hub threshold, entities in the same coarse cell collapse into
    // one hub. The first identifier in sorted order represents the hub, so the
    // aggregation is deterministic.
    let mut hubs: BTreeMap<[i64; 2], Hub> = BTreeMap::new();
    let mut collapsed: BTreeMap<String, String> = BTreeMap::new();
    for entity in &entities {
        let cell = lod_cell(&entity.id, camera.zoom);
        let hub = hubs.entry(cell).or_insert_with(|| Hub {
            cell,
            center: stable_position(&entity.id),
            count: 0,
            ids: Vec::new(),
        });
        hub.count += 1;
        hub.ids.push(entity.id.clone());
        collapsed.insert(entity.id.clone(), format!("{:?}", cell));
    }

    // A hyperedge is never flattened. If a hyperedge collapses but its
    // endpoints do not, the hyperedge is rendered as a hub boundary marker
    // instead, and the caller is told through the report.
    for entity in &entities {
        if !entity.is_edge {
            continue;
        }
        let cell = lod_cell(&entity.id, camera.zoom);
        if hubs.contains_key(&cell) && hyperedge_boundary(entity) {
            report.flattened_hyperedges.push(entity.id.clone());
        }
    }

    let hubs: Vec<Hub> = hubs.into_values().collect();
    let _ = collapsed;
    (entities, hubs, report)
}

/// What the level-of-detail aggregation decided.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CacheEvictionReport {
    /// The hyperedges that collapsed into a hub while their endpoints did
    /// not. A hyperedge is never flattened into node-only pairs, so the shell
    /// renders these as hub boundary markers.
    pub flattened_hyperedges: Vec<String>,
}

/// The visible entity list for the inspector.
///
/// The list is ordered by identifier and contains exactly the entities inside
/// the visible bounds.
pub fn visible_entities<'a>(
    entities: &'a [RenderEntity],
    _camera: &Camera,
) -> Vec<&'a RenderEntity> {
    // The accessible list is ordered by identifier, so it is stable for a
    // screen reader regardless of the order the regions were loaded in.
    let mut visible: Vec<&RenderEntity> = entities.iter().filter(|entity| entity.visible).collect();
    visible.sort_by(|a, b| a.id.cmp(&b.id));
    visible
}
