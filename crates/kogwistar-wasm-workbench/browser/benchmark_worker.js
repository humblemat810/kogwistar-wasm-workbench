import init, * as wasmModule from "/pkg/kogwistar_wasm_workbench.js";

const ready = init();
const wasm = wasmModule;

function runShape(shape) {
  const metrics = {};
  let started = performance.now();
  const denseJson = wasm.dense_fixture_with_shape_json(
    shape.nodeCount,
    shape.edgesPerNode,
    shape.hyperedgeParticipants,
  );
  metrics.fixtureMs = performance.now() - started;
  const densePayload = JSON.parse(denseJson);
  started = performance.now();
  const denseFrame = JSON.parse(wasm.render_frame_json(denseJson, 800, 600, 1));
  metrics.frameMs = performance.now() - started;
  started = performance.now();
  const layout = JSON.parse(wasm.local_layout_json(JSON.stringify(denseFrame), 4));
  metrics.layoutMs = performance.now() - started;
  metrics.population = denseFrame.entities.length;
  metrics.visibleEntities = layout.frame.entities.filter((entity) => entity.visible).length;
  metrics.payloadBytes = new TextEncoder().encode(denseJson).byteLength;
  metrics.nodeCount = densePayload.nodes.length;
  metrics.edgeCount = densePayload.edges.length;
  metrics.movedEntities = layout.moved_entities;
  metrics.remainingCollisions = layout.remaining_collisions;
  return { metrics, frame: layout.frame };
}

self.onmessage = async (event) => {
  try {
    await ready;
    const { shape, warmupIterations, measuredIterations } = event.data;
    for (let index = 0; index < warmupIterations; index += 1) runShape(shape);
    const iterations = [];
    let finalFrame = null;
    for (let index = 0; index < measuredIterations; index += 1) {
      const result = runShape(shape);
      iterations.push(result.metrics);
      finalFrame = result.frame;
    }
    self.postMessage({ iterations, finalFrame });
  } catch (error) {
    self.postMessage({ error: String(error && error.stack ? error.stack : error) });
  }
};
