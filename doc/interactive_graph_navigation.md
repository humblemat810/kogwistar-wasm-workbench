# Interactive graph navigation

The navigation layer is view-only application state. Dragging, zooming,
focusing and culling never mutate Core identity, lifecycle, provenance, ACL or
edge topology. The inspector still reads the original Core record through the
cached Rust frame handle.

## Interaction contract

| Action | Behaviour | Invariant |
| --- | --- | --- |
| Background drag | Pans the camera without moving an entity. | Node positions and records do not change. |
| Mouse wheel | Zooms around the cursor's world anchor. | The anchored point stays under the cursor. |
| Node drag | Moves the node and every incident edge endpoint. | Other nodes and graph topology stay unchanged. |
| Binary-edge drag | Rigidly moves both endpoint nodes and incident geometry. | The edge never visually detaches from its endpoints. |
| Hyperedge-centre drag | Moves the centre glyph and its spokes. | Participant nodes do not move. |
| Double-click | Focuses and centres one entity and fades unrelated entities. | Neighbours remain visible; Clear focus restores opacity. |
| Offscreen camera change | Culls entities outside the padded viewport. | Culling changes visibility only, never graph state. |

Geometry uploads are skipped unless visibility membership, a drag offset or
focus changes. A 50 ms refresh bound avoids redundant uploads during camera
movement. The original `npm run test:scale` gate remains the performance
contract; `npm run test:navigation` checks real pointer, wheel and double-click
behaviour.

## 2D, projected 3D and repulsion

| Approach | Pros | Cons and limits |
| --- | --- | --- |
| 2D camera navigation | Deterministic, inexpensive hit-testing, readable labels, accessible inspection and the smallest platform boundary. | Dense regions can overlap; depth is implicit rather than spatial. |
| 3D projected to 2D | Yaw/pitch can reveal clusters without changing layout; perspective can fade distant entities; topology and picking can stay deterministic. | Projection and picking are more complex, occlusion can hide evidence, labels can become unreadable and motion may be less accessible. |
| Node repulsion in 2D or 3D | Can separate dense nodes and expose local structure. | Iterative layout is non-deterministic if unseeded, can move during inspection, and na�ve all-pairs work is O(n�). It must be seeded, spatially indexed, time-sliced and kept off the UI thread. |

The current slice is deliberately 2D. A projected-3D view is a future rendering
adapter, not an implemented claim. Bounded repulsion is optional and off by
default; it must not stall the UI or silently rewrite a stable inspection
position.

## Optional projection modes

The **Bounded repulsion** checkbox applies a seeded, spatially indexed force
layout with at most 64 iterations and a 250 ms time budget. Disabling it restores
the stable positions. It is collision avoidance, not semantic similarity.

The **Embedding** selector offers, in order, **PCA**, **UMAP** and **t-SNE**.
Only non-edge nodes are projected; binary-edge and hyperedge geometry continues
to follow the endpoint identities. The scale fixture uses an explicitly labelled
`mock-embedding-v1` eight-dimensional synthetic profile, so these views do not
claim real semantic meaning. Records without embeddings are rejected rather
than silently inventing them.

- **PCA** is the deterministic linear baseline and reports the first two
  eigenvalues in descending order.
- **UMAP** here is a simplified UMAP-style fuzzy-neighbour graph optimizer, not
  the full upstream implementation. It reports epochs and fuzzy-edge count.
- **t-SNE** uses exact pairwise probabilities, perplexity 30 and 120 iterations.
  It reports the completed iteration count and perplexity.

Projection is computed in a cancellable module Worker. Changing a projection
does not re-run graph semantics or mutate Core records. As with any nonlinear
embedding, 2D distances are not calibrated cosine or Euclidean distances; use
MDS/metric projection when calibrated global distances are required.

## Drag semantics

A binary edge has no independent center glyph in this renderer, so dragging one
means a rigid endpoint-group move. A hyperedge centre is a presentation anchor,
not an extra graph node, so dragging it changes only that anchor and its spokes.
If a hyperedge participates in another edge, the shared endpoint identity remains
intact; only its view-local position changes.

## Verification

```powershell
npm run test:navigation
npm run test:scale
npm run test:projection
```

The navigation suite proves background pan, cursor-anchored zoom, node drag,
rigid binary-edge drag, hyperedge-centre drag, focus/fade/reset, offscreen
culling and page-error-free operation. The scale suite separately proves 120
live frames, four batched draw calls, frame/draw budgets and real inspector
latency with 1024 nodes, 2048 binary edges and 64 hyperedges.
The projection suite additionally checks boundedness, deterministic PCA/UMAP/
t-SNE behaviour, finite coordinates, cluster structure, explicit mock metadata,
stable restoration and page-error-free operation.
