// Viewport planner: computes visible world-space rectangle and region keys.
// Region key format: r:{zoomBucket}:{col}:{row}

export function createViewportPlanner({ canvas, scale, pan, baseRegionSize = 60 }) {
  const worldBounds = () => {
    const halfW = canvas.width / 2;
    const halfH = canvas.height / 2;
    return {
      left: (0 - halfW - pan[0]) / scale,
      top: (0 - halfH - pan[1]) / scale,
      right: (canvas.width - halfW - pan[0]) / scale,
      bottom: (canvas.height - halfH - pan[1]) / scale,
    };
  };

  const regionSizeAt = (zoomScale) => baseRegionSize / zoomScale;
  const zoomBucket = (zoomScale) => Math.floor(Math.log2(Math.max(zoomScale, 1)));

  // Region keys covering the visible viewport plus a one-cell prefetch margin.
  const regionKeysForViewport = () => {
    const { left, top, right, bottom } = worldBounds();
    const size = regionSizeAt(scale);
    const z = zoomBucket(scale);

    const startCol = Math.floor(left / size) - 1;
    const endCol = Math.floor(right / size) + 1;
    const startRow = Math.floor(top / size) - 1;
    const endRow = Math.floor(bottom / size) + 1;

    const keys = new Set();
    for (let c = startCol; c <= endCol; c += 1) {
      for (let r = startRow; r <= endRow; r += 1) {
        keys.add(`r:${z}:${c}:${r}`);
      }
    }
    return keys;
  };

  // Key for the region containing a world point.
  const regionKeyForPoint = (x, y) => {
    const size = regionSizeAt(scale);
    const z = zoomBucket(scale);
    const col = Math.floor(x / size);
    const row = Math.floor(y / size);
    return `r:${z}:${col}:${row}`;
  };

  // Adjacent (prefetch) keys: the ring one cell beyond the visible set.
  const prefetchKeys = () => {
    const visible = regionKeysForViewport();
    const { left, top, right, bottom } = worldBounds();
    const size = regionSizeAt(scale);
    const z = zoomBucket(scale);

    const startCol = Math.floor(left / size) - 2;
    const endCol = Math.floor(right / size) + 2;
    const startRow = Math.floor(top / size) - 2;
    const endRow = Math.floor(bottom / size) + 2;

    const ring = new Set();
    for (let c = startCol; c <= endCol; c += 1) {
      for (let r = startRow; r <= endRow; r += 1) {
        const key = `r:${z}:${c}:${r}`;
        if (!visible.has(key)) ring.add(key);
      }
    }
    return ring;
  };

  return {
    worldBounds,
    regionSizeAt,
    zoomBucket,
    regionKeysForViewport,
    regionKeyForPoint,
    prefetchKeys,
  };
}

