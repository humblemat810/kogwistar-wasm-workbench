import { computeLayout } from "./projection.mjs";

self.onmessage = (event) => {
  const { requestId, mode, nodes, currentPositions, options } = event.data;
  try {
    const result = computeLayout(mode, { nodes, currentPositions, options });
    self.postMessage({ requestId, mode, positions: result.positions, stats: result.stats });
  } catch (error) {
    self.postMessage({ requestId, mode, error: String(error?.message ?? error) });
  }
};
