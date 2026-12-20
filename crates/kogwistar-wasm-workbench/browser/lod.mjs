// Level-of-detail aggregation for the hypergraph renderer.
//
// When zoomed out beyond a threshold, nearby nodes are clustered into a
// single aggregate marker. When zoomed in, individual nodes are drawn.
// This keeps draw counts bounded on dense graphs.

export function createLodAggregator({ minZoomForIndividual = 200, cellSize = 40 } = {}) {
  // Grid-based spatial clustering.
  const grid = new Map(); // cellKey -> { nodes: [], sx: 0, sy: 0 }

  const cellKey = (x, y) => {
    const cx = Math.floor(x / cellSize);
    const cy = Math.floor(y / cellSize);
    return `${cx}:${cy}`;
  };

  const buildClusters = (positions, zoomScale) => {
    grid.clear();
    if (zoomScale >= minZoomForIndividual) {
      // Individual mode: no clustering
      return positions.map(([id, x, y]) => ({
        kind: "node",
        id,
        x,
        y,
        clusterSize: 1,
      }));
    }

    for (const [id, x, y] of positions) {
      const key = cellKey(x, y);
      let cell = grid.get(key);
      if (!cell) {
        cell = { nodes: [], sx: 0, sy: 0 };
        grid.set(key, cell);
      }
      cell.nodes.push({ id, x, y });
      cell.sx += x;
      cell.sy += y;
    }

    const clusters = [];
    for (const [key, cell] of grid) {
      const count = cell.nodes.length;
      const cx = cell.sx / count;
      const cy = cell.sy / count;
      if (count === 1) {
        clusters.push({
          kind: "node",
          id: cell.nodes[0].id,
          x: cx,
          y: cy,
          clusterSize: 1,
        });
      } else {
        clusters.push({
          kind: "cluster",
          id: `cluster-${key}`,
          x: cx,
          y: cy,
          clusterSize: count,
          memberIds: cell.nodes.map((n) => n.id),
        });
      }
    }
    return clusters;
  };

  // Visual radius for a cluster based on member count.
  const clusterRadius = (count) => Math.max(6, 4 + Math.log2(count) * 3);

  return { buildClusters, clusterRadius, minZoomForIndividual };
}

