import assert from "node:assert/strict";
import test from "node:test";
import { computeLayout } from "../crates/kogwistar-wasm-workbench/browser/projection.mjs";

function fixture() {
  const centers = [[0, 0, 0, 0], [10, 10, 10, 10], [-10, 10, -10, 10]];
  return centers.flatMap((center, cluster) => Array.from({ length: 8 }, (_, index) => ({
    id: `cluster-${cluster}-${index}`,
    embedding: center.map((value) => value + index * 0.05),
  })));
}

function finite(result) {
  return result.positions.every(([, x, y]) => Number.isFinite(x) && Number.isFinite(y));
}

function separated(result) {
  const groups = new Map();
  for (const [id, x, y] of result.positions) {
    const cluster = id.split("-")[1];
    if (!groups.has(cluster)) groups.set(cluster, []);
    groups.get(cluster).push([x, y]);
  }
  const centroids = [...groups.values()].map((points) => [
    points.reduce((sum, point) => sum + point[0], 0) / points.length,
    points.reduce((sum, point) => sum + point[1], 0) / points.length,
  ]);
  const within = [...groups.values()].flatMap((points, index) => points.map((point) => Math.hypot(
    point[0] - centroids[index][0], point[1] - centroids[index][1],
  ))).reduce((sum, value) => sum + value, 0) / 24;
  const between = Math.min(...centroids.flatMap((left, i) => centroids.slice(i + 1).map((right) => Math.hypot(
    left[0] - right[0], left[1] - right[1],
  ))));
  return within < between;
}

test("bounded repulsion is deterministic and respects its iteration bound", () => {
  const nodes = fixture();
  const currentPositions = nodes.map((node, index) => [node.id, 600 + index % 3, 450 + index % 2]);
  const options = { maxIterations: 8, maxMs: 1000, seed: 42 };
  const first = computeLayout("repulsion", { nodes, currentPositions, options });
  const second = computeLayout("repulsion", { nodes, currentPositions, options });
  assert.equal(JSON.stringify(first), JSON.stringify(second));
  assert.equal(finite(first), true);
  assert.equal(first.stats.iterations <= 8, true);
  assert.notDeepEqual(first.positions, currentPositions);
});

test("PCA returns deterministic finite coordinates and ordered variance", () => {
  const options = { seed: 42 };
  const first = computeLayout("pca", { nodes: fixture(), options });
  const second = computeLayout("pca", { nodes: fixture(), options });
  assert.equal(JSON.stringify(first), JSON.stringify(second));
  assert.equal(finite(first), true);
  assert.equal(first.stats.explainedVariance[0] >= first.stats.explainedVariance[1], true);
  assert.equal(separated(first), true);
});

test("UMAP projection is deterministic and preserves cluster structure", () => {
  const options = { seed: 42, epochs: 30, nearestNeighbors: 5 };
  const first = computeLayout("umap", { nodes: fixture(), options });
  const second = computeLayout("umap", { nodes: fixture(), options });
  assert.equal(JSON.stringify(first), JSON.stringify(second));
  assert.equal(finite(first), true);
  assert.equal(separated(first), true);
});

test("t-SNE projection is deterministic and preserves local neighbourhoods", () => {
  const options = { seed: 42, iterations: 60, perplexity: 5 };
  const first = computeLayout("tsne", { nodes: fixture(), options });
  const second = computeLayout("tsne", { nodes: fixture(), options });
  assert.equal(JSON.stringify(first), JSON.stringify(second));
  assert.equal(finite(first), true);
  assert.equal(separated(first), true);
});
