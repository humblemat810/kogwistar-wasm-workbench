import init, * as wasmModule from "/pkg/kogwistar_wasm_workbench.js";

const ready = init();
const wasm = wasmModule;

self.onmessage = async () => {
  try {
    await ready;
    const profile = {};
    let started = performance.now();
    const denseJson = wasm.dense_fixture_json();
    profile.fixtureMs = performance.now() - started;
    const densePayload = JSON.parse(denseJson);
    started = performance.now();
    const denseFrame = JSON.parse(wasm.render_frame_json(denseJson, 800, 600, 1));
    profile.frameMs = performance.now() - started;
    started = performance.now();
    const denseLayout = JSON.parse(wasm.local_layout_json(JSON.stringify(denseFrame), 4));
    profile.layoutMs = performance.now() - started;
    profile.population = denseFrame.entities.length;
    profile.visibleEntities = denseLayout.frame.entities.filter((entity) => entity.visible).length;
    profile.payloadBytes = new TextEncoder().encode(denseJson).byteLength;
    self.postMessage({
      worker: true,
      profile,
      dense: {
        nodeCount: densePayload.nodes.length,
        edgeCount: densePayload.edges.length,
        collisionGroups: denseLayout.collision_groups,
        movedEntities: denseLayout.moved_entities,
        remainingCollisions: denseLayout.remaining_collisions,
      },
    });
  } catch (error) {
    self.postMessage({ error: String(error) });
  }
};
