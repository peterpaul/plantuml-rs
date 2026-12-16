# Layout quality priorities

Status: decided. Applies to the orthogonal graph families (class, state, component, object, use case, C4 via graph layout) and to activity swimlanes. Curved routes are out of scope for now.

## Decisions

- Routes stay orthogonal. Curved lines are a future idea, not planned work.
- Quality is optimized in a fixed priority order (lexicographic), not as one weighted score. A higher priority is never traded for a lower one. Each metric gets a scene-based definition, a test, and a recorded per-example baseline, following the crossing ratchet in [graph families](graph-families.md#edge-crossing-metric-and-ratchet).

## Priority order

1. **Hard correctness (constraints, not scored).** No node overlap, no merged or collinear-overlapping routes between different edges, label clearance, terminals on the correct borders. Enforced by tests. Never traded for any metric below.
2. **Edge crossings.** Proper interior crossings between different routes. Measured and ratcheted now.
3. **Bends.** 90-degree corners on routes. Used first as a tie-breaker where crossings are equal.
4. **Surface.** Bounding-box area of the diagram. Lane detours that widen the layout count against it.
5. **Aspect ratio.** Height over width. Not universally optimal: the preferred shape depends on rank direction and output medium. Treated as a configurable preference, never ratcheted toward one fixed target.
6. **Total edge length.** Tie-breaker only.

## Implementation rules

- Each metric is computed from scene geometry in test code first. A runtime cost is added only when the metric is used for a layout decision.
- A metric that improves at the cost of a higher priority is rejected.
- Baselines are lowered only for improved examples, with the justification recorded in the family document.

## Future ideas

- Curved routes (Bezier or spline) as an opt-in style. Would replace the orthogonal-route guarantees with curve-based equivalents and change most example output. Not planned.
