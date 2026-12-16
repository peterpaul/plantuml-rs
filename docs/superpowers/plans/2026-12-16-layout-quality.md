# Layout quality implementation plan

Date: 2026-12-16. Branch `native-renderer`, base HEAD `4cfada6`.
Decision: [layout quality priorities](../../layout-quality.md) (binding). Routes stay orthogonal; quality is lexicographic: hard constraints (not scored) > crossings > bends > surface > aspect ratio > total route length. No metric is improved at the cost of a higher one. Curved routes remain a future idea and are not part of this plan.

This plan does not authorize pushing, merging or releasing. Each slice is sized for one session of a medium-effort implementer. Read `AGENTS.md` first.

## Verified facts at `4cfada6`

- `tests/common/crossings.rs`: `edge_routes(scene)` extracts routes (polylines with at least three points, or two-point lines ending at the next arrowhead tip; closed frames and chevrons are excluded; database-cylinder outlines are included). `count_crossings`, `overlap_length`, `example_crossings`, `example_overlap`, and a private `example_metric(name, f)` that runs the pipeline up to `layout` with `DenyIncludes` and `BundledFont`.
- `tests/crossing_budget.rs`: `CROSSING_BASELINE` (c4-container 5, endpoint-labels 8, c4-component 3, components 1, usecase-boundary 4), `ZERO_BASELINE` (19 names), `OVERLAP_BASELINE` (activity-fork 16.35), and a coverage test over the 24 `examples/diagrams/*.puml`.
- `src/domain/scene.rs`: `Scene::bounds()` starts at `(0, 0)` with minimum 40 x 40 and grows to `max(primitive right/bottom + 24)`. `src/adapters/svg.rs` writes the SVG size from it, so it is the canvas the user sees.
- `src/layout/graph_skip_cost.rs`: `Cost = (overlaps, crossings)`, `varying_cost` sums over segment pairs with a branch-and-bound cut, `best_order` enumerates at most `MAX_TRACKS` (6) slots, identity wins ties. `graph_core.rs::refine_skip_tracks` runs it per gap (at most `MAX_MIXED_TRACKS` = 5 mixed tracks) under `TRACK_SEARCH_BUDGET` = 4,000,000 segment pairs.
- `graph_core.rs` ~587-636: a blocked skip route takes an exterior lane on the side given by `position[from] + position[to] <= 1.0` (left), switched only when the preferred side holds an interleaving interval and the other does not. ~727-760: `assign_lanes` per side; left lanes shift every node by `LANE * left_lanes + 20`; right lanes sit at `left_start + max_width + 20 + LANE * k`. `LANE` = 14.
- `graph_core.rs` ~811-849: top/bottom ports are spread at `(k + 1) / (count + 1)` of the side, sorted by the x the route heads toward; nodes narrower than `MIN_PORTED_WIDTH` (36) or with `AttachmentPolicy::Cardinal` meet the side midpoint (cardinal ones through a `STUB` = 14 jog). An adjacent or local skip route is `(px, y0) (px, t1) (qx, t1) (qx, y1)`, then `simplify` drops repeated and collinear points, so it is straight exactly when `px == qx`.
- Track order is bend-neutral and surface-neutral: a reorder moves track y strictly inside its gap and keeps total gap height (`place_gap_tracks`), so no point becomes collinear or coincident with another. Track order changes route length only where a route runs down to a track and back up (self loops return up into the bottom side).
- The slowest lib test is the debug stress test `ungrouped_layout_is_unchanged` (`src/layout/graph_groups.rs`), about 20 s.

## 1. Metric definitions

All test-side metrics live in a new `tests/common/quality.rs` (registered in `tests/common/mod.rs`), operate on `edge_routes(scene)` or `Scene::bounds()`, are summed over the scenes of a diagram unless stated, and iterate over indices only.

| Metric | Definition | Lives in |
| --- | --- | --- |
| Crossings | Existing `count_crossings`: proper interior crossings between segments of different routes. | test helper (exists); runtime `varying_cost` |
| Overlap | Existing `overlap_length`: positive-length collinear overlap between different routes, except segments both ending in a terminal shared by both routes. | test helper (exists); runtime `varying_cost` |
| Bends | Per route: first drop every point within `EPS` (1e-6) of its predecessor (zero-length segments vanish). Then for each interior point compare the direction of the incoming and outgoing segment (unit vectors): same direction (dot > 1 - EPS) adds 0; exact reversal (dot < -1 + EPS) adds 2 (a zero-width U-turn is two right angles); any other change adds 1 (a 90-degree corner in orthogonal routes; a non-axis direction change, which graph routes never produce, also counts 1). Routes with fewer than three distinct points have 0. A self loop `(exit) (column, exit y) (column, track) (port, track) (port, side)` has 3 bends. Cardinal stubs count like any segment. Arrowheads and chevrons are not routes, so they add nothing; cylinder outlines are routes and add a constant per example. Scene value: sum over routes. | `tests/common/quality.rs` (`route_bends`, `count_bends`); runtime: port alignment rule (L1) |
| Surface | `Scene::bounds().width * height` (the SVG canvas, including the origin at 0 and the 24-unit right/bottom margin; it covers nodes, routes, labels, frames, notes, titles and legends because every primitive grows it). Margin is included on purpose: it is what the output shows, and it is a constant offset, so comparisons are unaffected. Diagram value: sum over scenes. | `tests/common/quality.rs` (`scene_surface`); runtime: lane side (L2) via lane count proxy |
| Aspect | `height / width` of `Scene::bounds()` of the first scene, plus the scene count. Report only; no ratchet, no target. | `tests/common/quality.rs` (`scene_aspect`); no runtime use |
| Length | Per route: sum of Euclidean segment lengths (equal to Manhattan length for orthogonal routes). Diagram value: sum over routes and scenes. | `tests/common/quality.rs` (`route_length`, `total_length`); runtime: track-order tie-break (L3) as integer `round(length * 64)` |

Helpers to add: `pub struct Quality { crossings: usize, overlap: f64, bends: usize, surface: f64, aspect: f64, length: f64, scenes: usize }`, `quality(scenes: &[Scene]) -> Quality`, `example_quality(name) -> Quality`, `fixture_quality(rel_path) -> Option<Quality>` (repo-relative `.puml`; `None` when any pipeline stage returns an error). Make `example_metric` in `crossings.rs` `pub` and generalize it to a path so both helpers share it; do not change its behavior.

## 2. Which metrics drive layout

| Metric | Runtime role | Where |
| --- | --- | --- |
| Overlap, crossings | Existing primary cost of the track-order search and lane side switch. Unchanged. | `graph_skip_cost.rs`, `graph_core.rs` |
| Bends | Drives one new rule: aligning the two ports of a single-attachment straight-able route (L1). Not added to the track cost, because track order cannot change bends (verified fact). | `graph_core.rs` port assignment |
| Surface | Tie-break of the lane side when neither side has an interleaving conflict, via exact lane-count growth (L2). | `graph_core.rs` lane side loop |
| Aspect | Never drives layout. Measurement and report only. | tests only |
| Length | Third component of the track-order cost, after overlaps and crossings (L3). | `graph_skip_cost.rs` |

Everything else (node order, rank assignment, gap heights, label placement) is out of scope.

## 3. Slices

Common rules for every slice that changes `src/`:
- Failing-first: write the named test, run it on the slice's base commit, record the failing output (value printed in the assertion message) in the commit message body. If it passes on the base, change the fixture to one that fails; never weaken the assertion.
- Before/after capture: run `cargo test --test layout_quality quality_report -- --nocapture` (after L0b) on base and after the change, save both outputs in the scratchpad, `diff` them. Run `tools/svg_snapshot.sh` with a release CLI built at base and after (`cargo build --release --features cli`, binary `target/release/plantuml-rs`, out dirs in the scratchpad), `diff` the manifests, and list every changed SVG.
- Acceptance (lexicographic): for every example and every reference fixture in the report, crossings and overlap must not increase; then bends must not increase; for L2 and L3 surface must not increase; for L3 length must not increase in any example except where a higher metric dropped. Any example whose SVG changes must show a strict improvement in the slice's target metric or a documented reason.
- Ratchets: lower `CROSSING_BASELINE`, `OVERLAP_BASELINE` and `BEND_BASELINE` values only to the measured value of improved examples; never raise; move examples that reach zero crossings to `ZERO_BASELINE`.
- Visual check: rasterize every changed example SVG with native `rsvg-convert` or resvg from a temporary project outside the repository (development tool, not a dependency), inspect: routes clear of nodes, labels unobstructed, arrowheads on the correct border, no merged edges.
- Docs: append one paragraph per landed slice to the "Results" section of `docs/layout-quality.md` (before/after numbers, changed examples, remaining issues). Update `docs/graph-families.md` only when the crossing ratchet values change. Update `docs/compatibility.md` only if a user-visible behavior claim changes (none expected).
- Commit: one commit per landed slice (tests + src + docs + ratchet), Conventional Commits subject, trailer below. Regenerated example SVGs are committed only in L5.
- Stop rule (every slice): if the failing-first fixture cannot be produced within the session, or any higher-priority metric regresses on any example or reference fixture and one narrowing of the rule (given per slice) does not fix it, revert `src/` and the new test (`git checkout -- src tests`), record the negative result in `docs/layout-quality.md`, and commit only that doc paragraph.

### L0a - Metric helpers and definition tests (tests only)

- Goal: implement section 1 in `tests/common/quality.rs` with unit tests proving each definition.
- Files: `tests/common/quality.rs` (new), `tests/common/mod.rs` (`pub mod quality;`), `tests/common/crossings.rs` (make `example_metric` path-based and `pub`, keep `example_crossings` and `example_overlap` signatures), `tests/layout_quality.rs` (new).
- Tests (in `tests/layout_quality.rs`), each on hand-built points or a tiny inline source:
  - `straight_route_has_no_bends`: two-point and three-collinear-point routes give 0.
  - `l_and_z_routes_count_each_corner`: an L gives 1, a Z (4 points) gives 2.
  - `zero_length_segments_add_no_bends`: repeated points inside an L still give 1.
  - `reversal_counts_two_bends`: `(0,0) (0,10) (0,5)` gives 2.
  - `self_loop_route_has_three_bends`: the 5-point loop shape gives 3; plus an inline class source `A --> A` whose scene route measures 3.
  - `route_length_sums_segments`: an L of 30 + 40 gives 70; a zero-length segment adds 0.
  - `surface_and_aspect_use_scene_canvas`: for an inline two-class source, `scene_surface == bounds.width * bounds.height` and `scene_aspect == height / width`, both finite and positive.
- Failing-first: not applicable (new measurement code); the tests must fail if a helper returns a constant (check by temporarily stubbing once).
- Byte identity: no `src/` change; snapshot not required.
- Ratchet: none yet. Docs: none yet. Visual check: none.

### L0b - Baselines, bend ratchet and report (tests and docs only)

- Goal: record per-example baselines for all five measurable metrics; ratchet bends.
- Files: `tests/layout_quality.rs`, `docs/layout-quality.md`.
- Tests:
  - `quality_report`: computes `example_quality` for all 24 examples (sorted by name) and `fixture_quality` for every `tests/reference/**/*.puml` (sorted path order, walked iteratively with a `Vec` stack, `None` printed as `error`), prints one fixed-format row per input (`name crossings overlap(2 dp) bends surface(0 dp) aspect(3 dp) length(1 dp) scenes`). Asserts only that every example row exists and every value is finite.
  - `examples_do_not_gain_bends`: `BEND_BASELINE: &[(&str, usize)]` holds all 24 examples at the measured value; measured must be `<=` recorded.
  - `every_example_has_a_bend_baseline`: names in `BEND_BASELINE` equal the sorted `.puml` stems.
- Ratchet: bends recorded at the exact measured values ("lowered to baseline"). No ratchet for surface, aspect or length; their values go only in the docs table.
- Docs: add to `docs/layout-quality.md` an empty "Results" section (slices append to it), a "Metric definitions" section (section 1 table, condensed) and a "Baselines at `<commit>`" table with all 24 examples and the five metrics plus overlap; state that surface and length are tracked by the report and slice acceptance, not by a ratchet, and aspect is never ratcheted.
- Byte identity: no `src/` change. Stop rule: none (measurement always lands).

### L1 - Bends: align ports of single-attachment routes

- Goal: remove the two bends of an adjacent or local skip route whose nodes overlap horizontally but whose ports differ. This is the only existing runtime decision that sets bends; the track and lane searches are bend-neutral (verified fact), so a bends term in their cost would change nothing.
- Rule (in `graph_core.rs`, directly after the spread-port loop over `attachments`, before group border slots): for edge `i` with no border and no corridor, shape `Adjacent`, or `Skip` with `lanes[i] == None`: if the from-slot and to-slot each hold exactly one attachment, neither end node is `Cardinal` and both are at least `MIN_PORTED_WIDTH` wide, let `lo = max(ax0, bx0) + PORT_MARGIN`, `hi = min(ax1, bx1) - PORT_MARGIN` with new `const PORT_MARGIN: f64 = 12.0` (keeps the port and a 9-unit arrowhead off node corners); when `lo <= hi`, set both ports to `clamp((px + qx) / 2, lo, hi)`. A local skip column at the target port stays inside the target's x range, which the blocked check already cleared.
- Files: `src/layout/graph_core.rs`, `tests/crossing_routes.rs` (fixture), `tests/layout_quality.rs` (ratchet), `docs/layout-quality.md`.
- Failing-first test: `overlapping_nodes_get_a_straight_route` in `tests/crossing_routes.rs`: class source with a wide top row `class AlphaWideName` and `class B`, bottom row `class C` and `class D` via `AlphaWideName --> C` and `B --> D`; assert the `AlphaWideName --> C` route has 0 bends, every route passes `assert_route`, labels pass `assert_labels_disjoint_and_clear`, crossings and overlap are 0. Must fail on HEAD with 2 bends (adjust names or widths until it does).
- Unit test in `graph_core.rs` tests: `aligned_ports_stay_inside_both_nodes`: random stress graph via `test_support::stress_graph`, every route still passes `assert_core_guarantees`.
- Byte identity: changes expected only in examples with such routes; all others byte-identical.
- Ratchet: lower `BEND_BASELINE` for improved examples. Crossings and overlap may not rise anywhere.
- Narrowing if a crossing rises: restrict the rule to `Adjacent` routes. Then apply the stop rule.

### L2 - Surface: lane side by lane-count growth

- Goal: when a blocked skip route has no interleaving conflict on either side, put it on the side whose lane count does not grow, so the canvas does not widen for a lane that could be shared.
- Rule (in the lane side loop, `graph_core.rs` ~620-634): keep the existing conflict switch first. Only when neither side conflicts, compute `growth(s)` = width added by inserting the interval on side `s`: lane count of a side is the maximum overlap depth of its closed intervals (greedy `assign_lanes` is optimal on interval graphs, so this is exact); left growth is `LANE` per extra lane plus 20 when the left side goes from 0 to 1 lanes; right growth is `LANE` per extra lane. Take the non-preferred side only when its growth is strictly smaller; ties keep the preferred side (byte identity for unchanged inputs). Skip the evaluation (keep preferred) when a side holds more than `SURFACE_SIDE_LIMIT = 256` intervals, so the cost stays bounded. Bends do not change with the side (same lane route shape).
- Files: `src/layout/graph_core.rs`, optional pure helper `lane_count_with(intervals, extra) -> usize` with unit tests in `src/layout/graph_lanes.rs`, `tests/crossing_routes.rs`, `docs/layout-quality.md`.
- Tests:
  - Unit `lane_count_with_counts_closed_overlap_depth` in `graph_lanes.rs`: `[(1,2),(3,4)] + (5,6)` gives 1; `[(1,3)] + (3,5)` gives 2; empty + one gives 1.
  - Failing-first `disjoint_lane_routes_share_one_side` in `tests/crossing_routes.rs`: a graph with two blocked skip routes whose gap intervals are disjoint and whose preferred sides differ (one starting left of centre, one right). On HEAD it has one left and one right lane; assert after the change that scene width is smaller than the HEAD value printed in the failing message, crossings and overlap are 0, bends unchanged, and `assert_route` holds for all routes. If no such fixture can be built in the session, apply the stop rule.
- Byte identity: only examples with blocked skip routes on both sides may change; each must show lower surface and no higher crossings, overlap or bends.
- Narrowing if a crossing or bend rises: only switch when the route's interval is disjoint from every interval on the other side (pure lane reuse). Then apply the stop rule.

### L3 - Length: third track-order tie-break

- Goal: among track orders with equal `(overlaps, crossings)`, prefer the shortest modelled routes (in practice self loops whose track sits closer to their node).
- Change: `Cost` becomes `(usize, usize, u64)`; `varying_cost` adds `sum over varying segments of round(length * 64)` once (not per pair), computed before the pair loop so the branch-and-bound cut stays valid (all components only grow). Identity still wins ties; `best_order`, `MAX_TRACKS`, `MAX_MIXED_TRACKS` and `TRACK_SEARCH_BUDGET` unchanged. Track order is bend- and surface-neutral, so no higher priority can be traded.
- Files: `src/layout/graph_skip_cost.rs` (cost, doc comment, unit tests), `src/layout/graph_core.rs` (call site only if the type needs it), `tests/crossing_routes.rs`, `docs/layout-quality.md`.
- Tests:
  - Unit `equal_crossings_prefer_shorter_routes` in `graph_skip_cost.rs`: a self-loop `TrackPath` and a skip `TrackPath` sharing a gap with no crossing in either order; the order with the loop track nearer the node costs less in the third component and `best_order` picks it.
  - Unit `length_never_outranks_crossings`: two orders where the shorter one crosses once; the crossing-free order wins.
  - Failing-first `self_loop_track_takes_the_short_slot` in `tests/crossing_routes.rs`: source with `A --> C : skip`, `B --> B : self`, `A --> B`, `B --> C` plus one more route in the loop's gap chosen so the HEAD order puts the loop track lower; assert total length is below the HEAD value printed in the failing message and crossings stay 0.
- Byte identity: only examples where a tie between orders is broken differently.
- Timing: `cargo test --lib` total and `ungrouped_layout_is_unchanged` must stay within about 25 s on the development machine; record both numbers.
- Narrowing: none (the change cannot trade a higher priority). Stop rule if the fixture cannot fail on HEAD.

### L4 - Aspect ratio: report only

- Goal: keep aspect in the report and docs table; no runtime change.
- Decision: no configurable preference is added. Justification for not adding one: no current layout decision can change aspect without first being decided by surface (lane side is the only shape-affecting choice and L2 assigns it by surface); PlantUML has no matching option to stay compatible with; a new `Options` field is a public API change requiring documented exhaustive-match impact. Revisit only when a layout decision exists whose candidates tie on crossings, bends and surface but differ in shape.
- Files: `docs/layout-quality.md` (state the decision and the revisit trigger).
- Tests: none beyond `quality_report`. Byte identity: no change. Commit: docs only (may be folded into the L5 commit).

### L5 - Cross-check, regenerate examples, record results

- Goal: verify the whole set after L1-L3 and publish the results.
- Steps:
  1. Build the release CLI at `4cfada6` (worktree in the scratchpad) and at the final commit; run `tools/svg_snapshot.sh` for both into empty scratch dirs; `diff` manifests; run the snapshot twice on the final binary and confirm identical manifests.
  2. Run `quality_report` at `4cfada6` (copy of the L0 test file is fine) and at the final commit; confirm acceptance per section 3 for all 24 examples and all reference fixtures.
  3. For each example whose SVG differs from the committed `examples/diagrams/<name>.svg`, copy the snapshot output from `svg/examples/diagrams/<name>/` over it; leave every unchanged example untouched. Do not hand-edit SVG.
  4. Rasterize every changed example and inspect as in the common visual check.
  5. Update `docs/layout-quality.md`: final table (baseline vs final for every metric), changed examples with the reason, remaining limitations; update the crossing table in `docs/graph-families.md` only if crossing values changed.
  6. Run the final gate; commit as `docs: regenerate examples and record layout quality results`.
- Stop rule: if any check fails, fix in the slice that caused it (new commit with that slice's rules) before regenerating.

## 4. Invariants (hold after every slice)

1. Node avoidance: no segment enters a node interior; nonterminal segments clear every node envelope (`assert_route`, `assert_core_guarantees`, stress graphs).
2. Label clearance: labels disjoint, 4 units from nodes, not covering decorations (`assert_labels_disjoint_and_clear`); `CLEAR` and `TRACK` unchanged.
3. Terminals on the correct borders: from/to sides per `Shape` unchanged; ports stay on the node side (L1 keeps them inside both x ranges with `PORT_MARGIN`).
4. Orthogonal segments only.
5. Group disjointness and border routing unchanged (border routes are excluded from L1-L3).
6. No overlap: `overlap_length` 0 everywhere except the recorded `activity-fork` value.
7. Budgets charged before insertion; scene limits and checked bounds unchanged; every new search is bounded (`SURFACE_SIDE_LIMIT`, existing `TRACK_SEARCH_BUDGET`).
8. Iterative traversal only; no recursion added (reference fixture walk uses an explicit stack).
9. Deterministic output: identical input and options give byte-identical SVG (two snapshot runs agree); floats compared with `total_cmp` or quantized to integers; ties keep the existing choice.
10. No `HashMap`/`HashSet` iteration in output or in any cost; use `Vec` indices.
11. Lib tests (`cargo test --lib`, debug) finish within about 25 s; the stress test is the reference.
12. Public API, typestate pipeline, library-only build and dependency set unchanged; layout code stays in `src/layout/`.

## 5. Final gate and commits

Run from the repository root after every slice that changes `src/`, and in L5 (add `--offline` when dependencies are cached):

```sh
cargo fmt --check
cargo test --all-features
cargo test --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --manifest-path tests/consumer/Cargo.toml
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --features cli
git diff --check
```

Tests-and-docs-only slices (L0a, L0b, L4) run `cargo fmt --check`, the touched test targets, `cargo clippy --all-targets --all-features -- -D warnings` and `git diff --check`. Report environment failures separately from product failures.

Every commit message ends with exactly this trailer line:

```text
Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>
```

## 6. Default decisions

- Metric home: test helpers in `tests/common/quality.rs`; runtime code only where a metric drives a decision (L1-L3).
- Surface includes the 24-unit margin and is summed over scenes; aspect uses the first scene only and is never ratcheted.
- Bends: reversal counts 2, zero-length segments are dropped, non-axis direction changes count 1; cylinder outlines stay in (constant per example).
- Ratchets: crossings and overlap (existing) and bends (new, all 24 examples at measured values). Surface and length are guarded by slice acceptance against the report, not by a ratchet. Aspect has neither.
- Reference fixtures are measured in the report and must not regress, but get no ratchet table.
- Track and lane searches get no bends term (provably neutral); bends drive only L1.
- Length quantum: 1/64 unit, `u64`. Tie rule everywhere: keep the current choice.
- `PORT_MARGIN` = 12, `SURFACE_SIDE_LIMIT` = 256, existing search bounds unchanged.
- No aspect preference option (L4 justification); curved routes stay a future idea.
- Slice order is L0a, L0b, L1, L2, L3, L4, L5; a slice that hits its stop rule does not block later slices.
- A slice whose fixture improves but changes no example still lands (the fixture is the proof); record "no example changed".
- Example SVGs are regenerated only in L5; L1-L3 commits contain no example SVG changes.

## Blocking uncertainties

None. The L1 and L2 fixtures may need adjustment to fail on HEAD; their stop rules cover the case where none can be built.
