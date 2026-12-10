function randomGenerator(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let value = state;
    value = Math.imul(value ^ value >>> 15, value | 1);
    value ^= value + Math.imul(value ^ value >>> 7, value | 61);
    return ((value ^ value >>> 14) >>> 0) / 4294967296;
  };
}

function squaredDistance(left, right) {
  return left.reduce((sum, value, index) => sum + (value - right[index]) ** 2, 0);
}

function normalizeEntries(entries, spread = 200) {
  const xs = entries.map(([, x]) => x);
  const ys = entries.map(([, y]) => y);
  const minX = Math.min(...xs);
  const maxX = Math.max(...xs);
  const minY = Math.min(...ys);
  const maxY = Math.max(...ys);
  const scale = spread / Math.max(maxX - minX, maxY - minY, 1e-9);
  const centerX = (minX + maxX) / 2;
  const centerY = (minY + maxY) / 2;
  return entries.map(([id, x, y]) => [id, 600 + (x - centerX) * scale, 450 + (y - centerY) * scale]);
}

function boundedRepulsion({ nodes, currentPositions, options }) {
  const positions = new Map(currentPositions.map(([id, x, y]) => [id, [x, y]]));
  const random = randomGenerator(options.seed ?? 1);
  const minimumDistance = options.minimumDistance ?? 12;
  const maximumIterations = options.maxIterations ?? 64;
  const maximumMs = options.maxMs ?? 250;
  const started = performance.now();
  let iterations = 0;
  for (let iteration = 0; iteration < maximumIterations; iteration += 1) {
    if (performance.now() - started >= maximumMs) break;
    const grid = new Map();
    const cellOf = (point) => `${Math.floor(point[0] / minimumDistance)},${Math.floor(point[1] / minimumDistance)}`;
    for (const node of nodes) {
      const point = positions.get(node.id);
      const key = cellOf(point);
      if (!grid.has(key)) grid.set(key, []);
      grid.get(key).push(node.id);
    }
    const delta = new Map(nodes.map((node) => [node.id, [0, 0]]));
    let largestMovement = 0;
    for (const node of nodes) {
      const point = positions.get(node.id);
      const cellX = Math.floor(point[0] / minimumDistance);
      const cellY = Math.floor(point[1] / minimumDistance);
      for (let dx = -1; dx <= 1; dx += 1) {
        for (let dy = -1; dy <= 1; dy += 1) {
          for (const otherId of grid.get(`${cellX + dx},${cellY + dy}`) ?? []) {
            if (otherId === node.id) continue;
            const other = positions.get(otherId);
            let difference = [point[0] - other[0], point[1] - other[1]];
            let distance = Math.hypot(...difference);
            if (distance >= minimumDistance) continue;
            if (distance < 1e-6) {
              difference = [random() - 0.5, random() - 0.5];
              distance = Math.hypot(...difference);
            }
            const strength = (minimumDistance - distance) / minimumDistance * 0.35;
            const movement = delta.get(node.id);
            movement[0] += difference[0] / distance * strength;
            movement[1] += difference[1] / distance * strength;
          }
        }
      }
    }
    for (const node of nodes) {
      const point = positions.get(node.id);
      const movement = delta.get(node.id);
      largestMovement = Math.max(largestMovement, Math.hypot(...movement));
      positions.set(node.id, [point[0] + movement[0], point[1] + movement[1]]);
    }
    iterations = iteration + 1;
    if (largestMovement < 0.01) break;
  }
  return { positions: normalizeEntries(nodes.map((node) => [node.id, ...positions.get(node.id)])), stats: { iterations } };
}

function centeredEmbeddings(nodes) {
  const dimensions = nodes[0].embedding.length;
  const means = Array.from({ length: dimensions }, (_, dimension) => (
    nodes.reduce((sum, node) => sum + node.embedding[dimension], 0) / nodes.length
  ));
  return nodes.map((node) => node.embedding.map((value, dimension) => value - means[dimension]));
}

function covariance(centered, dimensions) {
  return Array.from({ length: dimensions }, (_, left) => Array.from({ length: dimensions }, (_, right) => (
    centered.reduce((sum, row) => sum + row[left] * row[right], 0) / Math.max(1, centered.length - 1)
  )));
}

function dot(left, right) {
  return left.reduce((sum, value, index) => sum + value * right[index], 0);
}

function normalizeVector(vector) {
  const length = Math.hypot(...vector) || 1;
  return vector.map((value) => value / length);
}

function powerIteration(matrix, initial, orthogonal = null) {
  let vector = normalizeVector(initial);
  for (let iteration = 0; iteration < 64; iteration += 1) {
    let next = matrix.map((row) => dot(row, vector));
    if (orthogonal) {
      const projection = dot(next, orthogonal);
      next = next.map((value, index) => value - projection * orthogonal[index]);
    }
    vector = normalizeVector(next);
  }
  const transformed = matrix.map((row) => dot(row, vector));
  return { vector, eigenvalue: Math.max(0, dot(vector, transformed)) };
}

function pca(nodes) {
  const centered = centeredEmbeddings(nodes);
  const dimensions = centered[0].length;
  const matrix = covariance(centered, dimensions);
  const first = powerIteration(matrix, Array.from({ length: dimensions }, (_, index) => Math.sin(index + 1)));
  const second = powerIteration(matrix, Array.from({ length: dimensions }, (_, index) => Math.cos(index + 1.7)), first.vector);
  const coordinates = centered.map((row) => [dot(row, first.vector), dot(row, second.vector)]);
  return { coordinates, explainedVariance: [first.eigenvalue, second.eigenvalue] };
}

function nearestNeighborGraph(nodes, count) {
  const distances = nodes.map((left, i) => nodes.map((right, j) => i === j ? Infinity : squaredDistance(left.embedding, right.embedding)));
  const edges = [];
  for (let i = 0; i < nodes.length; i += 1) {
    const neighbors = distances[i].map((distance, index) => ({ index, distance })).sort((left, right) => left.distance - right.distance).slice(0, count);
    const rho = Math.sqrt(neighbors[0]?.distance ?? 0);
    let lower = 1e-6;
    let upper = 1024;
    const target = Math.log2(count);
    for (let iteration = 0; iteration < 24; iteration += 1) {
      const sigma = (lower + upper) / 2;
      const entropy = Math.log2(neighbors.reduce((sum, neighbor) => sum + Math.exp(-Math.max(0, neighbor.distance - rho * rho) / (2 * sigma * sigma)), 0));
      if (entropy > target) lower = sigma;
      else upper = sigma;
    }
    const sigma = (lower + upper) / 2;
    for (const neighbor of neighbors) {
      const weight = Math.exp(-Math.max(0, neighbor.distance - rho * rho) / (2 * sigma * sigma));
      if (weight > 0) edges.push({ source: i, target: neighbor.index, weight });
    }
  }
  return edges;
}

function umap(nodes, options) {
  const count = Math.min(options.nearestNeighbors ?? 10, nodes.length - 1);
  const edges = nearestNeighborGraph(nodes, count);
  const random = randomGenerator(options.seed ?? 1);
  const initial = pca(nodes).coordinates;
  const positions = initial.map(([x, y]) => [x * 0.1, y * 0.1]);
  const epochs = options.epochs ?? 100;
  for (let epoch = 0; epoch < epochs; epoch += 1) {
    const learningRate = 1 - epoch / epochs * 0.9;
    for (const edge of edges) {
      const left = positions[edge.source];
      const right = positions[edge.target];
      const difference = [left[0] - right[0], left[1] - right[1]];
      const distance = Math.max(0.0001, Math.hypot(...difference));
      const force = Math.max(-2, Math.min(2, (distance - 0.1) / distance)) * edge.weight * learningRate * 0.05;
      left[0] -= difference[0] * force;
      left[1] -= difference[1] * force;
      right[0] += difference[0] * force;
      right[1] += difference[1] * force;
    }
    for (let index = 0; index < nodes.length; index += 1) {
      for (let sample = 0; sample < 2; sample += 1) {
        const other = Math.floor(random() * nodes.length);
        if (other === index) continue;
        const difference = [positions[index][0] - positions[other][0], positions[index][1] - positions[other][1]];
        const distanceSquared = Math.max(0.0001, squaredDistance(difference, [0, 0]));
        const force = 0.002 * learningRate / (0.1 + distanceSquared);
        positions[index][0] += difference[0] * force;
        positions[index][1] += difference[1] * force;
      }
    }
  }
  return { coordinates: positions, edges: edges.length, epochs };
}

function tsne(nodes, options) {
  const count = nodes.length;
  const perplexity = Math.min(options.perplexity ?? 30, Math.max(2, (count - 1) / 3));
  const iterations = options.iterations ?? 250;
  const learningRate = options.learningRate ?? 50;
  const distances = nodes.map((left, i) => nodes.map((right, j) => i === j ? 0 : squaredDistance(left.embedding, right.embedding)));
  const conditional = Array.from({ length: count }, () => new Float64Array(count));
  for (let i = 0; i < count; i += 1) {
    let lower = 1e-6;
    let upper = 1024;
    const targetEntropy = Math.log(perplexity);
    for (let search = 0; search < 32; search += 1) {
      const beta = (lower + upper) / 2;
      let sum = 0;
      const weights = new Float64Array(count);
      for (let j = 0; j < count; j += 1) {
        if (i === j) continue;
        weights[j] = Math.exp(-distances[i][j] / (2 * beta * beta));
        sum += weights[j];
      }
      let entropy = 0;
      for (let j = 0; j < count; j += 1) {
        const probability = weights[j] / (sum || 1);
        if (probability > 1e-12) entropy -= probability * Math.log(probability);
        conditional[i][j] = probability;
      }
      if (entropy > targetEntropy) upper = beta;
      else lower = beta;
    }
  }
  const probabilities = Array.from({ length: count }, () => new Float64Array(count));
  for (let i = 0; i < count; i += 1) {
    for (let j = 0; j < count; j += 1) probabilities[i][j] = (conditional[i][j] + conditional[j][i]) / (2 * count);
  }
  const random = randomGenerator(options.seed ?? 1);
  const positions = nodes.map(() => [(random() - 0.5) * 0.02, (random() - 0.5) * 0.02]);
  const velocities = nodes.map(() => [0, 0]);
  for (let iteration = 0; iteration < iterations; iteration += 1) {
    const numerators = Array.from({ length: count }, () => new Float64Array(count));
    let denominator = 0;
    for (let i = 0; i < count; i += 1) {
      for (let j = 0; j < count; j += 1) {
        if (i === j) continue;
        const numerator = 1 / (1 + squaredDistance(positions[i], positions[j]));
        numerators[i][j] = numerator;
        denominator += numerator;
      }
    }
    const gradients = nodes.map(() => [0, 0]);
    const exaggeration = iteration < 50 ? 4 : 1;
    for (let i = 0; i < count; i += 1) {
      for (let j = 0; j < count; j += 1) {
        if (i === j) continue;
        const q = numerators[i][j] / (denominator || 1);
        const multiplier = (probabilities[i][j] * exaggeration - q) * numerators[i][j];
        gradients[i][0] += 4 * multiplier * (positions[i][0] - positions[j][0]);
        gradients[i][1] += 4 * multiplier * (positions[i][1] - positions[j][1]);
      }
    }
    const momentum = iteration < 50 ? 0.5 : 0.8;
    for (let i = 0; i < count; i += 1) {
      velocities[i][0] = momentum * velocities[i][0] - learningRate * gradients[i][0];
      velocities[i][1] = momentum * velocities[i][1] - learningRate * gradients[i][1];
      positions[i][0] += velocities[i][0];
      positions[i][1] += velocities[i][1];
    }
    const center = positions.reduce((sum, point) => [sum[0] + point[0] / count, sum[1] + point[1] / count], [0, 0]);
    for (const point of positions) {
      point[0] -= center[0];
      point[1] -= center[1];
    }
  }
  return { coordinates: positions, iterations, perplexity };
}

export function computeLayout(mode, { nodes, currentPositions = [], options = {} }) {
  if (!Array.isArray(nodes) || nodes.length === 0) throw new Error("a layout needs nodes");
  let result;
  if (mode === "repulsion") {
    if (currentPositions.length !== nodes.length) throw new Error("repulsion needs current positions");
    result = boundedRepulsion({ nodes, currentPositions, options });
  } else {
    if (!nodes.every((node) => Array.isArray(node.embedding) && node.embedding.length > 0)) {
      throw new Error("embedding projection requires embedding vectors on every node");
    }
    if (mode === "pca") {
      const projected = pca(nodes);
      result = { coordinates: projected.coordinates, stats: { explainedVariance: projected.explainedVariance } };
    } else if (mode === "umap") {
      const projected = umap(nodes, options);
      result = { coordinates: projected.coordinates, stats: { epochs: projected.epochs, edges: projected.edges } };
    } else if (mode === "tsne") {
      const projected = tsne(nodes, options);
      result = { coordinates: projected.coordinates, stats: { iterations: projected.iterations, perplexity: projected.perplexity } };
    } else {
      throw new Error(`unknown layout mode: ${mode}`);
    }
    result.stats = result.stats ?? {};
  }
  const positions = mode === "repulsion" ? result.positions : normalizeEntries(nodes.map((node, index) => [node.id, ...result.coordinates[index]]));
  return { positions, stats: { mode, ...result.stats } };
}
