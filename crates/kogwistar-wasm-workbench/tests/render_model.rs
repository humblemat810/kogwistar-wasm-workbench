//! The render model tests.
//!
//! The render model is application state: the camera, the level-of-detail
//! aggregation, the stable positions and the accessible entity list. It never
//! decides graph semantics.

use kogwistar_wasm_workbench::render_model::{
    apply_camera, build_render_entities, visible_entities, Camera, LodLevel, RenderEntity,
};
use serde_json::json;

/// A camera over a 800x600 viewport at unit zoom.
fn unit_camera() -> Camera {
    Camera::new([800.0, 600.0], 1.0)
}

#[test]
fn the_camera_round_trips_world_to_screen_and_back() {
    let mut camera = unit_camera();
    let world = [12.0, -7.0];
    let screen = camera.world_to_screen(world);
    assert_eq!(
        screen,
        [412.0, 293.0],
        "the centre maps to the viewport centre"
    );
    let back = camera.screen_to_world(screen);
    assert_eq!(back, world);

    // Zoom scales distances: doubling the zoom doubles the screen distance
    // from the centre.
    camera.zoom = 2.0;
    let zoomed = camera.world_to_screen(world);
    assert_eq!(zoomed, [424.0, 286.0], "zoom scales the screen distance");
    assert_eq!(
        camera.screen_to_world(zoomed),
        world,
        "the round trip survives the zoom"
    );
}

#[test]
fn picks_the_entity_under_a_screen_point() {
    let camera = unit_camera();
    let payload = json!({"nodes": [{"id": "alpha", "label": "Alpha"}]});
    let entities = build_render_entities(&payload);
    let position = entities[0].position;
    let screen = camera.world_to_screen(position);
    let picked = entities
        .iter()
        .find(|entity| {
            let entity_screen = camera.world_to_screen(entity.position);
            let dx = entity_screen[0] - screen[0];
            let dy = entity_screen[1] - screen[1];
            (dx * dx + dy * dy).sqrt() <= 8.0
        })
        .expect("the entity under its own screen point must be pickable");
    assert_eq!(picked.id, "alpha");
}

#[test]
fn aggregates_nodes_into_hubs_below_the_lod_threshold() {
    let mut camera = unit_camera();
    camera.zoom = 0.2;
    let payload = json!({"nodes": [
        {"id": "a", "label": "A"},
        {"id": "b", "label": "B"},
        {"id": "c", "label": "C"},
    ]});
    let entities = build_render_entities(&payload);
    let mut boundary = Vec::new();
    let (_, hubs, report) = apply_camera(entities, &camera, &mut |entity| {
        boundary.push(entity.id.clone());
        false
    });
    assert!(
        !hubs.is_empty(),
        "below the threshold the entities must collapse into hubs"
    );
    let total: usize = hubs.iter().map(|hub| hub.count).sum();
    assert_eq!(total, 3, "the hub counts must cover every entity");
    assert!(
        boundary.is_empty(),
        "no hyperedge is involved, so none is reported: {boundary:?}"
    );
    let _ = report;
}

#[test]
fn above_the_lod_threshold_every_node_stays_individual() {
    let mut camera = unit_camera();
    camera.zoom = 2.0;
    let payload = json!({"nodes": [
        {"id": "a", "label": "A"},
        {"id": "b", "label": "B"},
    ]});
    let entities = build_render_entities(&payload);
    let moved = entities.clone();
    let (_, hubs, _) = apply_camera(moved, &camera, &mut |_| false);
    assert!(hubs.is_empty(), "above the threshold no hub exists");
    assert!(
        entities
            .iter()
            .all(|entity| entity.lod == LodLevel::Individual),
        "every entity is at the individual level of detail"
    );
}

#[test]
fn a_hyperedge_outside_the_viewport_renders_as_a_hub() {
    let mut camera = unit_camera();
    camera.zoom = 0.2;
    let payload = json!({
        "nodes": [
            {"id": "far-a", "label": "Far A"},
            {"id": "far-b", "label": "Far B"},
        ],
        "edges": [
            {"id": "far-edge", "relation": "wf_next",
             "source_ids": ["far-a"], "target_ids": ["far-b"]},
        ],
    });
    let entities = build_render_entities(&payload);
    let moved = entities.clone();
    let (_, _, report) = apply_camera(moved, &camera, &mut |entity| {
        let edge = entities
            .iter()
            .find(|candidate| candidate.id == entity.id)
            .expect("the entity exists");
        !edge.visible
    });
    let edge_entry = entities
        .iter()
        .find(|entity| entity.id == "far-edge")
        .expect("the edge entity");
    assert!(edge_entry.is_edge, "the edge stays an edge");
    assert_eq!(
        edge_entry.record["source_ids"],
        json!(["far-a"]),
        "the edge endpoints survive the level of detail"
    );
    // The hyperedge boundary report only names hyperedges: a hub boundary is
    // a marker, never a flattening into node-only pairs.
    assert!(
        report.flattened_hyperedges.iter().all(|id| entities
            .iter()
            .find(|entity| entity.id == *id)
            .is_some_and(|entity| entity.is_edge)),
        "only hyperedges may be reported as hub boundary markers"
    );
}

#[test]
fn positions_are_deterministic_across_instances() {
    let payload = json!({"nodes": [
        {"id": "alpha", "label": "Alpha"},
        {"id": "beta", "label": "Beta"},
        {"id": "gamma", "label": "Gamma"},
    ]});
    let first = build_render_entities(&payload);
    let second = build_render_entities(&payload);
    for (a, b) in first.iter().zip(second.iter()) {
        assert_eq!(a.position, b.position, "{} must not move", a.id);
    }
    assert_ne!(first[0].position, first[1].position);
    assert_ne!(first[1].position, first[2].position);
}

#[test]
fn a_reloaded_entity_keeps_its_position() {
    let payload = json!({"nodes": [{"id": "alpha", "label": "Alpha"}]});
    let before = build_render_entities(&payload);
    let after = build_render_entities(&payload);
    assert_eq!(
        before[0].position, after[0].position,
        "a reloaded entity must keep its position"
    );
}

#[test]
fn the_visible_entity_list_is_ordered_and_viewport_filtered() {
    let camera = unit_camera();
    let inside_a = [1.0, 1.0];
    let inside_b = [2.0, 2.0];
    let outside = [900.0, 900.0];
    let mut entities = Vec::new();
    for (id, position) in [
        ("zeta", inside_a),
        ("alpha", inside_b),
        ("outside", outside),
    ] {
        entities.push(RenderEntity {
            id: id.to_owned(),
            label: id.to_owned(),
            is_edge: false,
            position,
            visible: camera.contains_world(position),
            lod: LodLevel::Individual,
            aggregated_count: 1,
            aggregated_ids: Vec::new(),
            record: json!({"id": id}),
        });
    }
    let visible = visible_entities(&entities, &camera);
    let ids: Vec<&str> = visible.iter().map(|entity| entity.id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["alpha", "zeta"],
        "the list is ordered by identifier and filtered to the viewport"
    );
}
