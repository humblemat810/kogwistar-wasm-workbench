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
use std::collections::{BTreeMap, BTreeSet};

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderFrameEntity {
    pub id: String,
    pub label: String,
    pub is_edge: bool,
    #[serde(default)]
    pub record: Value,
    pub screen_position: [f64; 2],
    pub visible: bool,
    pub lod: LodLevel,
    pub aggregated_count: usize,
    pub aggregated_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderFrameHub {
    pub cell: [i64; 2],
    pub center: [f64; 2],
    pub count: usize,
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderFrameEdge {
    pub id: String,
    pub label: String,
    pub is_hyperedge: bool,
    pub endpoint_ids: Vec<String>,
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub endpoint_positions: Vec<[f64; 2]>,
    pub center: [f64; 2],
    pub visible: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RenderFrame {
    pub viewport: [f64; 2],
    pub zoom: f64,
    pub lod: LodLevel,
    pub entities: Vec<RenderFrameEntity>,
    pub hubs: Vec<RenderFrameHub>,
    pub edges: Vec<RenderFrameEdge>,
    pub draw_calls: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccessibleEntity {
    pub id: String,
    pub label: String,
    pub is_edge: bool,
    pub lod: LodLevel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccessibleHub {
    pub cell: [i64; 2],
    pub count: usize,
    pub ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AccessibleList {
    pub entities: Vec<AccessibleEntity>,
    pub hubs: Vec<AccessibleHub>,
}

pub fn accessible_render_frame(frame: &RenderFrame) -> AccessibleList {
    let mut entities: Vec<&RenderFrameEntity> = if frame.lod == LodLevel::Hub {
        Vec::new()
    } else {
        frame
            .entities
            .iter()
            .filter(|entity| entity.visible)
            .collect()
    };
    entities.sort_by(|left, right| left.id.cmp(&right.id));
    let mut hubs = frame.hubs.clone();
    hubs.sort_by_key(|hub| hub.cell);
    AccessibleList {
        entities: entities
            .into_iter()
            .map(|entity| AccessibleEntity {
                id: entity.id.clone(),
                label: entity.label.clone(),
                is_edge: entity.is_edge,
                lod: entity.lod,
            })
            .collect(),
        hubs: hubs
            .into_iter()
            .map(|hub| AccessibleHub {
                cell: hub.cell,
                count: hub.count,
                ids: hub.ids,
            })
            .collect(),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InspectionTarget {
    Entity(String),
    Hub([i64; 2]),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Inspection {
    Entity {
        id: String,
        label: String,
        is_edge: bool,
        record: Value,
    },
    Hub {
        cell: [i64; 2],
        count: usize,
        ids: Vec<String>,
    },
}

pub fn inspect_render_frame(frame: &RenderFrame, target: &InspectionTarget) -> Option<Inspection> {
    match target {
        InspectionTarget::Entity(id) if frame.lod != LodLevel::Hub => frame
            .entities
            .iter()
            .find(|entity| entity.visible && entity.id == *id)
            .map(|entity| Inspection::Entity {
                id: entity.id.clone(),
                label: entity.label.clone(),
                is_edge: entity.is_edge,
                record: entity.record.clone(),
            }),
        InspectionTarget::Entity(_) => None,
        InspectionTarget::Hub(cell) => {
            frame
                .hubs
                .iter()
                .find(|hub| hub.cell == *cell)
                .map(|hub| Inspection::Hub {
                    cell: hub.cell,
                    count: hub.count,
                    ids: hub.ids.clone(),
                })
        }
    }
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LocalLayout {
    pub frame: RenderFrame,
    pub collision_groups: usize,
    pub moved_entities: usize,
    pub remaining_collisions: Option<usize>,
}

fn count_remaining_collisions(frame: &RenderFrame, min_separation: f64) -> usize {
    let mut grid = BTreeMap::<[i64; 2], Vec<[f64; 2]>>::new();
    let mut collisions = 0;
    let limit = min_separation * min_separation;
    for entity in frame.entities.iter().filter(|entity| entity.visible) {
        let position = entity.screen_position;
        let cell = [
            (position[0] / min_separation).floor() as i64,
            (position[1] / min_separation).floor() as i64,
        ];
        for x in (cell[0] - 1)..=(cell[0] + 1) {
            for y in (cell[1] - 1)..=(cell[1] + 1) {
                if let Some(others) = grid.get(&[x, y]) {
                    collisions += others
                        .iter()
                        .filter(|other| squared_distance(position, **other) < limit)
                        .count();
                }
            }
        }
        grid.entry(cell).or_default().push(position);
    }
    collisions
}

fn position_is_free(
    grid: &BTreeMap<[i64; 2], Vec<[f64; 2]>>,
    position: [f64; 2],
    min_separation: f64,
) -> bool {
    let cell = [
        (position[0] / min_separation).floor() as i64,
        (position[1] / min_separation).floor() as i64,
    ];
    let limit = min_separation * min_separation;
    for x in (cell[0] - 1)..=(cell[0] + 1) {
        for y in (cell[1] - 1)..=(cell[1] + 1) {
            if grid.get(&[x, y]).is_some_and(|others| {
                others
                    .iter()
                    .any(|other| squared_distance(position, *other) < limit)
            }) {
                return false;
            }
        }
    }
    true
}

fn free_group_position(
    center: [f64; 2],
    columns: usize,
    rows: usize,
    next_slot: &mut usize,
    grid: &mut BTreeMap<[i64; 2], Vec<[f64; 2]>>,
    min_separation: f64,
) -> [f64; 2] {
    loop {
        let column = *next_slot % columns;
        let row = *next_slot / columns;
        *next_slot += 1;
        let position = [
            center[0] + (column as f64 - (columns - 1) as f64 / 2.0) * min_separation,
            center[1] + (row as f64 - (rows - 1) as f64 / 2.0) * min_separation,
        ];
        if position_is_free(grid, position, min_separation) {
            let cell = [
                (position[0] / min_separation).floor() as i64,
                (position[1] / min_separation).floor() as i64,
            ];
            grid.entry(cell).or_default().push(position);
            return position;
        }
    }
}

pub fn local_layout(frame: &RenderFrame, min_separation: f64) -> LocalLayout {
    let mut layout = frame.clone();
    if !min_separation.is_finite() || min_separation <= 0.0 {
        return LocalLayout {
            frame: layout,
            collision_groups: 0,
            moved_entities: 0,
            remaining_collisions: None,
        };
    }
    let mut groups = BTreeMap::<[i64; 2], Vec<usize>>::new();
    for (index, entity) in frame.entities.iter().enumerate() {
        if entity.visible {
            let cell = [
                (entity.screen_position[0] / min_separation).floor() as i64,
                (entity.screen_position[1] / min_separation).floor() as i64,
            ];
            groups.entry(cell).or_default().push(index);
        }
    }
    let mut collision_groups = 0;
    let mut moved_entities = 0;
    let mut placed = BTreeMap::<[i64; 2], Vec<[f64; 2]>>::new();
    for indices in groups.values().filter(|indices| indices.len() == 1) {
        let position = frame.entities[indices[0]].screen_position;
        let cell = [
            (position[0] / min_separation).floor() as i64,
            (position[1] / min_separation).floor() as i64,
        ];
        placed.entry(cell).or_default().push(position);
    }
    for (_, mut indices) in groups {
        if indices.len() < 2 {
            continue;
        }
        indices.sort_by(|left, right| frame.entities[*left].id.cmp(&frame.entities[*right].id));
        collision_groups += 1;
        moved_entities += indices.len();
        let count = indices.len();
        let center = indices.iter().fold([0.0, 0.0], |mut center, index| {
            let position = frame.entities[*index].screen_position;
            center[0] += position[0] / count as f64;
            center[1] += position[1] / count as f64;
            center
        });
        let columns = (count as f64).sqrt().ceil() as usize;
        let rows = count.div_ceil(columns);
        let mut next_slot = 0;
        for index in indices {
            layout.entities[index].screen_position = free_group_position(
                center,
                columns,
                rows,
                &mut next_slot,
                &mut placed,
                min_separation,
            );
        }
    }
    let remaining_collisions = count_remaining_collisions(&layout, min_separation);
    layout.edges = build_render_edges(&layout.entities);
    LocalLayout {
        frame: layout,
        collision_groups,
        moved_entities,
        remaining_collisions: Some(remaining_collisions),
    }
}

pub fn dense_region_payload() -> Value {
    dense_region_payload_with_shape(128, 8, 5)
}

pub fn dense_region_payload_with_shape(
    node_count: usize,
    edges_per_node: usize,
    hyperedge_participants: usize,
) -> Value {
    assert!(
        node_count >= 3,
        "a dense fixture needs at least three nodes"
    );
    let nodes: Vec<Value> = (0..node_count)
        .map(|index| {
            let id = format!("node-{index:04}");
            let cluster = index % 8;
            let embedding = vec![
                cluster as f64 * 3.0 + (index % 7) as f64 * 0.05,
                (index % 11) as f64 * 0.03,
                (index % 13) as f64 * 0.02,
                cluster as f64 * 2.5 + (index % 5) as f64 * 0.04,
                cluster as f64 * 2.0 + (index % 3) as f64 * 0.03,
                cluster as f64 * 1.5 + (index % 2) as f64 * 0.02,
                (index % 17) as f64 * 0.01,
                cluster as f64 + (index % 4) as f64 * 0.02,
            ];
            serde_json::json!({
                "id": id,
                "label": id,
                "embedding": embedding,
                "embedding_profile": "mock-embedding-v1",
            })
        })
        .collect();
    let mut edges = Vec::with_capacity(node_count * edges_per_node + 1);
    for source in 0..node_count {
        for offset in 1..=edges_per_node {
            let target = (source + offset) % node_count;
            let source_id = format!("node-{source:04}");
            let target_id = format!("node-{target:04}");
            edges.push(serde_json::json!({
                "id": format!("edge-{source:04}-{offset:02}"),
                "label": format!("{source_id} to {target_id}"),
                "source_ids": [source_id],
                "target_ids": [target_id],
            }));
        }
    }
    let participant_count = hyperedge_participants.max(3).min(node_count);
    let source_count = participant_count / 2;
    let source_ids: Vec<String> = (0..source_count)
        .map(|index| format!("node-{index:04}"))
        .collect();
    let target_ids: Vec<String> = (source_count..participant_count)
        .map(|index| format!("node-{index:04}"))
        .collect();
    edges.push(serde_json::json!({
        "id": "hyperedge-hub",
        "label": "Hyperedge hub",
        "source_ids": source_ids,
        "target_ids": target_ids,
    }));
    serde_json::json!({"nodes": nodes, "edges": edges})
}

pub fn scale_region_payload_with_shape(
    node_count: usize,
    edges_per_node: usize,
    hyperedge_count: usize,
) -> Value {
    assert!(
        node_count >= 3,
        "a scale fixture needs at least three nodes"
    );
    assert!(edges_per_node >= 1, "scale fixtures need binary edges");
    assert!(hyperedge_count >= 1, "scale fixtures need a hyperedge");
    let mut payload = dense_region_payload_with_shape(node_count, edges_per_node, 5);
    let edges = payload["edges"].as_array_mut().unwrap();
    for index in 0..hyperedge_count - 1 {
        let source = index % node_count;
        let source_id = format!("node-{source:04}");
        let binary_id = format!("edge-{source:04}-01");
        let first_target = format!("node-{:04}", (source + 1) % node_count);
        let second_target = format!("node-{:04}", (source + 2) % node_count);
        edges.push(serde_json::json!({
            "id": format!("hyperedge-{index:04}"),
            "label": format!("Scale hyperedge {index}"),
            "source_ids": [source_id, binary_id],
            "target_ids": [first_target, second_target],
        }));
    }
    payload
}

pub fn render_frame(region_payload: &Value, viewport: [f64; 2], zoom: f64) -> RenderFrame {
    let camera = Camera::new(viewport, zoom);
    let entities = build_render_entities(region_payload);
    let lod = LodLevel::for_zoom(camera.zoom);
    let boundary_entities: BTreeSet<String> = entities
        .iter()
        .filter(|entity| entity.is_edge && !entity.visible)
        .map(|entity| entity.id.clone())
        .collect();
    let (entities, hubs, _) = apply_camera(entities, &camera, &mut |entity| {
        boundary_entities.contains(entity.id.as_str())
    });
    let frame_entities: Vec<RenderFrameEntity> = entities
        .iter()
        .map(|entity| RenderFrameEntity {
            id: entity.id.clone(),
            label: entity.label.clone(),
            is_edge: entity.is_edge,
            record: entity.record.clone(),
            screen_position: camera.world_to_screen(entity.position),
            visible: entity.visible,
            lod: entity.lod,
            aggregated_count: entity.aggregated_count,
            aggregated_ids: entity.aggregated_ids.clone(),
        })
        .collect();
    let frame_edges = build_render_edges(&frame_entities);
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
        edges: frame_edges,
        draw_calls,
    }
}

fn build_render_edges(entities: &[RenderFrameEntity]) -> Vec<RenderFrameEdge> {
    let position_map: BTreeMap<&str, [f64; 2]> = entities
        .iter()
        .map(|entity| (entity.id.as_str(), entity.screen_position))
        .collect();
    let empty = Vec::new();
    entities
        .iter()
        .filter(|entity| entity.is_edge)
        .map(|entity| {
            let source_ids = entity
                .record
                .get("source_ids")
                .and_then(Value::as_array)
                .unwrap_or(&empty);
            let target_ids = entity
                .record
                .get("target_ids")
                .and_then(Value::as_array)
                .unwrap_or(&empty);
            let endpoint_ids: Vec<&str> = source_ids
                .iter()
                .chain(target_ids)
                .filter_map(Value::as_str)
                .collect();
            let endpoint_positions: Vec<[f64; 2]> = endpoint_ids
                .iter()
                .filter_map(|id| position_map.get(id).copied())
                .collect();
            let is_hyperedge = endpoint_ids.len() > 2;
            let visible = if is_hyperedge {
                endpoint_positions.len() == endpoint_ids.len()
            } else {
                endpoint_ids.len() == 2 && endpoint_positions.len() == 2
            };
            let (start, end, center) = if !visible {
                ([0.0, 0.0], [0.0, 0.0], [0.0, 0.0])
            } else if is_hyperedge {
                (
                    [0.0, 0.0],
                    [0.0, 0.0],
                    [
                        endpoint_positions
                            .iter()
                            .map(|position| position[0])
                            .sum::<f64>()
                            / endpoint_positions.len() as f64,
                        endpoint_positions
                            .iter()
                            .map(|position| position[1])
                            .sum::<f64>()
                            / endpoint_positions.len() as f64,
                    ],
                )
            } else {
                (
                    endpoint_positions[0],
                    endpoint_positions[1],
                    [
                        (endpoint_positions[0][0] + endpoint_positions[1][0]) / 2.0,
                        (endpoint_positions[0][1] + endpoint_positions[1][1]) / 2.0,
                    ],
                )
            };
            RenderFrameEdge {
                id: entity.id.clone(),
                label: entity.label.clone(),
                is_hyperedge,
                endpoint_ids: endpoint_ids.iter().map(|id| (*id).to_owned()).collect(),
                start,
                end,
                endpoint_positions,
                center,
                visible,
            }
        })
        .collect()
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
    fn a_render_frame_resolves_binary_edge_endpoints() {
        let payload = json!({
            "nodes": [{"id": "alpha"}, {"id": "beta"}],
            "edges": [{
                "id": "edge-alpha-beta",
                "source_ids": ["alpha"],
                "target_ids": ["beta"],
            }],
        });
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        let edge = &frame.edges[0];
        let alpha = frame
            .entities
            .iter()
            .find(|entity| entity.id == "alpha")
            .unwrap();
        let beta = frame
            .entities
            .iter()
            .find(|entity| entity.id == "beta")
            .unwrap();
        assert!(!edge.is_hyperedge);
        assert!(edge.visible);
        assert_eq!(edge.endpoint_ids, vec!["alpha", "beta"]);
        assert_eq!(edge.start, alpha.screen_position);
        assert_eq!(edge.end, beta.screen_position);
        assert_eq!(
            edge.endpoint_positions,
            vec![alpha.screen_position, beta.screen_position]
        );
    }

    #[test]
    fn a_render_frame_resolves_hyperedge_and_edge_participants() {
        let payload = json!({
            "nodes": [{"id": "alpha"}, {"id": "beta"}, {"id": "zeta"}],
            "edges": [
                {
                    "id": "edge-alpha-beta",
                    "source_ids": ["alpha"],
                    "target_ids": ["beta"],
                },
                {
                    "id": "hyperedge-context",
                    "source_ids": ["alpha", "edge-alpha-beta"],
                    "target_ids": ["beta", "zeta"],
                },
            ],
        });
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        let hyperedge = frame
            .edges
            .iter()
            .find(|edge| edge.id == "hyperedge-context")
            .unwrap();
        let positions: Vec<[f64; 2]> = ["alpha", "edge-alpha-beta", "beta", "zeta"]
            .iter()
            .map(|id| {
                frame
                    .entities
                    .iter()
                    .find(|entity| entity.id == *id)
                    .unwrap()
                    .screen_position
            })
            .collect();
        assert!(hyperedge.is_hyperedge);
        assert!(hyperedge.visible);
        assert_eq!(
            hyperedge.endpoint_ids,
            vec!["alpha", "edge-alpha-beta", "beta", "zeta"],
        );
        assert_eq!(hyperedge.endpoint_positions, positions);
        assert_eq!(
            hyperedge.center,
            [
                positions.iter().map(|position| position[0]).sum::<f64>() / 4.0,
                positions.iter().map(|position| position[1]).sum::<f64>() / 4.0,
            ],
        );
    }

    #[test]
    fn a_render_frame_hides_edges_with_unresolved_endpoints() {
        let payload = json!({
            "nodes": [{"id": "alpha"}],
            "edges": [{
                "id": "edge-missing-target",
                "source_ids": ["alpha"],
                "target_ids": ["missing"],
            }],
        });
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        assert_eq!(frame.edges.len(), 1);
        assert!(!frame.edges[0].visible);
        assert_eq!(frame.edges[0].start, [0.0, 0.0]);
        assert_eq!(frame.edges[0].end, [0.0, 0.0]);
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

    fn layout_entity(id: &str, screen_position: [f64; 2], visible: bool) -> RenderFrameEntity {
        RenderFrameEntity {
            id: String::from(id),
            label: String::from(id),
            is_edge: false,
            record: json!({"id": id}),
            screen_position,
            visible,
            lod: LodLevel::Individual,
            aggregated_count: 1,
            aggregated_ids: Vec::new(),
        }
    }

    fn layout_frame(entities: Vec<RenderFrameEntity>, hubs: Vec<RenderFrameHub>) -> RenderFrame {
        RenderFrame {
            viewport: [800.0, 600.0],
            zoom: 1.0,
            lod: LodLevel::Individual,
            entities,
            hubs,
            edges: Vec::new(),
            draw_calls: 3,
        }
    }

    #[test]
    fn a_local_layout_is_deterministic_and_preserves_entities() {
        let payload = json!({"nodes": [
            {"id": "zeta", "label": "Zeta"},
            {"id": "alpha", "label": "Alpha"},
            {"id": "beta", "label": "Beta"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 1.0);
        let first = local_layout(&frame, 8.0);
        let second = local_layout(&frame, 8.0);
        assert_eq!(
            serde_json::to_value(&first).expect("first layout serializes"),
            serde_json::to_value(&second).expect("second layout serializes"),
        );
        let ids: Vec<&str> = first
            .frame
            .entities
            .iter()
            .map(|entity| entity.id.as_str())
            .collect();
        assert_eq!(ids, vec!["alpha", "beta", "zeta"]);
    }

    #[test]
    fn a_local_layout_separates_colliding_visible_entities() {
        let frame = layout_frame(
            vec![
                layout_entity("a", [400.0, 300.0], true),
                layout_entity("b", [400.5, 300.5], true),
                layout_entity("c", [400.25, 300.75], true),
            ],
            Vec::new(),
        );
        let layout = local_layout(&frame, 10.0);
        for (index, entity) in layout.frame.entities.iter().enumerate() {
            for other in layout.frame.entities.iter().skip(index + 1) {
                assert!(
                    squared_distance(entity.screen_position, other.screen_position) >= 100.0,
                    "{} and {} still collide",
                    entity.id,
                    other.id,
                );
            }
        }
        assert_eq!(layout.collision_groups, 1);
        assert_eq!(layout.moved_entities, 3);
        assert_eq!(layout.remaining_collisions, Some(0));
    }

    #[test]
    fn a_local_layout_reprojects_edges_after_moving_entities() {
        let payload = json!({
            "nodes": [{"id": "alpha"}, {"id": "beta"}],
            "edges": [{
                "id": "edge-alpha-beta",
                "source_ids": ["alpha"],
                "target_ids": ["beta"],
            }],
        });
        let frame = render_frame(&payload, [800.0, 600.0], 240.0);
        let layout = local_layout(&frame, 80.0);
        assert!(layout.moved_entities >= 2);
        let alpha = layout
            .frame
            .entities
            .iter()
            .find(|entity| entity.id == "alpha")
            .unwrap();
        let beta = layout
            .frame
            .entities
            .iter()
            .find(|entity| entity.id == "beta")
            .unwrap();
        assert_eq!(layout.frame.edges[0].start, alpha.screen_position);
        assert_eq!(layout.frame.edges[0].end, beta.screen_position);
    }

    #[test]
    fn a_local_layout_preserves_hidden_entities_hubs_and_draw_calls() {
        let hidden = layout_entity("hidden", [20.0, 20.0], false);
        let hub = RenderFrameHub {
            cell: [1, 2],
            center: [50.0, 60.0],
            count: 4,
            ids: vec![String::from("a"), String::from("b")],
        };
        let frame = layout_frame(
            vec![
                layout_entity("a", [400.0, 300.0], true),
                layout_entity("b", [400.5, 300.5], true),
                hidden.clone(),
            ],
            vec![hub.clone()],
        );
        let layout = local_layout(&frame, 10.0);
        let laid_out_hidden = layout
            .frame
            .entities
            .iter()
            .find(|entity| entity.id == "hidden")
            .expect("hidden entity remains");
        assert_eq!(laid_out_hidden.screen_position, hidden.screen_position);
        assert_eq!(layout.frame.hubs, vec![hub]);
        assert_eq!(layout.frame.draw_calls, frame.draw_calls);
    }

    #[test]
    fn a_local_layout_separates_adjacent_collision_groups() {
        let frame = layout_frame(
            vec![
                layout_entity("a", [400.0, 300.0], true),
                layout_entity("b", [400.5, 300.5], true),
                layout_entity("c", [410.0, 300.0], true),
                layout_entity("d", [410.5, 300.5], true),
            ],
            Vec::new(),
        );
        let layout = local_layout(&frame, 10.0);
        assert_eq!(layout.remaining_collisions, Some(0));
        for (index, entity) in layout.frame.entities.iter().enumerate() {
            for other in layout.frame.entities.iter().skip(index + 1) {
                assert!(squared_distance(entity.screen_position, other.screen_position) >= 100.0);
            }
        }
    }

    #[test]
    fn the_dense_fixture_is_deterministic_and_has_high_degree_hubs() {
        let first = dense_region_payload();
        let second = dense_region_payload();
        assert_eq!(first, second);
        assert_eq!(first["nodes"].as_array().expect("nodes").len(), 128);
        let edges = first["edges"].as_array().expect("edges");
        assert_eq!(edges.len(), 1025);
        let mut degree = std::collections::BTreeMap::<String, usize>::new();
        for edge in edges {
            for endpoint in edge["source_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(edge["target_ids"].as_array().into_iter().flatten())
            {
                *degree
                    .entry(endpoint.as_str().expect("endpoint id").to_owned())
                    .or_default() += 1;
            }
        }
        assert!(degree.values().copied().max().expect("a maximum degree") >= 16);
        assert!(edges.iter().any(|edge| {
            edge["source_ids"].as_array().map_or(0, Vec::len)
                + edge["target_ids"].as_array().map_or(0, Vec::len)
                >= 3
        }));
    }

    #[test]
    fn the_dense_fixture_shape_scales_and_preserves_hyperedge_participants() {
        let payload = dense_region_payload_with_shape(16, 4, 7);
        assert_eq!(payload["nodes"].as_array().expect("nodes").len(), 16);
        let edges = payload["edges"].as_array().expect("edges");
        assert_eq!(edges.len(), 65);
        let hyperedge = edges.last().expect("hyperedge");
        assert_eq!(hyperedge["id"], "hyperedge-hub");
        assert_eq!(
            hyperedge["source_ids"].as_array().map_or(0, Vec::len)
                + hyperedge["target_ids"].as_array().map_or(0, Vec::len),
            7,
        );
    }

    #[test]
    fn the_scale_fixture_counts_edges_and_preserves_participant_references() {
        let payload = scale_region_payload_with_shape(1024, 2, 64);
        let nodes = payload["nodes"].as_array().unwrap();
        let edges = payload["edges"].as_array().unwrap();
        assert_eq!(nodes.len(), 1024);
        assert_eq!(edges.len(), 2112);
        assert!(nodes.iter().all(|node| {
            node["embedding"].as_array().map_or(0, Vec::len) == 8
                && node["embedding_profile"] == "mock-embedding-v1"
        }));
        let binary_count = edges
            .iter()
            .filter(|edge| {
                edge["source_ids"].as_array().map_or(0, Vec::len)
                    + edge["target_ids"].as_array().map_or(0, Vec::len)
                    == 2
            })
            .count();
        let hyperedge_count = edges
            .iter()
            .filter(|edge| {
                edge["source_ids"].as_array().map_or(0, Vec::len)
                    + edge["target_ids"].as_array().map_or(0, Vec::len)
                    > 2
            })
            .count();
        assert_eq!(binary_count, 2048);
        assert_eq!(hyperedge_count, 64);
        let identifiers: BTreeSet<&str> = nodes
            .iter()
            .chain(edges.iter())
            .filter_map(|entity| entity["id"].as_str())
            .collect();
        for edge in edges {
            for endpoint in edge["source_ids"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(edge["target_ids"].as_array().into_iter().flatten())
            {
                assert!(identifiers.contains(endpoint.as_str().unwrap()));
            }
        }
        let scaled = edges
            .iter()
            .find(|edge| edge["id"] == "hyperedge-0000")
            .unwrap();
        assert!(scaled["source_ids"]
            .as_array()
            .unwrap()
            .contains(&json!("edge-0000-01")));
    }

    #[test]
    fn the_dense_fixture_layout_is_finite_and_separated() {
        let frame = render_frame(&dense_region_payload(), [800.0, 600.0], 1.0);
        let layout = local_layout(&frame, 4.0);
        let visible: Vec<&RenderFrameEntity> = layout
            .frame
            .entities
            .iter()
            .filter(|entity| entity.visible)
            .collect();
        assert!(visible.iter().all(|entity| entity
            .screen_position
            .iter()
            .all(|coordinate| coordinate.is_finite())));
        assert_eq!(layout.remaining_collisions, Some(0));
        for (index, entity) in visible.iter().enumerate() {
            for other in visible.iter().skip(index + 1) {
                assert!(squared_distance(entity.screen_position, other.screen_position) >= 16.0);
            }
        }
    }

    #[test]
    fn the_accessible_list_is_sorted_and_excludes_hidden_entities() {
        let frame = layout_frame(
            vec![
                layout_entity("b", [400.0, 300.0], true),
                layout_entity("a", [401.0, 301.0], true),
                layout_entity("hidden", [20.0, 20.0], false),
            ],
            Vec::new(),
        );
        let list = accessible_render_frame(&frame);
        let ids: Vec<&str> = list
            .entities
            .iter()
            .map(|entity| entity.id.as_str())
            .collect();
        assert_eq!(ids, vec!["a", "b"]);
        assert!(list.hubs.is_empty());
    }

    #[test]
    fn the_accessible_list_reports_hub_identifiers_and_count() {
        let payload = json!({"nodes": [
            {"id": "a", "label": "A"},
            {"id": "b", "label": "B"},
            {"id": "c", "label": "C"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 0.2);
        let list = accessible_render_frame(&frame);
        assert!(list.entities.is_empty());
        assert_eq!(list.hubs.len(), 1);
        assert_eq!(list.hubs[0].count, 3);
        assert_eq!(list.hubs[0].ids, vec!["a", "b", "c"]);
    }

    #[test]
    fn the_entity_inspector_returns_the_exact_core_record() {
        let record = json!({
            "id": "alpha",
            "label": "Alpha",
            "provenance": {"source": "core-fixture", "evidence": ["e1"]},
            "acl": ["reader"],
            "lifecycle": "active",
        });
        let frame = render_frame(&json!({"nodes": [record.clone()]}), [800.0, 600.0], 1.0);
        let inspection =
            inspect_render_frame(&frame, &InspectionTarget::Entity(String::from("alpha")))
                .expect("the entity is inspected");
        assert_eq!(
            inspection,
            Inspection::Entity {
                id: String::from("alpha"),
                label: String::from("Alpha"),
                is_edge: false,
                record,
            }
        );
    }

    #[test]
    fn the_hub_inspector_returns_members_and_unknown_targets_are_empty() {
        let payload = json!({"nodes": [
            {"id": "a", "label": "A"},
            {"id": "b", "label": "B"},
            {"id": "c", "label": "C"},
        ]});
        let frame = render_frame(&payload, [800.0, 600.0], 0.2);
        let hub = frame.hubs[0].clone();
        assert_eq!(
            inspect_render_frame(&frame, &InspectionTarget::Hub(hub.cell)),
            Some(Inspection::Hub {
                cell: hub.cell,
                count: hub.count,
                ids: hub.ids,
            })
        );
        assert!(
            inspect_render_frame(&frame, &InspectionTarget::Entity(String::from("missing")))
                .is_none()
        );
        assert!(inspect_render_frame(&frame, &InspectionTarget::Hub([99, 99])).is_none());
    }
}
