# Layout quality priorities

Status: decided. Applies to the orthogonal graph families (class, state, component, object, use case, C4 via graph layout) and to activity swimlanes. Curved routes are out of scope for now.

## Decisions

- Routes stay orthogonal. Curved lines are a future idea, not planned work.
- Quality is optimized in a fixed priority order (lexicographic), not as one weighted score. A higher priority is never traded for a lower one. Each metric gets a scene-based definition, a test, and a recorded per-example baseline, following the crossing ratchet in [graph families](graph-families.md#edge-crossing-metric-and-ratchet).

## Priority order

1. **Hard correctness and the overlap tier.** No node overlap, no merged or collinear-overlapping routes between different edges, label clearance, terminals on the correct borders. Enforced by tests. Never traded for any metric below. The overlap tier also holds the **spacing** metric: parallel routes closer than `MIN_PARALLEL_GAP` are near-overlaps. Spacing is measured and ratcheted (`SPACING_BASELINE`) like overlap, but it is a scored metric, not a hard constraint, so it is listed here only because it belongs to the same near-overlap class. A spacing fix must never add an overlap or a crossing.
2. **Edge crossings and label clarity.** Crossings: proper interior crossings between different routes, measured and ratcheted now. Clarity: a label touched by a route of another edge (see [label metrics](#metric-definitions)); crossings come first, so a clarity fix never adds a crossing.
3. **Label adjacency.** Distance from a label to the entity it belongs to: its own edge route for edge labels, its node for endpoint labels. Measured from the scene owners; report only for now.
4. **Bends.** 90-degree corners on routes. Used first as a tie-breaker where crossings are equal.
5. **Surface.** Bounding-box area of the diagram. Lane detours that widen the layout count against it.
6. **Aspect ratio.** Height over width. Not universally optimal: the preferred shape depends on rank direction and output medium. Report only: no preference is added and it is never ratcheted toward one fixed target (see [Aspect ratio decision](#aspect-ratio-decision)).
7. **Total edge length.** Tie-breaker only.

## Implementation rules

- Each metric is computed from scene geometry in test code first. A runtime cost is added only when the metric is used for a layout decision.
- A metric that improves at the cost of a higher priority is rejected.
- Baselines are lowered only for improved examples, with the justification recorded in the family document.

## Metric definitions

Test-side metrics live in `tests/common/quality.rs` (full definitions: section 1 of the [layout-quality plan](superpowers/plans/2026-12-16-layout-quality.md)). All work on the edge routes of scene geometry (`tests/common/crossings.rs`) or on `Scene::bounds()`, and are summed over the scenes of a diagram unless stated.

| Metric | Definition | Guard |
| --- | --- | --- |
| Crossings | Proper interior crossings between segments of different routes. | Ratchet: `CROSSING_BASELINE`, `ZERO_BASELINE` |
| Overlap | Positive-length collinear overlap between different routes, except segments meeting at a terminal shared by both routes. | Ratchet: `OVERLAP_BASELINE` |
| Spacing | Parallel segments of different routes at perpendicular gap `d` with `0 < d < MIN_PARALLEL_GAP` and positive projection overlap `L`; value `L * (MIN_PARALLEL_GAP - d)`. See [Spacing](#spacing). | Ratchet: `SPACING_BASELINE` (examples) and `FIXTURE_SPACING_BASELINE` (reference fixtures), pairs and value |
| Bends | Per route, zero-length segments are dropped; a 90-degree corner counts 1, an exact reversal counts 2, any other direction change counts 1. | Ratchet: `BEND_BASELINE` |
| Surface | Width times height of `Scene::bounds()`, the SVG canvas including the origin and the 24-unit margin. | Report and slice acceptance only |
| Aspect | Height over width of the first scene's canvas. | Report only; never ratcheted, never used by layout |
| Length | Sum of Euclidean segment lengths of all routes. | Report and slice acceptance only |
| Label clarity | Per edge or endpoint label: number of routes of another edge that touch the label rectangle (distance 0). A label with clarity above 0 is a clarity violation; the metric counts labels. Owner rules: [Label adjacency baseline (owners)](#label-adjacency-baseline-owners). | Ratchet: `CLARITY_BASELINE` (per example) |
| Own cross | Per label: segments of its own route (`Edge(i)` polylines) that enter the open interior of the label rectangle; touching the border does not count. Not a clarity hit. | Ratchet: `OWN_CROSS_BASELINE` (per example) |
| Label adjacency | Per label: distance from the label rectangle to its own route (edge labels) or to its node, or to the route terminal at its end when the end has no node (endpoint labels), in scene units. | Report only |

Overlap is reported to two decimals, surface to whole units, aspect to three decimals and length to one decimal. Reference fixtures under `tests/reference/**` are measured by `quality_report` as well; they have no ratchet table and must not regress in any slice.

## Aspect ratio decision

Aspect stays in the report and this document only. No configurable aspect option, preference or layout decision is added, and no runtime code reads aspect.

- No current layout decision can change aspect without first being decided by surface. Lane side is the only shape-affecting choice, and L2 assigns it by surface, so aspect follows from surface rather than being a separate lever.
- PlantUML has no matching option, so an aspect preference would not serve compatibility.
- A new `Options` field is a public API change. It would need documented exhaustive-match impact, which this slice does not justify.

Revisit only when a layout decision exists whose candidates tie on crossings, bends and surface but differ in shape. Until then, aspect is read from the report, not optimized.

## Baselines at ebdd8b7

Measured by `cargo test --test layout_quality quality_report -- --nocapture` on the `ebdd8b7` renderer (no `src/` change since). Bends are ratcheted in `tests/layout_quality.rs` at exactly these values.

| Example | Crossings | Overlap | Bends | Surface | Aspect | Length | Scenes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| activity | 0 | 0.00 | 16 | 393169 | 1.777 | 1995.2 | 1 |
| activity-fork | 0 | 16.35 | 16 | 405961 | 1.174 | 1540.8 | 1 |
| activity-notes | 0 | 0.00 | 16 | 443871 | 1.361 | 1628.2 | 1 |
| activity-repeat | 0 | 0.00 | 12 | 431768 | 1.787 | 2157.2 | 1 |
| activity-swimlanes | 0 | 0.00 | 4 | 237375 | 1.878 | 722.9 | 1 |
| c4-component | 3 | 0.00 | 67 | 1181827 | 0.755 | 5000.2 | 1 |
| c4-container | 5 | 0.00 | 49 | 1611706 | 1.189 | 5826.8 | 1 |
| c4-context | 0 | 0.00 | 14 | 1072358 | 0.648 | 3719.0 | 1 |
| class-packages | 0 | 0.00 | 6 | 275971 | 1.011 | 841.8 | 1 |
| class-routing | 0 | 0.00 | 29 | 258931 | 3.860 | 3101.9 | 1 |
| classes | 0 | 0.00 | 4 | 135854 | 1.115 | 289.9 | 1 |
| classes-extended | 0 | 0.00 | 0 | 88991 | 2.942 | 114.9 | 1 |
| component-packages | 0 | 0.00 | 6 | 306273 | 1.339 | 702.1 | 1 |
| components | 1 | 0.00 | 17 | 190789 | 1.355 | 1913.9 | 1 |
| cyclic-classes | 0 | 0.00 | 19 | 156854 | 2.802 | 1966.2 | 1 |
| endpoint-labels | 8 | 0.00 | 11 | 240014 | 1.263 | 2349.9 | 1 |
| mindmap | 0 | 0.00 | 12 | 236480 | 0.628 | 824.3 | 1 |
| objects | 0 | 0.00 | 11 | 164077 | 2.606 | 1120.4 | 1 |
| sequence | 0 | 0.00 | 1 | 318347 | 1.486 | 694.5 | 1 |
| sequence-extended | 0 | 0.00 | 3 | 294708 | 1.450 | 847.2 | 1 |
| sequence-notes | 0 | 0.00 | 0 | 372469 | 0.791 | 554.7 | 1 |
| state | 0 | 0.00 | 15 | 176459 | 2.389 | 1446.0 | 1 |
| usecase-boundary | 4 | 0.00 | 10 | 322675 | 0.750 | 1452.7 | 1 |
| usecases | 0 | 0.00 | 27 | 283088 | 1.997 | 1457.4 | 1 |

Surface and length are checked against this table by slice acceptance, not by a ratchet. Aspect is never ratcheted.

## Results

Each landed slice appends one paragraph here: before and after numbers, changed examples and the reason, and remaining issues.

L1 (bends, aligned ports): an adjacent or local skip route whose two single-attachment ends are on nodes of at least 36 units, not cardinal, and whose x ranges overlap by more than `2 * PORT_MARGIN` (12) now gets one shared port at the clamped midpoint of the two ports, inside both nodes. Failing-first: `overlapping_nodes_get_a_straight_route` (`tests/crossing_routes.rs`, `AlphaWideName --> C` with `C` offset from its centre) measured 2 bends on `82785f0`; it measures 0 now. Measured with `quality_report` (before to after): c4-component crossings 3 to 2, bends 67 to 65, length 5000.2 to 4733.6, surface 1181827 unchanged, overlap 0.00 unchanged. Every other example and reference fixture row is identical. `tools/svg_snapshot.sh` changed exactly one of 61 SVGs, the committed `examples/diagrams/c4-component.svg` is unchanged (examples are regenerated only in L5), and the reference fixture `tests/reference/c4/c4-component.puml` row is unchanged in the report. The changed route is now a straight vertical from Sign-in Controller to Security Component; rasterized with rsvg-convert, the route stays clear of nodes and the `Uses` label is unobstructed. Ratchets lowered: `BEND_BASELINE` c4-component 67 to 65, `CROSSING_BASELINE` c4-component 3 to 2 (`docs/graph-families.md` table updated). Remaining: none from this slice.

L2 (surface, lane side by lane-count growth): stopped, negative result, no `src/` change kept. Rule tried: when a blocked skip route has no interleaving conflict on either side, take the side whose lane count grows less (ties keep the preferred side; skipped above 256 intervals per side). Failing-first fixture `disjoint_lane_routes_share_one_side` (two blocked skip routes in opposite columns with disjoint gap intervals) measured scene width 349 on `fc833bb` and failed there. The rule as specified raised crossings in `class-routing` (0 to 2), `cyclic-classes` (0 to 1) and `state` (0 to 1), and in the reference fixtures `c4-boundary-endpoints` and `component-brackets` (0 to 1 each). The one narrowing the plan allows (switch only when the route's interval is disjoint from every interval on the other side) left the same crossings, so the rule was reverted. Its surface effect with the narrowing, before to after: `components` 190789 to 183671, `objects` 164077 to 154922, `state` 176459 to 161297, `usecases` 283088 to 272562, `cyclic-classes` 156854 to 162427 (up), `class-routing` unchanged. No bend or overlap value rose. The rejected rule changed 16 of 61 snapshot SVGs (6 examples, 10 reference fixtures); none is committed, and the committed example SVGs and ratchets are unchanged. Surface can only be reduced by lane choice without a crossing if the crossing pairs are first identified; that analysis is not part of this slice.

L3 (length, third track-order tie-break): the track-order cost in `graph_skip_cost.rs` is now `(overlaps, crossings, length)`. `length` is the sum of the varying segments' lengths quantised to 1/64 unit, added once before the pair scan so the branch-and-bound cut still holds; `best_order`, the search bounds and the identity tie rule are unchanged. Failing-first: `self_loop_track_takes_the_short_slot` (`tests/crossing_routes.rs`, `Order --> Order : revise` among three classes, 0 crossings) measured total length 716.74 on `7a3d3f5` and fails there; it measures 668.74 now. Measured with `quality_report` (before to after): class-routing length 3101.9 to 3046.6, components 1913.9 to 1858.6 (crossings stay 1, the pre-existing `persist` crossing with the `poll` loop), cyclic-classes 1966.2 to 1863.0. Bends, crossings, overlap and surface are unchanged in all 24 examples and every reference fixture; no ratchet changed. `tools/svg_snapshot.sh` changed 4 of 61 SVGs: the three above and c4-context, whose bottom-gap tracks were swapped with identical bends, crossings, surface and length (3718.96 both, so a tie in true length that the quantisation broke); it is recorded as a changed example with no metric gain. Visual check (rsvg-convert, scratchpad): the self loops close nearer their nodes, arrowheads stay on the node borders and labels stay clear. Lib tests (`cargo test --lib`, debug): 21.9 s on `7a3d3f5` (44 tests), 21.9 s after (46 tests); `ungrouped_layout_is_unchanged` 20.9 s before, 20.4 s after. Remaining: none from this slice; the example SVGs are not regenerated until L5.

L4 (aspect, report only): docs only. No `src/`, test or SVG change; the aspect column is unchanged from the baselines table (for example activity 1.777, c4-context 0.648) and `quality_report` still prints it for all 24 examples and reference fixtures. No option or layout decision was added; the reasons and the revisit condition are in [Aspect ratio decision](#aspect-ratio-decision). `tools/svg_snapshot.sh` output is byte-identical before and after (61 SVGs). Remaining: none from this slice.

L5 (cross-check and example regeneration): no `src/` change. Snapshot diff from `4cfada6` (the last regenerated examples commit) to `55eedea`: `tools/svg_snapshot.sh` changed 5 of 61 SVGs, all of them examples: c4-component, c4-context, class-routing, components and cyclic-classes. No reference fixture SVG changed. The committed `examples/diagrams/*.svg` equalled the `4cfada6` snapshot for all 24 examples before this commit. Determinism: two snapshot runs on the `55eedea` release CLI give identical manifests. Acceptance: `quality_report` shows no crossing, overlap or bend increase in any example or reference fixture against `4cfada6`; surface is unchanged in every example and fixture; length drops in class-routing, components and cyclic-classes, and c4-component drops from 3 to 2 crossings (bends 67 to 65, length 5000.2 to 4733.6). c4-context has identical report values (its tie-broken track swap from L3 is only visible in the SVG). Regenerated examples: the five above only. No rejected SVG. Visual check (rsvg-convert, scratchpad, base and final side by side): routes clear nodes and arrowheads land on node borders in all five. Remaining visual issues, all pre-existing in `4cfada6` and not caused by L1-L3 unless noted: c4-context `Gets account information from` sits on the `Uses` arrow and a route; components keeps the `persist` dashed route crossing the `poll` loop (the one crossing, unchanged); cyclic-classes `requests` label is crossed by the `refund` route, and the L3 move of the `revise` loop track now also runs its vertical through that label. These are label-over-route overlaps the current tests do not measure; they are recorded here as limitations, not fixed in this slice.

L6 (label clarity and adjacency in the track cost, label-owners slice S4): stopped, negative result, no `src/` or ratchet change kept. The plan's L2 label was already used above, so this entry takes the next number. Rule tried: the track cost becomes `(overlaps, crossings, clarity, adjacency, length)`; a label rectangle shared with final placement (`label_rect` in `graph_skip_cost.rs`) counts the other routes that touch it (clarity); a label that touches its own route in the current order may not leave it; gaps without a skip track are searched only when a moving label is touched (one narrowing of the first attempt, which had searched every such gap with a clarity hit and gave the same outputs). Failing-first, owner metric at `e42994f`: `route_through_a_label_is_shifted_off_it` is red (`labels touched by another route: [("error", 1)]`); `label_touching_its_route_stays_touching_it` is green (`second` 0.0, `dispatch` 4.0, `first` 3.7). Measured with the owner rules, candidate against `e42994f` (clarity = labels with clarity above 0; pairs = touching (label, route) pairs):

| File | Clarity labels / pairs | Adjacency mean / max | Crossings | Overlap | Bends | Length |
| --- | --- | --- | --- | --- | --- | --- |
| examples/c4-container | 3/3 to 2/2 | 4.18 / 6.0 unchanged | 6 unchanged | 63.64 unchanged | 49 unchanged | unchanged |
| examples/c4-context | 1/1 to 0/0 | 3.43 / 4.0 unchanged | 0 unchanged | 0 | 14 | unchanged |
| examples/class-routing | 4/4 to 2/2 | 5.98 / 20.0 unchanged | 0 unchanged | 0 | 29 | unchanged |
| examples/endpoint-labels | 5/12 to 5/11 | 56.71 / 134.2 unchanged | 8 to 2 | 0 | 11 | 2349.9 to 2357.2 |
| examples/state | 2/2 to 1/1 | 3.33 / 4.0 unchanged | 0 unchanged | 0 | 15 | unchanged |
| examples/usecases | 1/1 to 0/0 | 1.49 / 4.0 unchanged | 0 unchanged | 0 | 27 | 1457.4 to 1402.2 |
| reference/c4/c4-component | 1/1 to 0/0 | 4.00 / 4.0 unchanged | 3 unchanged | 0 | 65 | unchanged |
| reference/c4/c4-system | 1/1 to 0/0 | 4.40 / 6.0 unchanged | 0 | 0 | 68 | unchanged |
| reference/component-self-parallel | 3/3 to 0/0 | 1.50 / 4.0 unchanged | 4 to 0 | 0 | 9 | unchanged |
| reference/state-self-parallel | 3/5 to 1/2 | 1.00 / 4.0 unchanged | 4 to 0 | 0 | 9 | unchanged |
| reference/object-self-parallel | 3/3 to 0/0 | 1.00 / 4.0 unchanged | 4 to 0 | 0 | 9 | unchanged |

Per label, adjacency is identical for all 223 labels in the examples and reference fixtures; no label that touched its own owner moved away. Clarity fell in 17 labels and rose in one (`returns` in endpoint-labels, 0 to 1), while `itself` there fell from 2 to 0. The candidate changed 11 of 61 snapshot SVGs (exactly the 11 files in the table), and was deterministic across two runs. Visual check (rsvg-convert, scratchpad): `dispatch` in class-routing is no longer crossed by the `warm` route; `error` in state clears the `finish` route; in endpoint-labels `returns` is now crossed by a vertical route that passes through its box. Lib tests: 23.6 s at `e42994f`, 21.3 s with the candidate once the label part of the cost is computed only when the pair scan completes (33.5 s before, mostly `ungrouped_layout_is_unchanged`, 20.7 s to 30.8 s). Stop rule: the acceptance requires that no example gains a label clarity violation and that length rises only where clarity improves. endpoint-labels fails both (`returns` gained a clash; length +7.3 with the example's label count unchanged at 5), and the one narrowing did not change it. Reverted: `src/` and the ratchets are at `e42994f`; the test edits (`route_through_a_label_is_shifted_off_it` red, the owner-metric rewrite of `label_touching_its_route_stays_touching_it`) are parked in the stash named `label-owners S4 red test`. The full candidate diff is kept outside the repository. Not analysed: why the lexicographic search moved the endpoint-labels route into `returns`; a next attempt needs a new decision (for example rejecting any order that adds a clash to a label, not only moving ones), not another narrowing of this one. Crossings reduced by the gap search in endpoint-labels and in three reference fixtures show that searching skip-free gaps has an effect on its own.

### Final results at `55eedea`

Baseline is `4cfada6`. Metrics that changed are shown as `base to final`; unchanged metrics show the single value. Aspect is never changed by the slices (report only).

| Example | Crossings | Overlap | Bends | Surface | Aspect | Length | Changed in L5 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| activity-fork | 0 | 16.35 | 16 | 405961 | 1.174 | 1540.8 | no |
| activity-notes | 0 | 0.00 | 16 | 443871 | 1.361 | 1628.2 | no |
| activity | 0 | 0.00 | 16 | 393169 | 1.777 | 1995.2 | no |
| activity-repeat | 0 | 0.00 | 12 | 431768 | 1.787 | 2157.2 | no |
| activity-swimlanes | 0 | 0.00 | 4 | 237375 | 1.878 | 722.9 | no |
| c4-component | 3 to 2 | 0.00 to 0.00 | 67 to 65 | 1181827 to 1181827 | 0.755 | 5000.2 to 4733.6 | yes |
| c4-container | 5 | 0.00 | 49 | 1611706 | 1.189 | 5826.8 | no |
| c4-context | 0 | 0.00 | 14 | 1072358 | 0.648 | 3719.0 | no |
| classes-extended | 0 | 0.00 | 0 | 88991 | 2.942 | 114.9 | no |
| classes | 0 | 0.00 | 4 | 135854 | 1.115 | 289.9 | no |
| class-packages | 0 | 0.00 | 6 | 275971 | 1.011 | 841.8 | no |
| class-routing | 0 to 0 | 0.00 to 0.00 | 29 to 29 | 258931 to 258931 | 3.860 | 3101.9 to 3046.6 | yes |
| component-packages | 0 | 0.00 | 6 | 306273 | 1.339 | 702.1 | no |
| components | 1 to 1 | 0.00 to 0.00 | 17 to 17 | 190789 to 190789 | 1.355 | 1913.9 to 1858.6 | yes |
| cyclic-classes | 0 to 0 | 0.00 to 0.00 | 19 to 19 | 156854 to 156854 | 2.802 | 1966.2 to 1863.0 | yes |
| endpoint-labels | 8 | 0.00 | 11 | 240014 | 1.263 | 2349.9 | no |
| mindmap | 0 | 0.00 | 12 | 236480 | 0.628 | 824.3 | no |
| objects | 0 | 0.00 | 11 | 164077 | 2.606 | 1120.4 | no |
| sequence-extended | 0 | 0.00 | 3 | 294708 | 1.450 | 847.2 | no |
| sequence-notes | 0 | 0.00 | 0 | 372469 | 0.791 | 554.7 | no |
| sequence | 0 | 0.00 | 1 | 318347 | 1.486 | 694.5 | no |
| state | 0 | 0.00 | 15 | 176459 | 2.389 | 1446.0 | no |
| usecase-boundary | 4 | 0.00 | 10 | 322675 | 0.750 | 1452.7 | no |
| usecases | 0 | 0.00 | 27 | 283088 | 1.997 | 1457.4 | no |

## Label adjacency baseline

Status: measured, not ratcheted. Measured at `a8b0730` (no `src/` change in this slice) with `cargo test --test layout_quality label_adjacency_report -- --nocapture` (helper `tests/common/labels.rs`, sanity test `label_adjacency_sanity`). Adjacency is in scene units; a label within 24 units of its owner is not "distant".

Ownership assumptions (the scene records no owner for text):

- Title: a text emitted before the first non-text primitive of a scene. Skipped and counted as `titles`.
- Container or node label: a text whose bounds lie inside any `Rect`, `RoundedRect` or `Ellipse` (node text, package headers, note text). Skipped and counted as `contain`.
- Route label owner: the route (`polyline_routes`, same rule as the crossing metric) whose polyline is nearest to the label rectangle centre. Ties go to the lowest route index and are counted as `ties`.
- Endpoint label: the label rectangle lies within 24 units of a terminal (first or last point) of its owner route. Its owner is the nearest node-like rectangle (any non-`package` rectangle) to that terminal. Otherwise the label is an edge label.
- Edge label adjacency: distance from the label rectangle to the owner polyline. Endpoint label adjacency: distance from the label rectangle to the owner node. Touching gives 0.
- Clarity: number of other routes at distance 0 from the label rectangle (closed sets). A label with clarity above 0 is a clarity violation.

Known limitation: text that is neither inside a container nor a route label is measured as a route label. Examples are usecase actor names, sequence participant headers, and C4 external labels placed under their box. The scene does not mark them, so they inflate `max`, `>24` and the worst list (for example `Customer`, `Warehouse`, `Web client`, `Big Bank plc`). Read the worst-label column with that in mind.

| Example | Labels | Endpoint | Mean | Max | >24 | Clarity violations | Titles | Ties | Contained | Worst 3 (text adjacency clarity) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| activity | 6 | 1 | 20.4 | 43.6 | 3 | 0 | 1 | 1 | 4 | yes 43.6 0; Valid request? 25.8 0; More requests? 25.8 0 |
| activity-fork | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 1 | 0 | 5 | none |
| activity-notes | 3 | 0 | 14.6 | 25.8 | 1 | 0 | 1 | 0 | 8 | Stock available? 25.8 0; yes 9.0 0; no 9.0 0 |
| activity-repeat | 5 | 0 | 15.5 | 25.8 | 2 | 0 | 1 | 0 | 3 | Accepted? 25.8 0; More attempts? 25.8 0; yes 9.0 0 |
| activity-swimlanes | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 2 | 0 | 4 | none |
| c4-component | 22 | 1 | 17.1 | 84.1 | 5 | 0 | 1 | 3 | 24 | Outbox 84.1 0; Uses 51.3 0; [PostgreSQL] 34.0 0 |
| c4-container | 29 | 2 | 34.5 | 189.2 | 11 | 1 | 1 | 0 | 25 | Event Bus 189.2 0; Operations 124.0 0; Calls 110.9 0 |
| c4-context | 11 | 0 | 7.4 | 23.6 | 0 | 1 | 1 | 0 | 27 | [SMTP] 23.6 0; Big Bank plc 23.3 0; [enterprise] 6.0 0 |
| class-packages | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 0 | 0 | 10 | none |
| class-routing | 12 | 2 | 5.7 | 20.0 | 0 | 1 | 1 | 0 | 10 | many 20.0 0; 1 16.0 0; records 8.0 0 |
| classes | 1 | 0 | 4.0 | 4.0 | 0 | 0 | 1 | 0 | 8 | persists 4.0 0 |
| classes-extended | 6 | 2 | 52.7 | 123.1 | 3 | 0 | 1 | 0 | 5 | 1 123.1 0; contains 91.5 0; many 59.9 0 |
| component-packages | 3 | 1 | 4.7 | 6.0 | 0 | 0 | 1 | 0 | 7 | Source API 6.0 0; run 4.0 0; tokens 4.0 0 |
| components | 6 | 0 | 4.0 | 4.0 | 0 | 0 | 1 | 0 | 4 | submit 4.0 0; persist 4.0 0; retry 4.0 0 |
| cyclic-classes | 9 | 2 | 5.3 | 20.0 | 0 | 1 | 1 | 0 | 4 | 1 20.0 0; many 16.0 1; places 4.0 0 |
| endpoint-labels | 12 | 2 | 5.3 | 20.0 | 0 | 4 | 1 | 0 | 4 | 1 20.0 0; many many many many 16.0 3; 1 6.0 0 |
| mindmap | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 1 | 0 | 8 | none |
| objects | 8 | 4 | 10.5 | 20.0 | 0 | 0 | 1 | 0 | 8 | many 20.0 0; 1..* 20.0 0; 1 16.0 0 |
| sequence | 2 | 1 | 30.5 | 37.0 | 1 | 0 | 1 | 0 | 8 | Web client 37.0 0; POST /orders 24.0 0 |
| sequence-extended | 6 | 2 | 22.5 | 37.0 | 1 | 0 | 1 | 0 | 4 | User 37.0 0; 10. Submit order 24.0 0; 15. Normalize 24.0 0 |
| sequence-notes | 4 | 0 | 24.0 | 24.0 | 0 | 0 | 1 | 0 | 7 | request 24.0 0; forward 24.0 0; response 24.0 0 |
| state | 6 | 0 | 2.7 | 4.0 | 0 | 1 | 1 | 0 | 6 | progress 4.0 0; retry 4.0 0; reset 4.0 0 |
| usecase-boundary | 2 | 2 | 38.0 | 38.0 | 2 | 0 | 1 | 1 | 6 | Customer 38.0 0; Warehouse 38.0 0 |
| usecases | 5 | 2 | 16.1 | 38.0 | 2 | 1 | 1 | 1 | 5 | Customer 38.0 0; Administrator 38.0 0; retry 4.0 0 |

Ambiguous ownership (centre equidistant from two routes): activity (1), c4-component (3), usecase-boundary (1), usecases (1). Clarity violations (a label touched by another route): c4-container, c4-context, class-routing, cyclic-classes, endpoint-labels (4 labels, the worst with 3 other routes), state, usecases.

Remaining: the classification is heuristic (title, container, endpoint range 24, centre ownership). A sharper ownership needs the scene to record each label's owner, which is a scene-model change and is not part of this slice. Visual check of the worst labels is still open.

## Label adjacency baseline (corrected)

Status: measured, not ratcheted. Test-side correction at `8b61451` (no `src/` change, layout identical to `a8b0730`). Two measurement artifacts of the previous baseline are fixed; the layout is unchanged. Re-measure with `cargo test --test layout_quality label_adjacency_report -- --nocapture`.

Corrections:

- Grouping rule (labels). Consecutive text primitives that form one text block are one label, with one rectangle (union of the member boxes), one owner and one adjacency value. A text joins the open block when it directly follows the block's last member in primitive order, shares a left edge or a centre line with it (centred lines of different width differ in x, so a shared centre is the anchor for centred blocks), and starts no higher than the bottom of the previous line and no more than one line height (the previous line's box height) below it. The label text is the member texts joined by a space. Titles and container texts are not grouped (their counts are unchanged). Before this rule, `Reads/writes` and `[SQL]` were two labels with their own owners.
- Chevron rule (routes). A two-point polyline whose endpoint is the middle point of the immediately following three-point polyline (an open chevron arrowhead) is an edge route. Before, only two-point lines followed by a filled `Polygon` head were routes, so chevron-headed edges (for example the C4 relations, including the Bus route of `tests/reference/c4/c4-system.puml`) were invisible to crossings, overlap, length, clarity and adjacency.
- Sanity tests: `multi_line_label_is_one_label` and `two_point_chevron_edge_is_a_route` in `tests/layout_quality.rs`. Before the fix they failed with `labels: 2` (adjacency 26 and 8) and `routes: 0`.

Label table summary (all examples, corrected; previous values in the table above):

- Labels: 152 to 127 in total. Only `c4-component` (22 to 13), `c4-container` (29 to 16) and `c4-context` (11 to 8) change.
- Endpoint labels: 23, unchanged. Clarity violations: 10 labels in 7 examples (`c4-container`, `c4-context`, `class-routing`, `cyclic-classes`, `endpoint-labels` (4), `state`, `usecases`), unchanged.
- Over 24 units: `c4-component` 5 to 1, `c4-container` 11 to 3. Other examples unchanged.
- Max adjacency: `c4-component` 84.1 to 63.0, `c4-container` 189.2 to 152.3, `c4-context` 23.6 to 6.0.
- Mean adjacency: `c4-component` 17.1 to 9.8, `c4-container` 34.5 to 23.8, `c4-context` 7.4 to 3.8.
- Ties: `c4-context` 0 to 1 (a grouped label is now equidistant from two routes). Other examples unchanged.

| Example | Labels | Endpoint | Mean | Max | >24 | Clarity violations | Ties | Contained |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| activity | 6 | 1 | 20.4 | 43.6 | 3 | 0 | 1 | 4 |
| activity-fork | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 0 | 5 |
| activity-notes | 3 | 0 | 14.6 | 25.8 | 1 | 0 | 0 | 8 |
| activity-repeat | 5 | 0 | 15.5 | 25.8 | 2 | 0 | 0 | 3 |
| activity-swimlanes | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 0 | 4 |
| c4-component | 13 | 1 | 9.8 | 63.0 | 1 | 0 | 3 | 24 |
| c4-container | 16 | 2 | 23.8 | 152.3 | 3 | 1 | 1 | 25 |
| c4-context | 8 | 0 | 3.8 | 6.0 | 0 | 1 | 1 | 27 |
| class-packages | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 0 | 10 |
| class-routing | 12 | 2 | 5.7 | 20.0 | 0 | 1 | 0 | 10 |
| classes | 1 | 0 | 4.0 | 4.0 | 0 | 0 | 0 | 8 |
| classes-extended | 6 | 2 | 52.7 | 123.1 | 3 | 0 | 0 | 5 |
| component-packages | 3 | 1 | 4.7 | 6.0 | 0 | 0 | 0 | 7 |
| components | 6 | 0 | 4.0 | 4.0 | 0 | 0 | 0 | 4 |
| cyclic-classes | 9 | 2 | 5.3 | 20.0 | 0 | 1 | 0 | 4 |
| endpoint-labels | 12 | 2 | 5.3 | 20.0 | 0 | 4 | 0 | 4 |
| mindmap | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 0 | 8 |
| objects | 8 | 4 | 10.5 | 20.0 | 0 | 0 | 0 | 8 |
| sequence | 2 | 1 | 30.5 | 37.0 | 1 | 0 | 0 | 8 |
| sequence-extended | 6 | 2 | 22.5 | 37.0 | 1 | 0 | 0 | 4 |
| sequence-notes | 4 | 0 | 24.0 | 24.0 | 0 | 0 | 0 | 7 |
| state | 6 | 0 | 2.7 | 4.0 | 0 | 1 | 0 | 6 |
| usecase-boundary | 2 | 2 | 38.0 | 38.0 | 2 | 0 | 1 | 6 |
| usecases | 5 | 2 | 16.1 | 38.0 | 2 | 1 | 1 | 5 |

Changed crossing, overlap and route values (chevron rule; scene geometry, layout unchanged):

- `c4-component` crossings 2 to 3 (ratchet in `tests/crossing_budget.rs` updated); length 4733.6 to 4893.5.
- `c4-container` crossings 5 to 6 (ratchet updated); collinear overlap 0 to 63.64 (recorded in `OVERLAP_BASELINE`, not fixed: the overlap is between routes that were previously invisible and has not been inspected visually); length 5826.8 to 6143.7.
- Reference fixtures, length only (no crossing, overlap or bend change): `c4-escapes` 0 to 88.9, `c4-person` 0 to 88.9, `c4-probe-quote-escape` 0 to 71.6, `c4-probe-stereotype` 0 to 71.6, `c4-boundary-endpoints` 2353.2 to 2428.9, `c4-container` 734.9 to 1035.4, `c4-nested-boundaries` 845.1 to 928.8, `c4-system` 1272.7 to 1409.0.
- Exact-count calibration tests (`class-routing`, `components`, `endpoint-labels`) are unchanged: no value moved.

Known limitations: the ownership rules of the previous section still apply (nearest centre; endpoint range 24). A block joins only text that is directly consecutive in primitive order, so a label whose lines are emitted apart is not grouped. Containers are not grouped, so the `Contained` count still counts text primitives.

## Label adjacency baseline (owners)

Status: measured at `bf232e7` (scene owners from S2, no `src/` change in this slice). Clarity is ratcheted by `CLARITY_BASELINE` in `tests/layout_quality.rs`; adjacency is report only. Re-measure with `cargo test --test layout_quality label_adjacency_report -- --nocapture`. Implementation: `tests/common/labels.rs` (`scene_label_report`, `owned_label_report`, documented there). The heuristic `label_report` (nearest centre, geometric containers) is kept only for the parked track-cost test and the multi-line sanity test until S4.

Rules, taken from the scene owners (`Scene::owners`), not from geometry:

- `Title` texts are titles; `Node`, `Group`, `Note` and `Legend` texts are containers. Both are counted and skipped.
- All texts owned by one `EdgeLabel(i)` or one `EndpointLabel` form one label (union rectangle). Unowned texts are counted in `unowned`; the examples have none.
- Edge label adjacency: nearest polyline owned by `Edge(i)`. Endpoint label adjacency: nearest non-text primitive owned by `Node(n)`, or with `node: None` the terminal of the owned polyline at that end.
- Clarity: routes from `route_indices` whose owner is not `Edge(i)` and that touch the rectangle.

Failing-first record (`tests/layout_quality.rs`):

- At `bf232e7` the new tests did not compile: `owned_label_report` and `scene_label_report` unresolved, `CLARITY_BASELINE` missing (3 errors). That is the red state for this slice.
- `owned_label_uses_its_owner_not_the_nearest_route` first failed on its own fixture: a two-point line without an arrowhead is not a route under the crossing definition, so clarity was 0. The fixture route was made three points (still a clarity check against route B, adjacency 4 and clarity 1 as specified).
- The first full measurement panicked on `classes-extended`: an edge label whose only owned line is a two-point line with a composition diamond that `route_indices` does not recognise (the diamond is not at the line's tip). Edge adjacency therefore uses every polyline owned by `Edge(i)`, as the plan defines it; clarity keeps `route_indices`. The unrecognised two-point routes remain a gap of the crossing definition, not fixed here.
- `dispatch_true_owner_adjacency` and `examples_have_no_unowned_text` passed at their first run, after the metric was written. They measure the state the test describes; the compile red above is their red state.

Results, owner rules (all 24 examples; `unowned` is 0 for every example):

| Example | Labels | Endpoint | Mean | Max | >24 | Clarity violations | Titles | Contained | Worst 3 (text adjacency clarity) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| activity | 4 | 0 | 9.0 | 9.0 | 0 | 0 | 1 | 6 | "yes" (9.0 0); "no" (9.0 0); "yes" (9.0 0) |
| activity-fork | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 1 | 5 | none |
| activity-notes | 2 | 0 | 9.0 | 9.0 | 0 | 0 | 1 | 9 | "yes" (9.0 0); "no" (9.0 0) |
| activity-repeat | 3 | 0 | 8.7 | 9.0 | 0 | 0 | 1 | 5 | "yes" (9.0 0); "no" (9.0 0); "retry" (8.0 0) |
| activity-swimlanes | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 0 | 6 | none |
| c4-component | 9 | 0 | 4.2 | 6.0 | 0 | 1 | 1 | 32 | "Uses" (6.0 0); "Signs in [JSON/HTTPS]" (4.0 1); "Reads [JSON/HTTPS]" (4.0 0) |
| c4-container | 11 | 0 | 4.2 | 6.0 | 0 | 3 | 1 | 37 | "Calls [JSON/HTTPS]" (6.0 0); "Delivers" (6.0 0); "Escalates" (6.0 0) |
| c4-context | 7 | 0 | 3.4 | 4.0 | 0 | 1 | 1 | 29 | "Views balances and makes payments" (4.0 0); "Asks questions [Telephone]" (4.0 0); "Uses" (4.0 0) |
| class-packages | 2 | 0 | 4.0 | 4.0 | 0 | 0 | 0 | 8 | "places" (4.0 0); "bills" (4.0 0) |
| class-routing | 12 | 2 | 6.0 | 20.0 | 0 | 4 | 1 | 10 | "many" (20.0 1); "1" (16.0 0); "dispatch" (4.0 1) |
| classes | 1 | 0 | 4.0 | 4.0 | 0 | 0 | 1 | 8 | "persists" (4.0 0) |
| classes-extended | 6 | 4 | 14.0 | 20.0 | 0 | 0 | 1 | 5 | "many" (20.0 0); "1" (20.0 0); "1" (16.0 0) |
| component-packages | 3 | 0 | 4.7 | 6.0 | 0 | 0 | 1 | 7 | "ast" (6.0 0); "run" (4.0 0); "tokens" (4.0 0) |
| components | 6 | 0 | 4.0 | 4.0 | 0 | 0 | 1 | 4 | "submit" (4.0 0); "persist" (4.0 0); "retry" (4.0 0) |
| cyclic-classes | 9 | 2 | 5.9 | 20.0 | 0 | 2 | 1 | 4 | "1" (20.0 0); "many" (16.0 2); "requests" (5.3 1) |
| endpoint-labels | 12 | 10 | 56.7 | 134.2 | 8 | 5 | 1 | 4 | "up" (134.2 0); "loop" (110.6 1); "back" (90.9 0) |
| mindmap | 0 | 0 | 0.0 | 0.0 | 0 | 0 | 1 | 8 | none |
| objects | 8 | 4 | 10.5 | 20.0 | 0 | 0 | 1 | 8 | "many" (20.0 0); "1..*" (20.0 0); "1" (16.0 0) |
| sequence | 5 | 0 | 24.0 | 24.0 | 0 | 0 | 1 | 5 | "POST /orders" (24.0 0); "Save order" (24.0 0); "Order ID" (24.0 0) |
| sequence-extended | 5 | 0 | 24.0 | 24.0 | 0 | 0 | 1 | 5 | "10. Submit order" (24.0 0); "15. Normalize" (24.0 0); "20. Persist" (24.0 0) |
| sequence-notes | 4 | 0 | 24.0 | 24.0 | 0 | 0 | 1 | 7 | "request" (24.0 0); "forward" (24.0 0); "response" (24.0 0) |
| state | 6 | 0 | 3.3 | 4.0 | 0 | 2 | 1 | 6 | "submit [valid] / begin" (4.0 1); "progress" (4.0 0); "retry" (4.0 0) |
| usecase-boundary | 1 | 0 | 4.0 | 4.0 | 0 | 0 | 1 | 7 | "include" (4.0 0) |
| usecases | 3 | 0 | 1.5 | 4.0 | 0 | 1 | 1 | 7 | "retry" (4.0 0); "extend" (0.5 0); "include" (0.0 1) |

Changed rows against the corrected table above (same layout, owners instead of the nearest-centre guess):

- Containers, not labels: node texts that the guess read as labels: decision texts (`Valid request?`, `More requests?`, `Stock available?`, `Accepted?`, `More attempts?`), C4 element names and technology lines (`Database [PostgreSQL]`, `Session Cache [Redis]`, `Outbox [In-process queue]`, `API Application [container]`, `Big Bank plc [enterprise]`, `Internet Banking [system]`, `Operations [system]`, `Event Bus [Kafka] Account events`), `Source API`, participant headers (`Web client`, `User`) and actors (`Customer`, `Warehouse`, `Administrator`).
- Labels the guess did not report (inside a container rectangle or merged into another text block), now labels: `places`, `bills` (class-packages), `ast` (component-packages), `Save order`, `Order ID`, `201 Created`, `400 Bad Request` (sequence), `include` (usecase-boundary). `25. Saved` in sequence-extended is now an edge label instead of an endpoint label.
- Moved to their true owner (the guess used another route): `dispatch` (class-routing) adjacency 0 to 4.0, clarity 0 to 1; `first` 0.0 to 3.7, clarity 1; `records` 8.0 to 4.0; in classes-extended the cardinalities `1` and `many` (adjacency 123.1 and 59.9 by guess) are endpoint labels at 16 to 20, and `contains` is 91.5 to 6.0.
- Endpoint labels now measured to their node: endpoint-labels has 10 endpoint labels, 8 above 24 units (`up` 134.2, `loop` 110.6, `back` 90.9, `self` 87.0, `1..*` 67.3, `zero or more items` 63.3, `1` 43.6, `many many many many` 39.6). Those labels sit beside their own route, far from their node. The guess reported them at 0 to 6. This is the largest adjacency finding of the baseline.
- Clarity changes (labels touched by another route, now measured against the true owner): `Signs in [JSON/HTTPS]` (c4-component) 0 to 1; `Uses [HTTPS]` and `Reads/writes [SQL]` (c4-container) 0 to 1; `Delivers` adjacency 4.0 to 6.0; `submit [valid] / begin` (state) 0 to 1; `many` (class-routing) 0 to 1; `requests` (cyclic-classes) 0 to 1, `many` 1 to 2; `itself` (endpoint-labels) adjacency 0.0 to 4.0 and clarity 1 to 2.
- Clarity totals: 10 labels in 7 examples by the guess, 19 labels in 8 examples by owner (c4-component 1, c4-container 3, c4-context 1, class-routing 4, cyclic-classes 2, endpoint-labels 5, state 2, usecases 1). `CLARITY_BASELINE` takes these values; no example is lowered in this slice, since it is the first owner-based measurement.

Per-label true-owner values (adjacency, clarity), measured with the owner rules:

- class-routing `dispatch`: 4.0, 1 (its own route is 4 units away; the `warm` route at x = 180 crosses the label). `first`: 3.7, 1 (the `second` route at x = 141.8 crosses it). `second`: 0.0, 1 (it sits on its own route and the `warm` route at x = 173.5 crosses it).
- Parked fixture `LABEL_THROUGH_ROUTE` (state diagram in `crossing_routes.rs`, not an example; measured by a scratch test that is not committed): `progress` 4.0, 0; `error` 0.0, 1 (touches its own route and another route, the case the parked test targets); `finish` 4.0, 0.

Remaining: endpoint labels and group-border routes are measured but not routed (track cost models edge labels only, see S4); two-point routes with a non-tip head are not routes for clarity; adjacency for an endpoint label on a group-border end uses the terminal only.

## Spacing

Status: measured at the spacing slice (no `src/` change, no SVG change). Ratcheted by `SPACING_BASELINE` (examples) and `FIXTURE_SPACING_BASELINE` (reference fixtures) in `tests/layout_quality.rs`; see [Fixture ratchet](#fixture-ratchet). Re-measure with `cargo test --test layout_quality spacing_report -- --nocapture`. Implementation: `tests/common/spacing.rs`.

### Definition

- Two segments are compared only when they come from **different** edge routes (routes from `edge_routes`, as for crossings), and both are axis-aligned in the same direction (both horizontal or both vertical). Diagonal and zero-length segments are skipped.
- Perpendicular gap `d` is the distance between the two lines. Projection overlap `L` is the positive length of the intersection of the two extents along the shared direction.
- Violation: `0 < d < MIN_PARALLEL_GAP` and `L > 0`. Value of one violation: `L * (MIN_PARALLEL_GAP - d)`. Value of a diagram: sum over violations.
- `d = 0` is exact overlap and stays in the overlap metric only. Crossing segments are not parallel and never count.
- Shared-port pairs: a violating pair whose two routes have a terminal point in common (both routes leave the same port). They are counted in every violation total and reported separately in the `shared` column, so the share can be judged.
- Minimum gap: the smallest `d` over all measured parallel pairs with `L > 0`, violating or not (`-` when there are none).

### MIN_PARALLEL_GAP

`MIN_PARALLEL_GAP = 6.0` scene units, which is half of the layout track pitch. The pitch is `TRACK = 12.0` (`src/layout/graph_core.rs`, vertical spacing between unlabeled tracks). Two parallel tracks at the pitch keep a full pitch of separation. The SVG stroke width is 1.3 (`src/adapters/svg.rs`), so a gap of 6 leaves about 4.7 units of clear space between two strokes, which is enough to read two lines as two. A gap below half a pitch means that the layout put two tracks in one another's way. The value is a documented fraction of the track pitch, not a tuned number: no layout code reads it. Changing it changes the baseline, so it must be re-measured if it moves.

Two copies exist: `tests/common/spacing.rs` (metric) and `src/layout/graph_skip_cost.rs` (track-order cost, crate-private). Integration tests cannot import the crate-private one, so they stay equal by a check instead of a shared module. Choice: option (a), a text check. `layout_parallel_gap_matches_spacing_metric` in `tests/layout_quality.rs` reads the single `const MIN_PARALLEL_GAP: f64 = <literal>;` line from `src/layout/graph_skip_cost.rs` and asserts it equals `common::spacing::MIN_PARALLEL_GAP`. It fails if the line is missing, duplicated, or unparsable. Moving the constant to a shared module was not chosen, to keep the layout code unchanged.

### Baseline

Measured at this slice, all 24 examples. `pairs` = violating pairs, `value` as defined above, `shared` = violating pairs with a shared port.

| Example | Pairs | Value | Min gap | Shared |
| --- | ---: | ---: | ---: | ---: |
| activity | 0 | 0.00 | 53.79 | 0 |
| activity-fork | 0 | 0.00 | 75.28 | 0 |
| activity-notes | 0 | 0.00 | 88.19 | 0 |
| activity-repeat | 0 | 0.00 | 102.74 | 0 |
| activity-swimlanes | 0 | 0.00 | 225.84 | 0 |
| c4-component | 0 | 0.00 | 23.64 | 0 |
| c4-container | 0 | 0.00 | 15.10 | 0 |
| c4-context | 0 | 0.00 | 40.94 | 0 |
| class-packages | 0 | 0.00 | 32.67 | 0 |
| class-routing | 0 | 0.00 | 12.00 | 0 |
| classes | 0 | 0.00 | 50.44 | 0 |
| classes-extended | 0 | 0.00 | - | 0 |
| component-packages | 0 | 0.00 | 31.08 | 0 |
| components | 0 | 0.00 | 22.50 | 0 |
| cyclic-classes | 0 | 0.00 | 14.00 | 0 |
| endpoint-labels | 1 | 64.00 | 0.67 | 0 |
| mindmap | 0 | 0.00 | 61.88 | 0 |
| objects | 0 | 0.00 | 9.32 | 0 |
| sequence | 0 | 0.00 | 71.64 | 0 |
| sequence-extended | 0 | 0.00 | 47.64 | 0 |
| sequence-notes | 0 | 0.00 | 142.92 | 0 |
| state | 2 | 201.41 | 2.67 | 0 |
| usecase-boundary | 0 | 0.00 | 12.00 | 0 |
| usecases | 1 | 12.95 | 5.53 | 1 |

Reference fixtures: 37 measured. Violations in 3 of them:

| Fixture | Pairs | Value | Min gap | Shared |
| --- | ---: | ---: | ---: | ---: |
| tests/reference/graph-families/component-self-parallel.puml | 1 | 49.45 | 4.21 | 0 |
| tests/reference/graph-families/state-pseudostates.puml | 1 | 234.75 | 0.08 | 0 |
| tests/reference/structural-expansion/object-self-parallel.puml | 1 | 102.27 | 2.30 | 0 |

The other 34 fixtures have no violation. At this slice fixtures had no ratchet table; they are ratcheted from `32a9de2` on, see [Fixture ratchet](#fixture-ratchet).

Worst pairs (by value) at this slice: `state-pseudostates` (fixture, value 234.75, gap 0.08) at x about 114.6 between routes 2 and 4; `state` (value 184.27, gap 2.67) at x about 134.0 and 136.7 between routes 4 and 6; `object-self-parallel` (fixture, value 102.27, gap 2.30) at x 74.2 and 76.5; `endpoint-labels` (value 64.00, gap 0.67) at x 221.3 and 222.0; `component-self-parallel` (fixture, value 49.45, gap 4.21) at x 73.8 and 78.1. Coordinates are scene units from the first scene; the routes are the edge routes of that scene.

Reading: the violations are near-overlaps between parallel stretches. Two of the three violating fixtures are named `*-self-parallel`, so their pairs come from parallel self loops. Shared-port violations are rare (1 of 7 violating pairs, in `usecases`). The ratchet only lowers these numbers; a layout fix must not raise any value and must not add an overlap or a crossing.


### Spacing as layout cost

Status: measured at this slice, with a `src/` change in `src/layout/graph_skip_cost.rs`. Ratchet `SPACING_BASELINE` lowered for `state` only. The new track-order cost is `(overlaps, spacing, crossings, length)`, compared lexicographically, so a spacing violation ranks above any crossing and below any overlap.

- Spacing term: for each pair of segments of different routes in the track-order search, the quantised value `overlap * (MIN_PARALLEL_GAP - gap)` (in 1/64 units) when `0 < gap < MIN_PARALLEL_GAP` and the projections overlap; zero otherwise. Same geometry as the metric; `MIN_PARALLEL_GAP` is duplicated in `graph_skip_cost.rs` because integration tests cannot import crate-private items, and the two must stay equal (checked by `layout_parallel_gap_matches_spacing_metric`, see [MIN_PARALLEL_GAP](#min_parallel_gap)).
- Search: unchanged (same permutations, same `TRACK_SEARCH_BUDGET`, same branch-and-bound cut, which still holds because every component only grows).
- Regression test: `state_example_routes_keep_parallel_spacing` in `tests/crossing_routes.rs`. HEAD: 2 pairs, value 201.41 (gaps 5.57 and 2.67). Fixed: 0 pairs.

Before and after (HEAD `167efc0` to this slice). Only two SVGs changed in `tools/svg_snapshot.sh` output; every other example and reference fixture is byte-identical.

| File | Spacing pairs / value | Clarity | Adjacency mean / max | Crossings | Overlap | Bends | Length |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `examples/diagrams/state` | 2 / 201.41 to 0 / 0.00 | 2 to 1 | 3.3 / 4.0 to 3.3 / 4.0 | 0 to 0 | 0 to 0 | 15 to 15 | 1446.0 to 1446.0 |
| `tests/reference/graph-families/state-pseudostates` | 1 / 234.75 to 0 / 0.00 | not in label report | not in label report | 0 to 0 | 0 to 0 | 10 to 10 | 967.3 to 967.3 |

Not fixed by this slice, unchanged (byte-identical SVGs): `endpoint-labels` (1 pair, 64.00, gap 0.67) and `usecases` (1 pair, 12.95, gap 5.53, shared port). Their violating segments are vertical runs at fixed x positions. The track-order search only permutes horizontal tracks, so it reaches a violation only when a changing end of a track moves an overlap; these two did not improve. The reference fixtures `component-self-parallel` (49.45) and `object-self-parallel` (102.27) are unchanged as well.

Acceptance: the rule "spacing pairs drop to zero in every example where nonzero" is narrowed to the examples whose violations are reachable by track order. Two examples remain nonzero, as listed above. No example gained a crossing, an overlap or a bend; clarity fell in `state` and did not rise anywhere; adjacency did not change; length did not change.

### Fixed-x spacing

Status: the four violating pairs left after the track-order slice are fixed. `SPACING_BASELINE` is ratcheted to 0 for `endpoint-labels` and `usecases`. Fixtures had no ratchet table at this slice; their values are recorded here and ratcheted from `32a9de2` on (see [Fixture ratchet](#fixture-ratchet)). Crossing baseline `endpoint-labels` (`tests/crossings.rs`) lowered from 8 to 2 by this change.

Diagnosis (HEAD `563cb65`). The segments are placed by the track assignment of their gap, not by the port offsets. Port x values are spread evenly over each side of a node (`graph_core.rs`, attachments) and are correct; the near-overlap comes from two vertical runs of different routes that overlap in y, one leaving a port and one entering another, whose horizontal tracks are in the wrong order.

- `endpoint-labels`: the source port of `Parent -> ChildC` (x 221.33, from the bottom of `Parent`) and the target port of `Parent -> ChildB` (x 222.00, top of `ChildB`) run in y 293 to 305 in gap 1. Gap 1 has no rank-skipping route, so `refine_skip_tracks` never reordered its tracks.
- `usecases`: the `include` route and the self loop `retry` of `Place order` share the Cardinal bottom midpoint (stub at y 579.83), and the loop's drop (x 216.29) runs 5.53 from the `include` descent into `Validate payment` (x 210.76) in y 604 to 631. Their tracks are in a gap with no rank-skipping route, so it was never searched.
- `component-self-parallel` and `object-self-parallel`: the source port of the second `Worker -> Store` (`Node -> Peer`) at x 74.2 and the target port of the first at x 76.5 (`Peer` top) run in y 126 to 154 in gap 1. Gap 1 holds only adjacent and self-loop routes, so it was never searched. Swapping the two horizontal tracks removes the overlap; the port x values stay.

Fix: `refine_skip_tracks` (`src/layout/graph_core.rs`) searches a gap with no rank-skipping route when its current order holds a parallel near-overlap (spacing value above zero among its varying segments). The search itself is unchanged: same permutations, same cost tuple `(overlaps, spacing, crossings, length)`, same budget, identity kept on ties. Gaps without a violation keep their order, so every other SVG is byte-identical. No port, column, label or metric code changed.

Failing-first. Regression tests in `tests/crossing_routes.rs` (`endpoint_labels_routes_keep_parallel_spacing`, `usecases_routes_keep_parallel_spacing`, `component_self_parallel_routes_keep_parallel_spacing`, `object_self_parallel_routes_keep_parallel_spacing`). HEAD: all four red with the values above (gaps 0.67, 5.53, 4.21, 2.30; overlaps 12.00, 27.64, 27.64, 27.64). After: green.

Before and after (temporary measurement harness, not committed, over all 61 examples and reference fixtures, HEAD vs this slice). Only these four rows changed; every other input has identical metrics and an identical SVG.

| File | Spacing pairs / value | Crossings | Overlap | Bends | Length | Clarity violations | Adjacency mean / max |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `examples/diagrams/endpoint-labels` | 1 / 64.00 to 0 / 0.00 | 8 to 2 | 0 to 0 | 11 to 11 | 2349.92 to 2277.92 | 5 to 5 | 56.71 / 134.20 to same |
| `examples/diagrams/usecases` | 1 / 12.95 to 0 / 0.00 | 0 to 0 | 0 to 0 | 27 to 27 | 1457.44 to 1402.16 | 1 to 0 | 1.49 / 4.00 to same |
| `tests/reference/graph-families/component-self-parallel` | 1 / 49.45 to 0 / 0.00 | 4 to 0 | 0 to 0 | 9 to 9 | 675.06 to 675.06 | 3 to 0 | 1.50 / 4.00 to same |
| `tests/reference/structural-expansion/object-self-parallel` | 1 / 102.27 to 0 / 0.00 | 4 to 0 | 0 to 0 | 9 to 9 | 675.51 to 675.51 | 3 to 0 | 1.00 / 4.00 to same |

No crossing, overlap or bend increased anywhere. Length did not increase. Clarity and adjacency did not get worse anywhere. Changed SVGs (`tools/svg_snapshot.sh`, 61 inputs): the four files in the table only.

Visual check (`rsvg-convert`, scratch only): `usecases` separates the `include` descent from the `retry` loop. `object-self-parallel` routes `reply` around the `second` route. `endpoint-labels` and `component-self-parallel` show no new crossings. Route and label overlaps that predate this slice remain: endpoint labels such as `many many many many` are still crossed by vertical runs, and the `include` label of `usecases` touches its own dashed route. Label placement is out of scope here and was not changed.

Limits: a gap without a rank-skipping route is searched only when it has at most `MAX_MIXED_TRACKS` modelled tracks, as for skip gaps; a larger gap with a violation is still left as it is.

### Fixture ratchet

`FIXTURE_SPACING_BASELINE` in `tests/layout_quality.rs` gives every reference fixture (`tests/reference/**/*.puml`, 37 files) a `(path, pairs, value)` entry. Paths are repository-relative. Semantics match `SPACING_BASELINE`: a fixture fails if it renders with more violating pairs than recorded, or with a value above its recorded value (plus 0.01). A fixture that fails to render also fails. `every_fixture_has_a_spacing_baseline` fails if any fixture has no entry, or an entry has no file, and the table must stay in sorted path order.

Measured at HEAD `32a9de2` (before the table was added): all 37 fixtures have 0 pairs and value 0.00. This includes `component-self-parallel`, `object-self-parallel` and `state-pseudostates`, which violated at the baseline slice and were fixed by `563cb65` and `4407746`. The table records these zeros. Values may only fall.

### Spacing measurement: node side and larger gaps

Measure-only slice: no `src/`, test or SVG change. The instrumentation and the scratch test used for these numbers were not committed. Inputs: 24 examples (`examples/diagrams`) and 37 reference fixtures, at HEAD `aeede0e`.

#### Node-side spacing (definition)

Routes that run close to a node border they do not attach to. For a node `N` (every `Rect`, `RoundedRect` or `Ellipse` primitive whose role is not a container or decoration: `package`, `c4-legend`, `fork`, `background`, `frame`, `container`, `state-composite`, `lifeline`, `participant-box`), and a route `R` whose two terminal points are both off `N`'s border:

- A horizontal (vertical) segment of `R` is a candidate when its fixed coordinate lies outside `N`'s extent across its axis, at perpendicular distance `d` from the nearest side of `N`, and its extent overlaps `N`'s side by a positive length `L`.
- Violation: `0 < d < MIN_PARALLEL_GAP` (6.0). Value: `L * (MIN_PARALLEL_GAP - d)`.
- `d = 0` (the segment lies on the border) is counted separately as on-border, not as a violation.
- A segment that enters the node's interior is not part of this metric.

Result at `MIN_PARALLEL_GAP = 6.0`: 0 violations and 0 on-border segments in all 61 inputs (24 examples, 37 fixtures). Nothing to report as a worst case.

Sensitivity check only (not a threshold change): at `d < 40` the same code finds 47 violating segments in 23 files. The five worst, by value, with the scene coordinates of the segment (scene units; node as x, y, width, height):

| File | Route | Node (role) | Segment | Gap | Overlap | Value |
| --- | ---: | --- | --- | ---: | ---: | ---: |
| `examples/diagrams/c4-container.puml` | 9 | (446.68, 567.27, 150.97, 78.92) (`c4-element`) | (146.73, 670.19) to (785.48, 670.19) | 24.00 | 150.97 | 2415.45 |
| `tests/reference/c4/c4-direction-hints.puml` | 1 | (229.00, 236.84, 120.00, 59.28) (`c4-element`) | (369.00, 118.28) to (369.00, 320.13) | 20.00 | 59.28 | 1185.62 |
| `examples/diagrams/state.puml` | 5 | (69.00, 342.20, 135.41, 88.92) (`state`) | (42.00, 538.05) to (42.00, 250.92) | 27.00 | 88.92 | 1155.98 |
| `examples/diagrams/sequence.puml` | 1 | (25.00, 259.92, 413.87, 357.84) (`fragment`) | (99.68, 227.92) to (243.87, 227.92) | 32.00 | 144.19 | 1153.54 |
| `examples/diagrams/class-routing.puml` | 6 | (94.73, 686.61, 108.53, 122.56) (`class`) | (235.00, 583.33) to (235.00, 880.45) | 31.73 | 122.56 | 1013.24 |

Reading: a route passing 20 to 30 units from a box is not a spacing problem at a 6-unit threshold; the sensitivity rows only show that the detector fires. The metric is not kept as a test helper: at the defined threshold it has no rows, so an informational table would be empty and a ratchet would guard nothing. If a future layout change produces a node-side violation, add a helper in `tests/common/spacing.rs` with unit tests then.

#### Larger gaps (track-order limit)

Question: does any gap hold a spacing violation and more than `MAX_MIXED_TRACKS` (5) modelled tracks, so that `refine_skip_tracks` leaves it unsearched?

- Measured with a temporary instrumented `refine_skip_tracks` (reverted, not committed) that prints every gap with more than `MAX_MIXED_TRACKS` modelled tracks and its pre-search spacing value among varying and other segments.
- Result: 0 gaps with more than 5 modelled tracks in all 61 inputs. The largest modelled gap holds 5 tracks (4 gaps). Nothing is left unsearched by the limit.
- Probe with threshold lowered to 1 modelled track, for context: 70 gaps with at least 2 tracks were visited. 7 of them had a pre-search spacing value above zero, all with at most 5 tracks (`examples/diagrams/cyclic-classes`, `endpoint-labels`, `state`, `usecases`; `tests/reference/graph-families/component-self-parallel`, `state-pseudostates`; `tests/reference/structural-expansion/object-self-parallel`). These are inside the searched range.

#### Visual sweep (rsvg-convert, scratch PNGs, 1x and zoomed crops)

Rendered with `tools/svg_snapshot.sh` at HEAD `aeede0e`, then `rsvg-convert`. Not fixed; this is a list.

- `activity`: clean.
- `activity-fork`: clean.
- `activity-notes`: clean.
- `activity-repeat`: clean.
- `activity-swimlanes`: clean.
- `c4-component`: clean at 1x. Labels `Calls`, `Stores sessions` and `Calls` sit tight to routes; not zoomed.
- `c4-container`: route crossing label: `Reads/writes [SQL]` crossed by the API to Database route at x about 567, y about 775. Also `Reports to` route crosses the `Delivers` route at about (785, 1135), and `Sends e-mail` touches the enterprise boundary at x about 230.
- `c4-context`: route crossing label: `Gets account information from` crossed by the `Uses` route at about (754, 652).
- `classes`: clean.
- `classes-extended`: clean.
- `class-packages`: clean.
- `class-routing`: route crossing labels, four: `dispatch` crossed by the `warm` route at about (180, 215), `first` crossed by the `second` route at about (142, 452), `second` crossed by the `warm` route at about (173, 480), `many` crossed by the `Audit` route at about (165, 908). Dense; several routes also cross each other.
- `component-packages`: clean.
- `components`: clean. `poll` and `persist` sit beside their routes, not crossed.
- `cyclic-classes`: route crossing labels: `many` at about (116, 143) and `requests` at about (148, 213), both crossed by vertical runs.
- `endpoint-labels`: route crossing labels: `many many many many` (about x 178 to 330, y 143) crossed by vertical runs, plus `self`, `loop` and `itself` next to lines. Known, see the baseline section.
- `mindmap`: clean.
- `objects`: route crossing label: `contains` crossed by the `1..*` route at about (164, 452).
- `sequence`: clean.
- `sequence-extended`: clean (the note sits over the API lifeline by design).
- `sequence-notes`: clean. The `one trust boundary` note covers the Service lifeline for about 35 units, by design of the note.
- `state`: route crossing label: `submit [valid] / begin` crossed by the `retry` route at about (186, 275).
- `usecase-boundary`: clean.
- `usecases`: route crossing label: `include` crossed by its own dashed route at about (211, 643). Known, see the baseline section.

Counts: 16 clean, 8 with a route-crossing label (`c4-container`, `c4-context`, `class-routing`, `cyclic-classes`, `endpoint-labels`, `objects`, `state`, `usecases`). No route through a node, no parallel lines closer than the threshold, and no unreadable label was seen. Coordinates are approximate, read from zoomed crops.

## Label clearance

Status: slices S1 to S5 and S7 of the [label clearance plan](superpowers/plans/2026-12-17-label-clearance.md) landed, and the endpoint slice S8 (`self`, see Endpoint result) on top of them (S6 docs are the Results, Endpoint result and Remaining below). Clarity is ratcheted by `CLARITY_BASELINE`, own crosses by `OWN_CROSS_BASELINE`. The diagnosis below was measured at `855847e`.

### Diagnosis

Clarity violations (labels touched by a route of another edge) measured with the owner rules: c4-component 1, c4-container 3, c4-context 1, class-routing 4, cyclic-classes 2, endpoint-labels 5, state 1 (1 label, `submit [valid] / begin`), usecases 0 (`CLARITY_BASELINE` lowered from `state 2` and `usecases 1`, the values measured after `563cb65` and `4407746`). Own crosses: c4-container 1, c4-context 1, class-routing 1, cyclic-classes 3, endpoint-labels 1, objects 1, state 1, usecases 1. The examples with a clarity violation: 17 labels in 8 examples.

Every intruder of a clarity violation is a port column of a sibling edge on the same node side as the label's own route end. None is a lane, a horizontal track, or a moved column. The label is wider than the horizontal run of its own route, so it reaches the sibling's port column. Placement (`src/layout/graph_core.rs`): an edge label is at `x = left + 6`, `y = t1 + CLEAR`, hanging below its labelled track inside a band reserved in the gap; endpoint labels sit in their stacked row at `port x + 6`.

| Example | Label (kind) | Own run (x) / width | Intruder (sibling port column) | Clear position along own route |
| --- | --- | --- | --- | --- |
| c4-component | `Signs in [JSON/HTTPS]` (edge) | 131-568 / 81 | Edge 8, x 175 | slide right in band, x 177.7, adj 4 |
| c4-container | `Uses [HTTPS]` (edge) | 112-522 / 46 | Edge 8, x 146.7 | slide in band, x 98.9, adj 4 |
| c4-container | `Corresponds` (edge) | 78-87 / 87 | Edge 8, x 146.7 | slide left in band, x 0.1, adj 0 (far) |
| c4-container | `Reads/writes [SQL]` (edge) | 522-537 / 86 | Edge 3, x 567.5 | only beside own vertical, adj 6 |
| c4-context | `Gets account information from` (edge) | 706-755 / 205 | Edge 2, x 835.4 | slide left in band, x 550.7, adj 0 |
| class-routing | `dispatch` (edge) | 132-149 / 52 | Edge 3, x 180 | only beside own vertical, adj 6 |
| class-routing | `first` (edge) | 122-125 / 23 | Edge 9, x 141.8 | slide left in band, x 102.6, adj 0 |
| class-routing | `second` (edge, adj 0) | 142-149 / 45 | Edge 3, x 173.5 | none at adj 0; own target vertical crosses it |
| class-routing | `many` (endpoint) | port 132.7 | Edge 6, x 165.3 | mirror left of port, same row |
| cyclic-classes | `many` (endpoint) | port 99.3 | Edges 1, 3 | mirror left of port, same row |
| cyclic-classes | `requests` (edge) | 132-133 / 54 | Edge 5, x 148.3 | only beside own vertical, adj 6 |
| endpoint-labels | `many many many many` (endpoint, edge 0) | port 172.3 / 149 | Edges 1-4 | mirror left of port, same row |
| endpoint-labels | `many many many many` (endpoint, edge 1) | port 188.7 / 149 | Edges 2-4 | none |
| endpoint-labels | `zero or more items` (endpoint) | port 221.3 / 117 | Edges 3, 4 | only far (move above 150) |
| endpoint-labels | `loop` (endpoint, self loop) | port 205 | Edge 2 | only beside own vertical, adj 6 |
| endpoint-labels | `itself` (edge, self loop) | 205-270 / 29 | Edges 2, 4 | slide right in band, x 240.2, adj 4 |
| state | `submit [valid] / begin` (edge) | 114-154 / 128 | Edge 3, x 185.8 | none |

Own crosses (not clarity; a label whose own route enters its rectangle). Measured per label at `855847e`: `c4-container` `Corresponds` (adj 0), `c4-context` `Gets account information from` (adj 0), `class-routing` `second` (adj 0), `cyclic-classes` `produces`, `notifies` and `refund` (adj 0 each, 3 in total), `endpoint-labels` `self` (endpoint, adj 87.0), `objects` `contains` (adj 0), `state` `error` (adj 0), `usecases` `include` (adj 0). A label at adjacency 0 that is crossed by its own route is not moved by the plan (`second` rule, section 5). `contains` and `include` have a clear slide in band at adjacency 0 (`contains` x 112.8, `include` x 166.9).

Clarity labels by measurement (per label, not per pair): `endpoint-labels` `many many many many` (edge 0, clarity 4 at adjacency 16.0; edge 1, clarity 3 at adjacency 39.6), `zero or more items` (2), `itself` (2), `loop` (1); `class-routing` `dispatch`, `many`, `first`, `second` (1 each); `cyclic-classes` `many` (2) and `requests` (1); `c4-container` `Uses [HTTPS]`, `Reads/writes [SQL]` (adj 4.0), `Corresponds`; `c4-component` `Signs in [JSON/HTTPS]`; `c4-context` `Gets account information from`; `state` `submit [valid] / begin`. The table above gives expected clear positions; S3 and S4 measure the actual values.

### Placement pass

Implementation: `src/layout/graph_label_clear.rs` (`clear_edge_labels`, called from `layout_core` after every route and label is placed and before the extents are computed). Routes, tracks, ports, lanes and gap heights are not touched; only label rectangles move, and only along their own route.

- Order: labels in edge index order, edge label before the endpoint labels of the same edge. Each label is first tested with `label_hits` (other routes touching it, own route entering its open interior, nodes within `CLEAR`, other labels touching it). A clear label is kept.
- Edge label (not clear): candidates are x values in its band. The band (y and height) is kept. The labelled run is the own horizontal segment one `CLEAR` above the label that contains the label's left vertical (`x - 6`). A candidate must overlap that run in x. Obstacles are blocked as open x-intervals: other routes and other labels with a 2-unit margin, own non-run segments with the same margin, nodes with `CLEAR`. The free x nearest the current x wins, ties to the smaller x.
- Edge label that touched its own route (adjacency 0): only own-vertical touch positions (`x - w` and `x` of an own vertical in the band) are candidates, so it stays touching and crosses nothing of its own route.
- Edge label, still not clear after S3 (S5): it moves to the side of a vertical of its own route, 6 units off it and overlapping it in y. The first candidate is the band y; otherwise the nearest free y along that vertical. Only edge labels take this rule.
- Endpoint label (not clear): the mirror across its port in the same row, `x = port - 6 - w` with `port = x - 6` (S4), is tried first. It must be clear, keep the own touch if it had one, and not raise the distance to the nearest node above `ENDPOINT_ADJACENCY_LIMIT` (24). If the mirror fails, the label is placed just above its own terminal at its current x (S8): its bottom sits `CLEAR` above the terminal and its top is clamped to the pre-pass top, so the vertical extent is kept. It must be within `ENDPOINT_RANGE` (24) of its terminal, within 6 units of its node (`BESIDE_TERMINAL_ADJACENCY_LIMIT`), no further from its node than before, and clear. An endpoint label is measured to its node, so no own touch is required.
- Every candidate lies in `[min_x, max_x]` of the pre-pass geometry (per axis, since the canvas width is the largest right edge). A move therefore cannot change the canvas size upward. Each move keeps the label disjoint from other labels and 4 units from nodes.
- Budget: `LABEL_CLEARANCE_BUDGET` = 1,000,000 obstacle checks (segments, nodes and labels visited per label, charged before each label is searched). When it is exhausted, the remaining labels keep their rectangles. The pass is iterative and uses no hash maps; ties and order are deterministic.
- Why not track order (L6): track order changes which routes exist where, so it moved other drops into labels that were clear and cannot see a label wider than its own run. Moving only labels keeps routes byte-identical, so no crossing, overlap, bend, spacing or length can change.

### Results

L7 (label clearance, slices S1 to S4 and the S3 correction). Measured with `tests/layout_quality.rs` (`label_adjacency_report`) and `tools/svg_snapshot.sh` (61 inputs) against `855847e`.

| Example | Clarity labels before to after | Own crosses before to after | Adjacency mean, max (before, after) | Canvas |
| --- | --- | --- | --- | --- |
| c4-component | 1 to 0 | 0 to 0 | 4.2, 6.0 (same) | same |
| c4-container | 3 to 2 | 1 to 1 | 4.2, 6.0 (same) | same |
| c4-context | 1 to 0 | 1 to 0 | 3.4, 4.0 (same) | same |
| class-routing | 4 to 2 | 1 to 1 | 6.0, 20.0 to 5.8, 20.0 | same |
| cyclic-classes | 2 to 1 | 3 to 0 | 5.9, 20.0 (same) | 236.59 to 233.69 wide |
| endpoint-labels | 5 to 4 | 1 to 1 | 56.7, 134.2 (same) | same |
| objects | 0 to 0 | 1 to 0 | 10.5, 20.0 (same) | same |
| state | 1 to 1 | 1 to 0 | 3.3, 4.0 (same) | same |
| usecases | 0 to 0 | 1 to 0 | 1.5, 4.0 (same) | same |
| all examples | 17 to 10 | 10 to 3 | | |

- Labels that cleared clarity: `Signs in [JSON/HTTPS]`, `Uses [HTTPS]`, `Gets account information from`, `first` (class-routing), `many` (class-routing), `many` (cyclic-classes), `itself` (endpoint-labels). Labels that cleared an own cross: `contains` (objects), `include` (usecases), `error` (state), `produces`, `notifies`, `refund` (cyclic-classes), and `Gets account information from` (c4-context).
- Adjacency: every label at adjacency 0 before the pass is still at 0 (test `label_touching_its_route_stays_touching`, all nine). Per example the mean and max over all labels did not rise (class-routing mean 6.0 to 5.8; all other values equal).
- Routes: outside the label `<text>` elements and the canvas header, the SVG of every changed input is byte-identical to `855847e`, so crossings, overlap, bends, spacing and route length are unchanged everywhere. The canvas shrinks in two inputs (`cyclic-classes` 236.59 to 233.69, reference `state-pseudostates` 185.11 to 181.47); none grows.
- Changed SVGs: 18 of 61. Nine examples (c4-component, c4-container, c4-context, class-routing, cyclic-classes, endpoint-labels, objects, state, usecases) and nine reference fixtures ( c4/c4-back-birel, c4/c4-container, c4/c4-direction-hints, graph-families/component-self-parallel, graph-families/state-pseudostates, graph-families/state-self-parallel, graph-families/state-topology, structural-expansion/object-self-parallel, structural-expansion/usecase-direction). Committed `examples/diagrams/*.svg` are not regenerated (S7).
- Ratchets: `CLARITY_BASELINE` c4-component 1 to 0, c4-container 3 to 2, c4-context 1 to 0, class-routing 4 to 2, cyclic-classes 2 to 1, endpoint-labels 5 to 4, state 2 to 1 (S1), usecases 1 to 0 (S1). `OWN_CROSS_BASELINE` (new) lowered to the measured values above.
- Correction to S3 (`f4a6eb1`): the first S3 run looked for the labelled run by overlap with the label's current x. A label that stands beyond the right end of a short run (`first`, class-routing) found no run and was not moved. The run is now the one the label hangs from (it contains `x - 6`). Clarity of class-routing 3 to 2 (`first`), mean 6.0 to 5.8, nothing else changed.
- Not met from the plan: `Corresponds` (c4-container) and the first `many many many many` (endpoint-labels, edge 0) cannot reach clarity 0 under these rules. The plan's clear position for `Corresponds` (x 0.1) would cross its own vertical at x 86.6, and its only touch position is not free (see Remaining). The endpoint mirror of the 149-unit label starts left of the canvas (x 17 against a minimum of 42), which the surface rule forbids. The plan expected 3 labels left after S5; the measured count after S4 is 10.

### S5 and S7 results

S5 (beside the own vertical, `12ac8d0`): an edge label that is still not clear and did not touch its own route moves to the side of a vertical of its own route, 6 units off it, overlapping it in y. The first candidate is the band y; otherwise the nearest free y along the vertical. Only edge labels take part: an endpoint label's adjacency is measured to its node, so the cap of 6 cannot hold for a label far from its node (`loop` at 110.6 stays). The y slide was the plan's first rule; the y-fixed narrowing was not needed.

- Labels cleared (clarity 1 to 0, adjacency at most 6): `dispatch` (class-routing, 4.0 to 6.0), `requests` (cyclic-classes, 5.3 to 6.0), `Reads/writes [SQL]` (c4-container, 4.0 to 6.0). Reference fixtures with the same mechanism: `Publishes` (c4/c4-component, 4.0 to 2.0) and `Emits` (c4/c4-system, 6.0 to 6.0).
- Labels at adjacency 0 are unchanged. Route polylines, ports and tracks are byte-identical: outside `<text>` lines, every changed SVG equals HEAD before S5.
- Surface and length: unchanged for all 61 inputs (`quality` values equal). Canvas unchanged.
- Ratchets lowered to measured values: `CLARITY_BASELINE` class-routing 2 to 1, cyclic-classes 1 to 0, c4-container 2 to 1. `OWN_CROSS_BASELINE` unchanged. `dispatch_true_owner_adjacency` now asserts the cleared state.

S7 (example regeneration): nine committed examples differed from the output of the same HEAD code. Apart from `cyclic-classes`, whose canvas narrows 236.59 to 233.69, the differences are text lines only. They were regenerated from the release CLI with the input file argument and copied over `examples/diagrams`. The changed label texts, by file: `c4-component` `Signs in [JSON/HTTPS]`; `c4-container` `Uses [HTTPS]`, `Reads/writes [SQL]`; `c4-context` `Gets account information from`; `class-routing` `dispatch`, `many`, `first`; `cyclic-classes` `many`, `requests`, `produces`, `notifies`, `refund`; `endpoint-labels` `itself`; `objects` `contains`; `state` `error`; `usecases` `include`. Each moved along its own route. Unchanged examples are byte-identical to the regenerated output. The changed examples were rasterized with rsvg-convert and inspected.

### Endpoint result (S8)

Investigation at `e9c4b8d` (`examples/diagrams/endpoint-labels.puml`). Terminals and route polylines were read from the scene; clear positions were checked by a grid search over the pre-pass extent (x 35 to 411.9, y from the node top 79.64) with the placement rules above, using the label size of the layout (19.64 units high). The search and its raw output are in scratch and are not committed.

| Label (owner edge, terminal) | Before: adjacency, clarity, own cross | Routes touching it | Clear position within 24 of its terminal and 6 of its node |
| --- | --- | --- | --- |
| `many many many many` (edge 0, source (172.33, 119.28)) | 16.0, 4, 0 | edges 1, 2, 3, 4 | none. The band under `Parent` is crossed by five verticals (x 188.67, 205, 221.33, 237.67, 270); the mirror starts at x 17.7, left of the pre-pass minimum (35) |
| `many many many many` (edge 1, source (188.67, 119.28)) | 39.6, 3, 0 | edges 2, 3, 4 | none. Right of the terminal the verticals at 205, 221.33, 237.67 and 270 block it; left of it the label reaches the own vertical of edge 0 at x 172.33 and the vertical at x 84 |
| `zero or more items` (edge 2, source (221.33, 119.28)) | 63.3, 2, 0 | edges 3, 4 | none. Clear positions within 6 of `Parent` lie more than 24 from the terminal; the only clear band near the terminal is blocked by the verticals at 237.67 and 270 |
| `loop` (edge 3, target (205, 119.28)) | 110.6, 1, 0 | edge 2 | none. Beside its own vertical there is no 26.5-unit gap between x 188.67 and 221.33 (the gaps are 16 wide) |
| `self` (edge 3, source (254, 99.46)) | 87.0, 0, 1 | none | yes: above its own stub, adjacency 4.0, own cross 0 |

Only `self` moved. Its clear position is `x` 258 (unchanged) with its top clamped to the node top (79.64), so the label box ends 0.18 units above the stub at y 99.46. That is clear under the closed-set rules, which allow no margin for endpoint moves (an edge-label slide keeps 2 units); a 2-unit margin would lift the label above the pre-pass top, and the vertical extent is kept on purpose. `examples/diagrams/endpoint-labels.svg` is regenerated from the release CLI with the input file argument in the commit after this one. Rasterized with rsvg-convert, the word sits at the top right corner of `Parent`, above the loop's stub, and reads with it.

Failing-first: `endpoint_label_beside_its_terminal_clears_own_cross` (`tests/crossing_routes.rs`) measured `self` at HEAD as own cross 1, adjacency 87.01, clarity 0; it passes with own cross 0, adjacency 4.0, clarity 0.

Acceptance (before `e9c4b8d` to the S8 commit): `tools/svg_snapshot.sh` changed 1 of 61 SVGs, `examples/diagrams/endpoint-labels/endpoint-labels-0.svg`, and in it only the `<text>` line of `self` (y 218.88 to 92.31). Routes, nodes, canvas and every other output are byte-identical. `endpoint-labels` label report: mean adjacency 56.7 to 49.8, labels over 24 from 8 to 7, own crosses 1 to 0, clarity 4 unchanged (the three labels that stay unclear are listed under Remaining). Ratchet: `OWN_CROSS_BASELINE` endpoint-labels 1 to 0; `CLARITY_BASELINE` endpoint-labels stays 4.

### Endpoint port spacing (S9): negative result

Goal: widen the sibling port spacing on the node side so that `many many many many` (edges 0 and 1), `zero or more items` and `loop` sit clear beside their own terminals (clarity 0, adjacency within 24). Measured at `1a22478`: `many` edge 0 clarity 4 (adjacency 16.0), edge 1 clarity 3 (39.6), `zero or more items` clarity 2 (63.3), `loop` clarity 1 (110.6).

Cause: layout assigns the ports of a Spread side at `b.x + b.width * (k + 1) / (count + 1)` (`src/layout/graph_core.rs`, port loop after the attachment sort), and node widths come from the measured node sizes, so the gap is `width / (count + 1)`. `Parent` is 98 wide with five bottom attachments, a 16.3-unit gap. A label beside its terminal is 117 to 149 wide, and every sibling vertical below the node crosses that band, so a clear slot needs a gap of about label width plus 8 (about 157 for the widest label). That is a node width of about 940 for `Parent`.

Tried (not committed, source reverted):

- Over-approximate rule: widen each Spread node to `(ends + 1) * (widest endpoint label + 8)`, where `ends` counts every edge end at the node. The three labels' clarity moved, but `many` edge 0 landed at adjacency 39.6 (cap 24), and 20 SVGs changed, including c4-component, c4-container, c4-context, class-routing, classes-extended, cyclic-classes, objects, state, usecases and four reference fixtures. Those changes were not measured against the metrics and fail the no-change rule.
- One narrowing: widen only when `width / (ends + 1)` is below the widest label plus 8. Still 21 SVGs changed (the same examples plus three reference fixtures), and `many` edge 0 stayed at adjacency 39.6. Stopped here.

Node-side widening needs the attachment side of each edge, which `layout_core` computes after the rows, so it also needs a pre-pass or a second layout. Neither is in this slice. Failing-first test not kept: the red test `wide_endpoint_labels_clear_their_siblings` (crossing_routes) observed `many` edge 0 clarity 4 at HEAD, and the narrowed experiment passed clarity but failed adjacency 24.

### Target-end pull-in (S10)

Problem at `83ed2cb`: the target-end cardinality labels of `endpoint-labels` (`1` at ChildB, `1..*` at ChildC) were already clear (clarity 0, own cross 0), so the placement pass left them where the default offset put them, 43.6 and 67.3 units from their child boxes, although the space beside the boxes was free. `1` at ChildA sat 20 units above its box in the same way, and the same pattern held for `many` and `1` in `classes-extended` and `objects`, and for `1` and `4` in `tests/reference/structural-expansion/object-ownership.puml`.

Cause: the pass only moved labels that were not clear (`clear_edge_labels`, the early `continue`). A clear label was never pulled towards its terminal.

Rule (general, no example names or coordinates): a clear target-end endpoint label (slot 2, the last point of its route) whose node adjacency is above `BESIDE_TERMINAL_ADJACENCY_LIMIT` (6) moves just above its terminal, keeping its x, with its layout bottom `ROUTE_MARGIN` (2) above the terminal. The owner node is the node whose top border carries the terminal; it is left out of the clearance test and must stay at least 2 from the label. Other nodes keep `CLEAR`. The move must stay inside the pre-pass extents and the endpoint range, and be clear by the rules of edge labels. Labels at adjacency 6 or less, and labels at adjacency 0, never move. The layout rectangle is the glyph box plus 4 units (`ascent + descent + 4`, `src/layout/graph.rs`), and the glyph adjacency measured by the tests is 4 units more than the layout gap: a layout gap of 2 measures 6.0, a layout gap of 4 measures 8. The tests use `<= 6.0`, so the moved labels sit exactly on the limit.

Failing-first: `target_labels_of_children_sit_beside_their_box` (`tests/crossing_routes.rs`) measured at `83ed2cb`: `1` at ChildB adjacency 43.64, clarity 0, own cross 0; `1..*` at ChildC adjacency 67.28, clarity 0, own cross 0. First attempt with the existing beside-terminal candidate (layout gap `CLEAR` 4) measured adjacency 8 for the glyphs and failed the test, so the owner-aware gap of 2 is needed.

Measured after: `1` at ChildB 43.64 to 6.00, `1..*` at ChildC 67.28 to 6.00, `1` at ChildA 20.00 to 6.00. Other moved labels: `many` and `1` in classes-extended (20.00 to 6.00 each), `many` and `1..*` in objects (20.00 to 6.00 each), `1` and `4` in object-ownership (20.00 to 6.00 each). Clarity 0 and own cross 0 for every moved label, before and after.

Invariant tests: the stress checks of `graph_core` and `graph_groups` required every label 4 units from every node. A target-end label beside its own terminal node now has the owner gap of 2 (`BESIDE_OWNER_GAP`); every other node keeps 4. The owner is the node whose top border carries the terminal (`terminal_owner`). No other invariant changed.

Acceptance: `tools/svg_snapshot.sh` changed 4 of 61 SVGs (`endpoint-labels`, `classes-extended`, `objects`, reference `object-ownership`), and in each only `<text>` lines changed (x unchanged, y moved). All routes, nodes, canvas sizes and the SVG headers are byte-identical. `quality_report` rows (crossings, overlap, bends, surface, aspect, length) are identical for all 24 examples and every reference fixture. Clarity and own-cross ratchets are unchanged. The regenerated examples are `examples/diagrams/endpoint-labels.svg`, `classes-extended.svg` and `objects.svg`; the reference fixture is not regenerated.

Visual check (rsvg-convert, scratchpad): in endpoint-labels the `1` labels stand just above ChildA and ChildB, and `1..*` just above the top left of ChildC, all clear of routes. In objects the `1..*` label stands at the top right of `line item`, and in classes-extended `1` stands above `Product`.

Remaining: the target label of a child whose terminal has a route passing its right side (`1..*` at ChildC has the `back` route at x 376.33) stays at the x of the default offset; a slide along the box top was not tried. Labels at the source end and labels of groups are not pulled in.

### Remaining

After S5 (clarity labels, measured with the owner rules; the list above is the S4 state and is superseded here for `dispatch`, `requests`, `Reads/writes [SQL]`):

- `Corresponds` (c4-container, adjacency 0, own cross 1) and `second` (class-routing, adjacency 0, own cross 1): touching at adjacency 0, not moved.
- `many many many many` (endpoint-labels, edges 0 and 1), `zero or more items` and `loop` (endpoint-labels, adjacency 110.6): no clear position within the endpoint range and node cap (see Endpoint result). They stay as they are; the labels are wider than the gaps between sibling ports, so they need a placement outside this pass. S9 (node-side port widening) was tried and recorded as a negative result under Endpoint port spacing (S9); it changed 20 or more unrelated SVGs, so it was not committed.
- `submit [valid] / begin` (state, adjacency 4.0), and the reference fixtures `state-implicit` `submit`, `state-labels` `event second`, `state-self-parallel` `complete` (adjacency 0) and `restart` (adjacency 0): not moved.

Clarity labels (touched by a route of another edge), by mechanism:

- `submit [valid] / begin` (state, adjacency 4.0, clarity 1): crossed by the `retry` route; no clear position found in its band.
- `second` (class-routing, adjacency 0, clarity 1, own cross 1): touching at adjacency 0. It is not moved: no touch position in its band was free (not traced further).
- `Corresponds` (c4-container, adjacency 0, clarity 1, own cross 1): its only touch position in the band (its own vertical at x 86.6, label at x 86.6) is not free. The plan's position x 0.1 would cross that vertical (the 87-unit label would span it).
- `many many many many` (endpoint-labels, edge 0, clarity 4, adjacency 16.0) and edge 1 (clarity 3, adjacency 39.6), `zero or more items` (clarity 2, adjacency 63.3), `loop` (clarity 1, adjacency 110.6): the endpoint labels are 117 to 149 wide, the sibling ports are about 16 apart, and the mirror leaves the canvas (see the correction above).
- Own cross: none remaining in endpoint-labels (`self` fixed in S8). The own crosses of c4-container, class-routing and the other examples are in the table above.

Visual check (rsvg-convert, scratchpad, final renders): class-routing `many` now reads left of its port in its row, and `first` and `dispatch` read as attached to their own routes. Limitation: a label placed by a touch position at adjacency 0 sits flush against its own vertical line (`refund`, `contains`, `error`, `second`, `itself`), with no inset. The label is still measured as touching its own route, not crossing it, but the glyphs touch the line. The fix would be an inset of a few units on own-vertical touch positions, which is a new rule and is not part of S1 to S4. Endpoint labels in endpoint-labels remain crowded, as before.

## Activity jogs

Small-offset jogs in activity diagrams: a route of two bends whose middle run is horizontal and shorter than `JOG_LIMIT` (12, the bar overhang). Guarded by `activity_small_offset_jogs_do_not_grow` (`ACTIVITY_JOG_BASELINE`, `tests/layout_quality.rs`).

Causes measured at `b1b4ba1`:

- `activity-fork`, `receive order` to fork bar, offset 8.18: the bar centre is the midpoint of the outer branch centres, and the three branches have different widths, so the bar centre sits 8.18 left of the row centre that `receive order` uses.
- `activity-fork`, `ship order` from join bar, offset 8.18: the same cause on the join side.
- `activity-fork`, fork bar to `check payment` (offset 8.17) and `check payment` to join bar (8.17): the middle branch is 8.17 from the bar centre. These two stay (see residual below).
- `activity`: no jog under the limit. Its jogs are branch edges with offsets of 53 units and more.
- `Validate cart` (named in the request) is not in `activity`, `activity-fork` or any other activity example; no jog in the corpus is attributed to it.

Rule (`src/layout/activity.rs`, `bar_port_x`): a fork or join bar that has exactly one edge on a side lets that edge land on the bar at its partner's centre x, when that x lies inside the bar span and within `BAR_PORT_LIMIT` (12, equal to `FORK_BAR_OVERHANG`) of the bar centre. Bars with several edges on a side keep the shared centre port. Threshold: an offset within the bar's own end margin is a knick, not a branch.

Failing-first: `activity_small_offset_jogs_do_not_grow` measured 4 jogs at `b1b4ba1` in `activity-fork` against a baseline of 2 (red). It passes with the rule.

Residual (2 jogs, `activity-fork`, kept): the middle branch shares its y-run with the two outer branches of the same fork (or join). A straight drop at x 283.22 would cross the outer branches' horizontal run at the shared mid y, so it would add crossings; removing it needs a different bus layout and is not part of this slice.

Acceptance (before to after, `quality_report` and `tools/svg_snapshot.sh` over 61 inputs):

| File | Crossings | Overlap | Bends | Length | Surface | Spacing pairs / min gap | Clarity |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| activity-fork | 0 to 0 | 16.35 to 16.35 | 16 to 12 | 1540.8 to 1524.5 | 405961 unchanged | 0 / 75.28 to 0 / 112.92 | 0 to 0 |

No other example or reference fixture changed in the report or in the snapshot. `tools/svg_snapshot.sh` changed one of 61 SVGs: `examples/diagrams/activity-fork.svg`. `examples/diagrams/activity.svg` is unchanged (it had no jog under the limit). Canvas unchanged. The `BEND_BASELINE` entry for `activity-fork` is lowered from 16 to 12. The 16.35 overlap is pre-existing in the shared join run and is not changed.

Visual check (rsvg-convert, scratchpad): the receive-to-fork and join-to-ship edges are straight verticals that land on the bars; the fork and join buses are unchanged.

## Future ideas

- Curved routes (Bezier or spline) as an opt-in style. Would replace the orthogonal-route guarantees with curve-based equivalents and change most example output. Not planned.

## Label work status (closed)

Label clearance closed at 82af75d. Accepted known gaps, recorded in the sections above and not planned:

- Endpoint labels `many many many many` (edges 0 and 1), `zero or more items`, `loop` in `endpoint-labels`: labels wider than the sibling port gap. Widening needs a pre-pass that sizes nodes from port counts and label widths (S9 negative result).
- `submit [valid] / begin` (state), `second` (class-routing), `Corresponds` (c4-container): no free position in band.
- Touch-position labels at adjacency 0 sit flush on their own vertical, no inset.

## Operand-order ranking (S1)

Status: classes only. Reversed class arrows (`<--`, `<|--`, `<|..`, `--*`, `--o`) now rank the written left-hand name first, as PlantUML does. The arrow keeps its semantic direction; only the ranking order changes.

Implementation: a layout-side rank hint. `ClassRelation` gains `reversed_arrow: bool` (public field: exhaustive struct literals must set it; the frontend is the only constructor). `GraphEdgeSpec` and `GroupEdgeSpec` gain `to_ranks_first` (crate-private, `false` for every family except class). `graph_rank::rank_rows` visits hinted edges from their ranking-first end, so the DFS order and cycle breaking honour it. Parser direction was not swapped: arrowheads, cardinalities and routes still use `from -> to`.

Jar reference (PlantUML 1.2026.10, `plantuml.jar` SHA-256 `142e5069…c2739d4`, development only, input file argument, scratch output). Vertical order, top first:

- `class Parent` / `class Child` / `Parent <|-- Child`: Parent (y 12), Child (y 96). Triangle tip on Parent's bottom border.
- `class Parent` / `class Child` / `Child --|> Parent`: Child (y 12), Parent (y 96). Triangle tip on Parent's top border. The left-hand name is first here too, so the brief's example that said Parent should be above Child in this form was wrong; the rule and the jar agree.
- `examples/diagrams/classes.puml` (`Repository <|.. SqlRepository`, `SqlRepository --> Order`): jar order Repository, SqlRepository, Order. Before: SqlRepository, Repository, Order (wrong). After: Repository, SqlRepository, Order.

Failing-first (`tests/classes.rs`, HEAD `f6cbd22`): `written_parent_ranks_above_child` red: Parent y 134.64, Child y 35.00 (Child on top). `trailing_inheritance_ranks_written_left_first` green at HEAD and kept as a guard (Child 35.00, Parent 134.64). Both green after the change; the written probe now gives Parent 35.00, Child 134.64.

`tools/svg_snapshot.sh` (61 SVGs, deterministic across two runs at HEAD): one changed, `examples/diagrams/classes/classes-0.svg`. No reference fixture changed. The other 60 files are byte-identical.

`quality_report`, HEAD to after (columns: crossings, overlap, bends, surface, aspect, length):

| Example | Before | After |
| --- | --- | --- |
| classes | 0, 0.00, 4, 135854, 1.115, 289.9 | 0, 0.00, 0, 104404, 2.360, 135.6 |

All other example and reference rows are unchanged. Aspect is report only. Canvas: 349 x 389 before, 210 x 496 after (PlantUML 163 x 364). The bend ratchet `BEND_BASELINE` for classes moves from 4 to 0; no other ratchet changes.

Visual check (rsvg-convert, scratch): the interface now sits on top with the realization triangle on its border; the `persists` label is clear of the route and the vertical route is straight.

Remaining: object and use-case reversed forms follow in the S2 section below. Component reversed forms were dropped there. State has no reversed form in this grammar.

### Reversed forms in object and use-case diagrams (S2)

Status: object and use-case reversed arrows rank the written left-hand name first. Component reversed arrows were implemented, measured, and dropped (see below). State has no reversed form: `Parent <-- Child` is `UnsupportedFeature` (`unsupported state statement`), so it is not ranked.

Jar probes (PlantUML 1.2026.10, the same development jar, input file argument, scratch output). Each input declares `Child` first, then `Parent`, so declaration order alone would put Child on top. Vertical order, top first:

- Component: `[Parent] <-- [Child]` and `[Parent] <.. [Child]`: Parent above Child (y 45 vs 127). Forward `[Child] --> [Parent]`: Child above.
- Object: `Parent <-- Child`, `Parent <.. Child`, `Parent --* Child` and `Parent --o Child`: Parent above Child (y 27 vs 99). Forward `Child --> Parent`: Child above.
- Use case: `(Parent) <-- (Child)`, `(Parent) <|-- (Child)` and `(Parent) <.. (Child)`: Parent above Child (y 31 vs 96). Forward `(Child) --|> (Parent)`: Child above.
- Whole fixture `tests/reference/structural-expansion/usecase-direction.puml`: jar order Customer (85), Checkout (144), Pay (227), Member (364). Member is last, below Pay, which `Pay <-- Member` places first.

Failing-first (HEAD `93d8e0f`, one `reversed_link_ranks_written_left_first` test per family):

- Object (`tests/objects.rs`): Parent y 134.64, Child y 35.00 (Child on top). Red.
- Use case (`tests/usecase.rs`, loops `<--`, `<|--`, `<..`): `<--` red with Parent y 139.75, Child y 35.00. The loop stops at the first failure, so the other two forms were not observed red at HEAD. All three pass after the change.
- Component (`tests/components.rs`): red with Parent y 134.64, Child y 35.00. The fix was dropped, so this test is kept with `#[ignore]` and the reason in the attribute.

Implementation: `ObjectLink` and `UseCaseLink` gain a crate-private `reversed_arrow: bool`, set from the parser's reversed flag. Layout sets `GraphEdgeSpec::to_ranks_first` from it, reusing the S1 rank hint. The public model does not expose the field, so no public field or exhaustive-match change is added. Downside: the two structs can no longer be built from outside the crate with a struct literal. No consumer or test does that today.

Component attempt (dropped): with the same hint, `examples/diagrams/components` (its one reversed link is `Store <.. [Audit Log]`) went from 17 to 19 bends, which fails the `BEND_BASELINE` ratchet. Crossings went from 1 to 0, total length from 1858.6 to 1809.3, and surface from 190789 to 146866. The new layout moves Audit Log to the bottom, and the `API -- [Audit Log]` and `API .. Store` routes wrap around the left side. The only narrowing that would remove the bend increase is to skip `<..`, but the jar also ranks `<..` written-left first, so that would contradict the probe. The component family is therefore dropped and the component links keep semantic-direction ranking. `component-reverse` was unchanged in bends (8) under the attempt, but it is not part of the change.

Measured result (`quality_report`, HEAD to after):

| Input | Crossings | Overlap | Bends | Surface | Aspect | Length |
| --- | --- | --- | --- | --- | --- | --- |
| `structural-expansion/usecase-direction` | 0 to 0 | 0.00 to 0.00 | 14 to 10 | 112674 to 111832 | 2.541 to 2.522 | 863.0 to 805.4 |

All other example and reference rows are unchanged, including `objects`, `usecases`, `usecase-boundary` and every object fixture. Only `tests/reference/structural-expansion/usecase-direction.puml` changes its SVG among the 61 snapshot inputs (`tools/svg_snapshot.sh`, before: the HEAD release binary; after: the working tree).

No ratchet changes. `usecase-direction` has no bend ratchet, so none is lowered. The spacing and clarity ratchets pass.

Visual check (rsvg-convert, scratch): the use-case fixture now reads top-down as Customer, Checkout, the dashed include, Pay, and the `direct` arrow from Member enters Pay from below with its arrowhead on Pay's outline. The generalization triangle is on Customer's outline. Member's routes wrap around the left edge, as they did before.

Remaining: component reversed forms (see the attempt above); no narrowing has been found that keeps the bend ratchet.

## Activity decision hexagons (S4)

Status: decisions are hexagons sized to their label, matching PlantUML 1.2026.10 in size and shape. Changed in `src/layout/activity.rs` only. Branch-label placement and the 35% height goal in [comparison analysis](comparison-analysis.md#5-plan-plantuml-like-output-native-at-runtime) are not done (see Remaining).

Jar measurements (PlantUML 1.2026.10, `plantuml.jar` in the repository, input file argument, scratch output; never a committed artefact). Default font: decision label at 11 px, hexagon 76.0 x 24.0 for `Accepted?` (label 51.98 wide), 94.3 x 24.0 for `Valid request?`. At `skinparam ActivityFontSize 14` and `ActivityDiamondFontSize 14`, the same hexagon is:

| Label (14 px) | Label width | Jar hexagon | Ours after |
| --- | ---: | ---: | ---: |
| `Valid request?` (activity) | 89.503 | 113.503 x 24.000 | 113.50 x 24.00 |
| `More requests?` (activity) | 97.269 | 121.269 x 24.000 | 121.27 x 24.00 |
| `Stock available?` (activity-notes) | 101.952 | 125.952 x 24.000 | 125.95 x 24.00 |
| `Accepted?` (activity-repeat) | 66.159 | 90.159 x 24.000 | 90.15 x 24.00 |
| `More attempts?` (activity-repeat) | 97.261 | 121.261 x 24.000 | 121.27 x 24.00 |

The rule, from the jar: width = max(label width, 24) + 24; height = max(label block height, 24); the top edge is the label width; the side corners are 12 units in and at mid-height. Two-line labels keep the 12-unit inset (jar: `line one` / `line two?` at 14 px gives 79.255 x 32.197).

Failing-first (`tests/activity.rs`, red at `fc53069`): `decision_hexagon_matches_plantuml_size` saw width 227.006 against 113.503 (height 71.28 against 24). `decision_hexagon_has_plantuml_vertices` saw 4 vertices against 6. `decision_label_fits_inside_hexagon` passed at HEAD and still passes: the label corners lie inside the shape.

Implementation: decision size is `(max(label width, 24) + 24, max(label height, 24))` and the polygon has six vertices with 12-unit side insets. Node-box test helpers in `tests/activity.rs` now count six-point polygons too, and `long_decision_text_is_inside_its_diamond` checks containment in the hexagon instead of the rhombus inequality. Without that change the node-avoidance helper would have dropped every decision from its obstacle list.

Snapshot (`tools/svg_snapshot.sh`, 61 SVGs, HEAD against after): three SVGs changed and 58 are byte-identical. The changed ones are the three examples that contain decisions: `activity`, `activity-notes` and `activity-repeat`. No reference fixture changed.

| Example | Canvas before | Canvas after | Bends | Crossings | Overlap | Spacing (min gap) | Clarity | Length | Aspect |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| activity | 470.35 x 835.91 | 470.35 x 741.34 | 16 to 16 | 0 to 0 | 0.00 to 0.00 | 53.79 to 53.79 | 0 to 0 | 1995.2 to 1947.9 | 1.777 to 1.576 |
| activity-notes | 571.14 x 777.17 | 571.14 x 729.89 | 16 to 16 | 0 to 0 | 0.00 to 0.00 | 88.19 to 88.19 | 0 to 0 | 1628.2 to 1628.2 | 1.361 to 1.278 |
| activity-repeat | 491.51 x 878.45 | 491.51 x 783.89 | 12 to 12 | 0 to 0 | 0.00 to 0.00 | 102.74 to 102.74 | 0 to 0 | 2157.2 to 2062.6 | 1.787 to 1.595 |

Canvas width is unchanged everywhere; only height falls. The surface column (canvas area) falls with it: activity 393169 to 348691, activity-notes 443871 to 416867, activity-repeat 431768 to 385290. Spacing and label-clarity reports are identical for every example. No bend, crossing, overlap, spacing or clarity ratchet changed, so none was lowered.

Visual check (rsvg-convert, scratch): the hexagons read as decisions and hold their labels. Branch labels stay clear of the hexagon and of the note boxes in `activity-notes`. The `retry` loop in `activity-repeat` routes as before.

Remaining: branch labels still sit below the decision, not at its side corners (the S4 goal). Canvas height falls 11%, not the 35% the S4 goal asks for; the rest of the height is action size and row gaps, which are a separate slice. The rhombus merge diamond is unchanged.

## Sequence spacing and row pitch (S5a)

Measured from PlantUML 1.2026.10 (`plantuml.jar`, SHA-256 `142e5069…c2739d4`, development reference only). Two participants with short labels sit 49.675 apart, so the box gap is 10 (`API` 36.565 wide, `Web` 42.786). A third participant `Store` (47.462 wide) sits 55.125 from `Web`. Consecutive one-line messages are 28.949 apart. Each extra label line adds 14.949. The last baseline of a label sits 4.755 above its arrow. A label wider than the gap forces the gap to label width + 24 (`again`, 31.808 at 13 pt, gives 55.808). Our message labels are 14 pt, not 13 pt, so the label-driven gap is measured against our own widths.

Before (HEAD `3a843e3`): gap 120.000, row pitch 47.641, label baseline 27.0 above the arrow. After: gap 49.68, row pitch 28.94, baseline 4.75 above the arrow.

Rule: adjacent lifelines sit half a box on each side plus a 10-unit box gap, plus the depth allowance for activations. Actor columns keep their 70-unit minimum. A message's label needs its lifeline span to be at least label width + 24, and every lifeline it crosses must clear that end, so no label runs through a lifeline. A one-line message row is label height + 9.3, and the arrow sits 8 above the row bottom. The label's last baseline sits 4.75 above the arrow. Self-messages and notes keep their old row heights.

Failing-first (`tests/sequence.rs`, red at `3a843e3`): `adjacent_lifeline_gap_matches_plantuml_for_short_labels` saw 120.000 against 49.675. `consecutive_message_row_pitch_matches_plantuml` saw 47.641 against 28.949. `spanning_label_clears_the_lifeline_it_crosses` failed at HEAD. All three pass now.

Snapshot (`tools/svg_snapshot.sh`, 61 SVGs, HEAD against after): three SVGs changed and 58 are byte-identical. The changed ones are `sequence`, `sequence-extended` and `sequence-notes`. No reference fixture changed.

| Example | Canvas before | Canvas after | Surface | Bends | Crossings | Overlap | Label clarity | Own-route crossings | Length |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| sequence | 462.87 x 687.77 | 407.08 x 594.27 | 318347 to 241917 | 1 to 1 | 0 to 0 | 0 to 0 | 0 to 0 | 0 to 0 | 694.5 to 593.4 |
| sequence-extended | 439.52 x 653.77 | 421.59 x 578.97 | 287341 to 244087 | 3 to 3 | 0 to 0 | 0 to 0 | 0 to 0 | 0 to 0 | 847.2 to 811.3 |
| sequence-notes | 686.24 x 542.77 | 632.31 x 467.97 | 372469 to 295901 | 0 to 0 | 0 to 0 | 0 to 0 | 0 to 0 | 0 to 0 | 554.7 to 446.9 |

Label adjacency (mean, max distance to own route): `sequence` 24.0 to 1.8, `sequence-notes` 24.0 to 1.8, `sequence-extended` mean 24.0 to 6.2 with its max unchanged at 24.0 (`15. Normalize`, a self-message). Spacing ratchets (violating pairs) stay at 0 and clarity and own-route baselines are unchanged, so no ratchet was lowered. The label report and quality report differ from HEAD only in the three sequence rows.

Visual check (rsvg-convert, scratch): the three changed examples read as before. Labels sit on their arrows, lifelines do not cross labels in the changed examples, and the `alt [valid request]` label still sits on the `Web client` lifeline as it did before (known, outside this slice).

Remaining: the 70-unit left gutter (first lifeline at 55 plus half a box) and the 24-unit canvas margin are not PlantUML's 10-unit margin; footbox is still missing; self-messages keep their old row height; message labels stay 14 pt where PlantUML uses 13 pt, so wide labels are about 8% wider than PlantUML's.

## Graph rank gap and corridor (S3)

Status: rank gap done. Sibling gap not done: the narrower gap changed a retained label result, so it is kept at 40 (see below). Plan entry: [comparison analysis](comparison-analysis.md#4-top-10-by-user-impact-per-effort), decision 4, and S3 in section 5. Measured with the PlantUML 1.2026.10 jar as a development reference (input file argument, scratch output; jar SHA-256 `142e5069…c2739d4`), and with the release CLI at `5c8d859` (before) and this change (after).

Jar probe values are box to box, in SVG units. Ours is the same measure on the CLI output.

| Probe | Jar | Ours before | Ours after |
| --- | ---: | ---: | ---: |
| `Parent <\|-- Child`, rank gap | 36 | 60 | 36 |
| `Parent <\|-- Child : extends`, rank gap | 54 | 75.6 | 55.6 |
| three-class chain `A <\|-- B <\|-- C`, each rank | 36 | 60 | 36 |
| one parent, two children, rank gap | 36 | 72 | 44 |
| two children, horizontal gap (siblings) | 17.7 | 40 | 40 (unchanged) |
| one parent, two labelled children, rank gap | 54 | 103.3 | 83.3 |

Change: `CORRIDOR` 24 to 14, `TRACK` 12 to 8, `MIN_ROW_GAP` 50 to 36, all in `src/layout/graph_core.rs`. A gap is now corridor, tracks and corridor, so one unlabelled relation gives 14 + 8 + 14 = 36. The corridor is exactly one 14-unit diamond, so the first track starts where a diamond ends. `TRACK` stays above the 6-unit parallel-gap rule. The stub into a side midpoint shrinks to the corridor (`STUB` 14, unchanged in value). Family-independent: the constants are shared by class, object, component, state, use-case and C4 graph layouts.

Test: `two_class_rank_gap_matches_plantuml` in `tests/classes.rs` asserts 36 within 3. It was red at `5c8d859` (rank gap 60) and is green now.

Ratchets lowered to measured values: `usecases` bends 27 to 25 (`BEND_BASELINE`), `c4-container` overlap 63.64 to 53.64 (`OVERLAP_BASELINE`). No ratchet rose.

### Sibling gap: kept at 40

`COLUMN_GAP` 40 to 18 matches the jar's 17.7 and passes every ratchet, and the canvas shrinks further. It is not kept. In `state`, the `error` label sits in the gap between sibling states, and at 18 it leaves its own route (adjacency 0 to 4). That breaks the retained regression `label_touching_its_route_stays_touching` in `tests/crossing_routes.rs`, which pins touching labels from the label-clearance work. Per the slice rule, the larger gap is kept and the reason recorded. The sibling probe test was not committed, because it stays red at 40.

### Acceptance

- Crossings, overlap, bends, spacing (`SPACING_BASELINE`, all 0), own-route crossings and clarity: none rises in any of the 24 examples or 37 reference fixtures (`quality_report`, compared row by row).
- Label adjacency (report only): mean and max are identical to `5c8d859` for all 24 examples.
- Surface: no example or fixture grows. Examples and fixtures that changed are listed below; the rest are byte-identical.
- No route overlaps a node: the existing node-overlap and route tests pass.
- Length falls in every changed example.

Changed examples (`tools/svg_snapshot.sh` at both revisions; the 14 SVGs were regenerated with the release CLI from their `.puml` inputs and copied into `examples/diagrams/`):

| Example | Canvas before | Canvas after | Surface before | Surface after | Bends | Crossings | Overlap | Length before | Length after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| c4-component | 1251 x 945 | 1251 x 871 | 1181827 | 1089268 | 65 | 3 | 0.00 | 4893.5 | 4681.5 |
| c4-container | 1164 x 1384 | 1164 x 1256 | 1611706 | 1462675 | 49 | 6 | 63.64 to 53.64 | 6143.7 | 5721.7 |
| c4-context | 1287 x 834 | 1287 x 770 | 1072358 | 990017 | 14 | 0 | 0.00 | 3719.0 | 3517.0 |
| class-packages | 523 x 528 | 523 x 464 | 275971 | 242528 | 6 | 0 | 0.00 | 841.8 | 773.8 |
| class-routing | 259 x 1000 | 259 x 924 | 258931 | 239247 | 29 | 0 | 0.00 | 3046.6 | 2726.6 |
| classes | 210 x 496 | 210 x 452 | 104404 | 95150 | 0 | 0 | 0.00 | 135.6 | 91.6 |
| component-packages | 478 x 640 | 478 x 556 | 306273 | 266100 | 6 | 0 | 0.00 | 702.1 | 614.1 |
| components | 375 x 508 | 375 x 460 | 190789 | 172776 | 17 | 1 | 0.00 | 1858.6 | 1670.6 |
| cyclic-classes | 234 x 663 | 234 x 615 | 154930 | 143713 | 19 | 0 | 0.00 | 1863.0 | 1711.0 |
| endpoint-labels | 436 x 551 | 436 x 539 | 240014 | 234783 | 11 | 2 | 0.00 | 2277.9 | 2229.9 |
| objects | 251 x 654 | 251 x 650 | 164077 | 163073 | 11 | 0 | 0.00 | 1120.4 | 1112.4 |
| state | 272 x 649 | 272 x 581 | 176459 | 157979 | 15 | 0 | 0.00 | 1446.0 | 1270.0 |
| usecase-boundary | 656 x 492 | 656 x 430 | 322675 | 282017 | 10 | 4 | 0.00 | 1452.7 | 1336.7 |
| usecases | 377 x 752 | 377 x 652 | 283088 | 245437 | 27 to 25 | 0 | 0.00 | 1402.2 | 1202.2 |

Bends change only in `usecases` (27 to 25). Crossings change in no example, and overlap only in `c4-container`. Spacing violations are 0 before and after. Reference fixtures: 37 SVGs changed, all smaller; `c4-boundary-endpoints` overlap falls 24 to 14 and `component-aliases` bends fall 8 to 6.

Median canvas area against the PlantUML canvas sizes in [comparison analysis](comparison-analysis.md#1-method), over 15 graph examples: 1.83 to 1.71 (mean 2.00 to 1.84). `classes-extended` is unchanged at 1.80, because its 114.9 rank gap is set by endpoint-label stacks (`DECORATION_DEPTH` plus stacked label heights), not by the corridor. That is open.

Visual check (rsvg-convert, scratch, before and after for all 14 changed examples): the diagrams are tighter with the same routes, and no new route crosses a node or a label in the views checked. Full-size inspection covered `state`, `classes`, `c4-container`, `endpoint-labels` and `usecases`; the other nine were checked at contact-sheet scale. The `submit [valid] / begin` label in `state` is still crossed by the `retry` route, as before. The `error` label still touches its own route, as pinned.

Remaining: sibling gap (18 against 40, see above); a labelled sibling pair (83 against 54); the endpoint-label stack that sets `classes-extended`'s rank gap; a two-child parent gap (44 against 36).
