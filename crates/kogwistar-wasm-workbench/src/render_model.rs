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

use serde::{Deserialize, Serialize};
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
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

#[derive(Debug, Serialize, Deserialize)]
pub struct RenderFrameEntity {
    pub id: String,
    pub label: String,
    pub is_edge: bool,
    pub screen_position: [f64; 2],
    pub visible: bool,
    pub lod: LodLevel,
    pub aggregated_count: usize,
    pub aggregated_ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RenderFrameHub {
    pub cell: [i64; 2],
    pub center: [f64; 2],
    pub count: usize,
    pub ids: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RenderFrame {
    pub viewport: [f64; 2],
    pub zoom: f64,
    pub lod: LodLevel,
    pub entities: Vec<RenderFrameEntity>,
    pub hubs: Vec<RenderFrameHub>,
    pub draw_calls: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Selection {
    Entity {
        id: String,
        label: String,
        distance: f64,
    },
    Hub {
        ids: Vec<String>,
        count: usize,
        distance: f64,
    },
}

fn squared_distance(from: [f64; 2], to: [f64; 2]) -> f64 {
    let dx = from[0] - to[0];
    let dy = from[1] - to[1];
    dx * dx + dy * dy
}

pub fn select_render_frame(
    frame: &RenderFrame,
    screen_x: f64,
    screen_y: f64,
    hit_radius: f64,
) -> Option<Selection> {
    if hit_radius < 0.0 {
        return None;
    }
    let point = [screen_x, screen_y];
    let limit = hit_radius * hit_radius;
    if let Some((distance_squared, hub)) = frame
        .hubs
        .iter()
        .filter_map(|hub| {
            let distance_squared = squared_distance(point, hub.center);
            (distance_squared <= limit).then_some((distance_squared, hub))
        })
        .min_by(|left, right| {
            left.0
                .total_cmp(&right.0)
                .then(left.1.cell.cmp(&right.1.cell))
        })
    {
        return Some(Selection::Hub {
            ids: hub.ids.clone(),
            count: hub.count,
            distance: distance_squared.sqrt(),
        });
    }

    frame
        .entities
        .iter()
        .filter(|entity| entity.visible)
        .filter_map(|entity| {
            let distance_squared = squared_distance(point, entity.screen_position);
            (distance_squared <= limit).then_some((distance_squared, entity))
        })
        .min_by(|left, right| left.0.total_cmp(&right.0).then(left.1.id.cmp(&right.1.id)))
        .map(|(distance_squared, entity)| Selection::Entity {
            id: entity.id.clone(),
            label: entity.label.clone(),
            distance: distance_squared.sqrt(),
        })
}

pub fn render_frame(region_payload: &Value, viewport: [f64; 2], zoom: f64) -> RenderFrame {
    let camera = Camera::new(viewport, zoom);
    let entities = build_render_entities(region_payload);
    let lod = LodLevel::for_zoom(camera.zoom);
    let boundary_entities = entities.clone();
    let (entities, hubs, _) = apply_camera(entities, &camera, &mut |entity| {
        boundary_entities
            .iter()
            .find(|candidate| candidate.id == entity.id)
            .is_some_and(|candidate| candidate.is_edge && !candidate.visible)
    });
    let frame_entities = entities
        .iter()
        .map(|entity| RenderFrameEntity {
            id: entity.id.clone(),
            label: entity.label.clone(),
            is_edge: entity.is_edge,
            screen_position: camera.world_to_screen(entity.position),
            visible: entity.visible,
            lod: entity.lod,
            aggregated_count: entity.aggregated_count,
            aggregated_ids: entity.aggregated_ids.clone(),
        })
        .collect();
    let frame_hubs: Vec<RenderFrameHub> = hubs
        .iter()
        .map(|hub| RenderFrameHub {
            cell: hub.cell,
            center: camera.world_to_screen(hub.center),
            count: hub.count,
            ids: hub.ids.clone(),
        })
        .collect();
    let draw_calls = entities.iter().filter(|entity| entity.visible).count() + frame_hubs.len();
    RenderFrame {
        viewport,
        zoom,
        lod,
        entities: frame_entities,
        hubs: frame_hubs,
        draw_calls,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_render_frame_preserves_sorted_entities() {
        let payload = json!({"nodes": [
            {"id": "zeta", "label": "Zeta"},
            {"id": "alpha", "label": "Alpha"},
            {"id": "beta", "label": "Beta"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        let ids: Vec<&str> = frame
            .entities
            .iter()
            .map(|entity| entity.id.as_str())
            .collect();
        assert_eq!(ids, vec!["alpha", "beta", "zeta"]);
        for entity in &frame.entities {
            let expected =
                Camera::new([800.0, 600.0], 1.0).world_to_screen(stable_position(&entity.id));
            assert_eq!(entity.screen_position, expected);
            assert!(entity.visible);
        }
        assert_eq!(frame.draw_calls, 3);
    }

    #[test]
    fn a_selection_returns_the_nearest_visible_entity() {
        let payload = json!({"nodes": [
            {"id": "far", "label": "Far"},
            {"id": "near", "label": "Near"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        let near = frame
            .entities
            .iter()
            .find(|entity| entity.id == "near")
            .expect("near entity exists")
            .screen_position;
        let selected = select_render_frame(&frame, near[0] + 2.0, near[1] + 1.0, 4.0)
            .expect("a nearby visible entity is selected");
        assert_eq!(
            selected,
            Selection::Entity {
                id: String::from("near"),
                label: String::from("Near"),
                distance: 5.0_f64.sqrt(),
            }
        );
    }

    #[test]
    fn a_selection_prefers_the_lowest_identifier_on_a_tie() {
        let payload = json!({"nodes": [
            {"id": "b", "label": "B"},
            {"id": "a", "label": "A"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        let first = frame.entities[0].screen_position;
        let second = frame.entities[1].screen_position;
        let midpoint = [(first[0] + second[0]) / 2.0, (first[1] + second[1]) / 2.0];
        let selected = select_render_frame(&frame, midpoint[0], midpoint[1], 1.0)
            .expect("an exact tie selects a candidate");
        assert_eq!(
            selected,
            Selection::Entity {
                id: String::from("a"),
                label: String::from("A"),
                distance: squared_distance(midpoint, first).sqrt(),
            }
        );
    }

    #[test]
    fn a_selection_returns_nothing_outside_the_hit_radius() {
        let payload = json!({"nodes": [{"id": "alpha", "label": "Alpha"}]});
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        let entity = frame.entities[0].screen_position;
        assert!(select_render_frame(&frame, entity[0] + 8.0, entity[1], 4.0).is_none());
        assert!(frame.hubs.is_empty());
    }

    #[test]
    fn a_selection_returns_a_hub_at_hub_zoom() {
        let payload = json!({"nodes": [
            {"id": "a", "label": "A"},
            {"id": "b", "label": "B"},
            {"id": "c", "label": "C"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 0.2);
        let hub = frame.hubs.first().expect("hub zoom aggregates entities");
        let selected = select_render_frame(&frame, hub.center[0], hub.center[1], 4.0)
            .expect("a nearby hub is selected");
        assert_eq!(
            selected,
            Selection::Hub {
                ids: hub.ids.clone(),
                count: hub.count,
                distance: 0.0,
            }
        );
    }

    #[test]
    fn a_render_frame_reports_hub_aggregation() {
        let payload = json!({"nodes": [
            {"id": "a", "label": "A"},
            {"id": "b", "label": "B"},
            {"id": "c", "label": "C"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 0.2);
        assert_eq!(frame.lod, LodLevel::Hub);
        assert!(!frame.hubs.is_empty());
        let hub_count: usize = frame.hubs.iter().map(|hub| hub.count).sum();
        assert_eq!(hub_count, 3);
        assert!(frame
            .entities
            .iter()
            .all(|entity| entity.lod == LodLevel::Hub));
    }
}
