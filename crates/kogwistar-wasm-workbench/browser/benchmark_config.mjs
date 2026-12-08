export const WARMUP_ITERATIONS = 1;
export const MEASURED_ITERATIONS = 3;
export const SHAPES = [
  {
    name: "small",
    nodeCount: 128,
    edgesPerNode: 8,
    hyperedgeParticipants: 5,
    expectedEntities: 1153,
    budgetsMs: { fixture: 1000, frame: 1000, layout: 1000, draw: 1000 },
  },
  {
    name: "medium",
    nodeCount: 512,
    edgesPerNode: 8,
    hyperedgeParticipants: 7,
    expectedEntities: 4609,
    budgetsMs: { fixture: 3000, frame: 3000, layout: 3000, draw: 2000 },
  },
  {
    name: "large",
    nodeCount: 2048,
    edgesPerNode: 8,
    hyperedgeParticipants: 9,
    expectedEntities: 18433,
    budgetsMs: { fixture: 15000, frame: 15000, layout: 15000, draw: 3000 },
  },
];
