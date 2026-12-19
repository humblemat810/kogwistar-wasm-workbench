export function createGraphNavigator({ canvas, frame, onChange, onViewChange }) {
  const basePositions = new Map(frame.entities.map((entity) => [entity.id, entity.screen_position]));
  const stablePositions = new Map(basePositions);
  const edgeById = new Map(frame.edges.map((edge) => [edge.id, edge]));
  const offsets = new Map();
  const view = { scale: 400, pan: [0, 0], focusId: null };
  let previousView = null;
  let focusNeighbors = new Set();
  let drag = null;

  const positionFor = (id) => {
    const base = basePositions.get(id) ?? [0, 0];
    const offset = offsets.get(id) ?? [0, 0];
    return [base[0] + offset[0], base[1] + offset[1]];
  };
  const hyperedgeCenter = (edge) => {
    const offset = offsets.get(edge.id) ?? [0, 0];
    return [edge.center[0] + offset[0], edge.center[1] + offset[1]];
  };
  const binarySegment = (edge) => ({
    start: positionFor(edge.endpoint_ids[0]),
    end: positionFor(edge.endpoint_ids[1]),
  });
  const spokeSegment = (spoke) => ({
    start: hyperedgeCenter(edgeById.get(spoke.edgeId)),
    end: positionFor(spoke.endpointId),
  });
  const camera = () => ({ scale: view.scale, pan: [...view.pan] });
  const projectPoint = (point) => [
    (point[0] - canvas.width / 2) * view.scale + canvas.width / 2 + view.pan[0],
    (point[1] - canvas.height / 2) * view.scale + canvas.height / 2 + view.pan[1],
  ];
  const projectEntity = (id) => projectPoint(positionFor(id));
  const isProjectedVisible = (point, margin = 50) => {
    const projected = projectPoint(point);
    return projected[0] >= -margin && projected[0] <= canvas.width + margin
      && projected[1] >= -margin && projected[1] <= canvas.height + margin;
  };
  const isSegmentVisible = (segment, margin = 50) => (
    isProjectedVisible(segment.start, margin) || isProjectedVisible(segment.end, margin)
  );
  const colorFor = (id, color) => {
    if (!view.focusId) return [...color, 1];
    if (id === view.focusId) return [...color, 1];
    return [...color, focusNeighbors.has(id) ? 0.65 : 0.08];
  };
  const rebuildFocusNeighbors = () => {
    focusNeighbors = new Set([view.focusId]);
    for (const edge of frame.edges) {
      if (!edge.endpoint_ids.includes(view.focusId)) continue;
      focusNeighbors.add(edge.id);
      for (const endpoint of edge.endpoint_ids) focusNeighbors.add(endpoint);
    }
  };
  const focusEntity = (id) => {
    if (!basePositions.has(id)) return false;
    if (!view.focusId) previousView = camera();
    view.focusId = id;
    rebuildFocusNeighbors();
    const target = positionFor(id);
    view.scale = 800;
    view.pan = [
      -(target[0] - canvas.width / 2) * view.scale,
      -(target[1] - canvas.height / 2) * view.scale,
    ];
    onChange();
    onViewChange?.(view.scale, [...view.pan]);
    return true;
  };
  const clearFocus = () => {
    view.focusId = null;
    focusNeighbors = new Set();
    if (previousView) {
      view.scale = previousView.scale;
      view.pan = previousView.pan;
    }
    previousView = null;
    onChange();
    onViewChange?.(view.scale, [...view.pan]);
  };
  const setPan = (pan) => {
    view.pan = [...pan];
    onChange(false);
    onViewChange?.(view.scale, [...view.pan]);
  };
  const setLayoutPositions = (entries) => {
    if (!Array.isArray(entries) || entries.length > basePositions.size) {
      throw new Error("a layout cannot provide more positions than entities");
    }
    for (const [id, x, y] of entries) {
      if (!basePositions.has(id) || !Number.isFinite(x) || !Number.isFinite(y)) {
        throw new Error("layout positions must be finite and match entity ids");
      }
    }
    for (const [id, x, y] of entries) basePositions.set(id, [x, y]);
    offsets.clear();
    previousView = null;
    view.focusId = null;
    focusNeighbors = new Set();
    onChange();
  };
  const resetLayout = () => setLayoutPositions([...stablePositions.entries()].map(([id, point]) => [id, ...point]));
  const pointerPosition = (event) => {
    const bounds = canvas.getBoundingClientRect();
    return [
      (event.clientX - bounds.left) * canvas.width / bounds.width,
      (event.clientY - bounds.top) * canvas.height / bounds.height,
    ];
  };
  const nearestEntity = (point) => {
    let nearest = null;
    for (const entity of frame.entities) {
      if (!entity.visible || entity.is_edge) continue;
      const projected = projectEntity(entity.id);
      const distance = Math.hypot(point[0] - projected[0], point[1] - projected[1]);
      if (distance <= 12 && (!nearest || distance < nearest.distance)) {
        nearest = { kind: "node", id: entity.id, distance };
      }
    }
    for (const edge of frame.edges) {
      if (!edge.visible || !edge.is_hyperedge) continue;
      const projected = projectPoint(hyperedgeCenter(edge));
      const distance = Math.hypot(point[0] - projected[0], point[1] - projected[1]);
      if (distance <= 14 && (!nearest || distance < nearest.distance)) {
        nearest = { kind: "hyperedge", id: edge.id, distance };
      }
    }
    return nearest;
  };
  const nearestBinaryEdge = (point) => {
    let nearest = null;
    for (const edge of frame.edges) {
      if (!edge.visible || edge.is_hyperedge) continue;
      const segment = binarySegment(edge);
      const start = projectPoint(segment.start);
      const end = projectPoint(segment.end);
      const dx = end[0] - start[0];
      const dy = end[1] - start[1];
      const lengthSquared = dx * dx + dy * dy;
      const ratio = lengthSquared === 0 ? 0 : Math.max(0, Math.min(1,
        ((point[0] - start[0]) * dx + (point[1] - start[1]) * dy) / lengthSquared,
      ));
      const closest = [start[0] + ratio * dx, start[1] + ratio * dy];
      const distance = Math.hypot(point[0] - closest[0], point[1] - closest[1]);
      if (distance <= 8 && (!nearest || distance < nearest.distance)) {
        nearest = { kind: "binary-edge", id: edge.id, endpointIds: edge.endpoint_ids, distance };
      }
    }
    return nearest;
  };
  const moveOffset = (id, delta) => {
    const current = offsets.get(id) ?? [0, 0];
    offsets.set(id, [current[0] + delta[0], current[1] + delta[1]]);
  };

  const nearestTarget = (point) => {
    const entity = nearestEntity(point);
    const binary = nearestBinaryEdge(point);
    if (entity && entity.distance <= 4) return entity;
    if (binary && (!entity || binary.distance < entity.distance)) return binary;
    return entity ?? binary;
  };

  canvas.addEventListener("pointerdown", (event) => {
    const point = pointerPosition(event);
    drag = nearestTarget(point) ?? { kind: "background" };
    drag.last = point;
    canvas.setPointerCapture(event.pointerId);
    event.preventDefault();
  });
  canvas.addEventListener("pointermove", (event) => {
    if (!drag) return;
    const point = pointerPosition(event);
    const pixelDelta = [point[0] - drag.last[0], point[1] - drag.last[1]];
    if (drag.kind === "background") {
      view.pan = [view.pan[0] + pixelDelta[0], view.pan[1] + pixelDelta[1]];
    } else {
      const delta = [pixelDelta[0] / view.scale, pixelDelta[1] / view.scale];
      if (drag.kind === "binary-edge") {
        for (const id of drag.endpointIds) moveOffset(id, delta);
      } else {
        moveOffset(drag.id, delta);
      }
    }
    drag.last = point;
    onChange(drag.kind !== "background");
    event.preventDefault();
  });
  const finishDrag = (event) => {
    drag = null;
    if (canvas.hasPointerCapture(event.pointerId)) canvas.releasePointerCapture(event.pointerId);
  };
  canvas.addEventListener("pointerup", finishDrag);
  canvas.addEventListener("pointercancel", finishDrag);
  canvas.addEventListener("wheel", (event) => {
    const point = pointerPosition(event);
    const nextScale = Math.max(25, Math.min(1600, view.scale * Math.exp(-event.deltaY * 0.001)));
    const world = [
      (point[0] - canvas.width / 2 - view.pan[0]) / view.scale,
      (point[1] - canvas.height / 2 - view.pan[1]) / view.scale,
    ];
    view.pan = [
      point[0] - canvas.width / 2 - world[0] * nextScale,
      point[1] - canvas.height / 2 - world[1] * nextScale,
    ];
    view.scale = nextScale;
    onChange(false);
    onViewChange?.(view.scale, [...view.pan]);
    event.preventDefault();
  }, { passive: false });
  canvas.addEventListener("dblclick", (event) => {
    const point = pointerPosition(event);
    const selected = nearestTarget(point);
    if (selected) focusEntity(selected.id);
  });

  return {
    positionFor,
    hyperedgeCenter,
    binarySegment,
    spokeSegment,
    camera,
    projectPoint,
    projectEntity,
    isProjectedVisible,
    isSegmentVisible,
    colorFor,
    focusEntity,
    clearFocus,
    setPan,
    setLayoutPositions,
    resetLayout,
    getState: () => ({
      scale: view.scale,
      pan: [...view.pan],
      focusId: view.focusId,
      offsets: Object.fromEntries(offsets),
    }),
    edgeGeometry: (id) => {
      const edge = edgeById.get(id);
      if (!edge) return null;
      return edge.is_hyperedge
        ? { center: hyperedgeCenter(edge), endpoints: edge.endpoint_ids.map(positionFor) }
        : binarySegment(edge);
    },
  };
}
