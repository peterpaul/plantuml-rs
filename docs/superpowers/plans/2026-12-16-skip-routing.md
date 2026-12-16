# Skip-route crossing reduction plan

Date: 2026-12-16. Branch `native-renderer`, base HEAD `1c27342`.
Scope: reduce proper edge-edge crossings (scene-geometry metric, `tests/common/crossings.rs`) in graph families by redesigning how rank-skipping (`Shape::Skip`) routes are placed. Node order is out of scope unless a slice says so.

## Verified facts (code at HEAD)

- `src/layout/graph_core.rs` ~404-420: a skip edge pushes a labelled `Track` into gap `first` and an unlabelled `Track` into gap `second`. Downward: `first = a+1`, `second = b`; upward: `first = a`, `second = b+1`.
- `graph_core.rs` ~600+: skip routes are local (column at target x) when the column is clear of intermediate rows; otherwise they take an exterior lane from `graph_lanes::assign_lanes` on the preferred side. Left lanes shift placed nodes right, so lane count changes width.
- `src/layout/graph_lanes.rs` (105 lines): `assign_lanes` is greedy colouring over closed gap intervals; permutation of conflict-free lanes (0e94e3a) is already applied there.
- `graph_core.rs` ~1330-1375: `order_skip_tracks` sorts skip tracks in a gap by endpoint position (1c27342). It is a permutation of slots, not a crossing-cost search.
- `src/layout/graph_rank.rs`: `rank_rows` has no virtual nodes; crossings are counted only on adjacent-rank edges. Long edges are invisible to ordering.
- `tests/crossing_budget.rs`: `CROSSING_BASELINE` (class-routing 9, c4-container 7, endpoint-labels 8, c4-component 5, components 5, usecase-boundary 4, c4-context 2, cyclic-classes 2, objects 2, state 2) and `ZERO_BASELINE`. Ratchet fails on increase; zero entries must stay zero.
- `tests/crossing_routes.rs`, `tests/crossings.rs`: metric and fixture tests already exist; new fixtures go there.
- Prior attempt (recorded): virtual-node ordering alone raised c4-component 5 to 7.

## Design decision

Chosen: **(b) crossing-aware lane and track permutation**, computed from the already-planned skip geometry, with a single pure cost function shared by lane and track ordering.

1. Add `pub(crate) fn skip_crossings(routes: &[SkipRoute]) -> usize` in a new focused module `src/layout/graph_skip_cost.rs`. `SkipRoute` holds (lane or track index, side, column x, first gap y-band, last gap y-band, horizontal extent). It counts proper crossings between the vertical columns of one route and the horizontal legs of another, using integer gap/lane indices (no floats) so it is deterministic.
2. In `graph_lanes.rs`, after colouring, search lane order per side: exhaustive for up to 6 lanes on a side (720 permutations), otherwise bounded adjacent-transposition descent (max 64 passes). Only reorders lane indices; lane count, interval sets and conflict-freedom are unchanged, so widths do not change.
3. In `order_skip_tracks`, use the same cost to pick the slot permutation within each gap when there are at most 6 skip tracks; otherwise keep the endpoint order from 1c27342 (default: no regression on large gaps).

Rejected alternatives:
- (a) Virtual nodes per spanned rank feeding node ordering: touches `rank_rows` output consumed by bounds, gaps and every family; high byte-identity churn across all examples; the recorded c4-component 5 to 7 regression shows ordering alone does not map to route geometry.
- (c) Visibility-graph or A* orthogonal rerouting: large new subsystem, high node-avoidance and label-clearance risk, not finishable in one slice.
- (d) Tuning CLEAR/reserve constants: no crossing mechanism; breaks label clearance tests.
- (e) Rank-level crossing minimisation on skip edges: same blind spot as (a).

## Default decisions for open questions

- Permutation cost: count only proper crossings between skip routes on the same side; adjacent-rank and adjacent-edge crossings stay as they are (they are reported, not targeted, unless a slice says otherwise).
- Ties: keep the existing order (identity permutation wins ties), so unchanged inputs stay byte-identical.
- Exact search bound: 6 lanes or tracks per group; larger groups keep current order.
- Ratchet: lower a recorded count only to the measured value; never raise.
- Byte identity: examples whose measured crossing count does not change must remain byte-identical. Examples that change must each be listed with the reason.
- Width: lane permutation must not change the layout width of any example (checked by bounds test).
- Stop rule: if slices S2-S3 measure zero total reduction, revert and commit nothing except the docs record (S4).

## Invariants (must hold after every slice)

1. Node avoidance: no route segment enters a node interior or touches a non-terminal node (existing geometry tests in `tests/`).
2. Label clearance as currently tested (`tests/` label tests, `CLEAR` constants untouched).
3. Orthogonal segments only: every route segment is horizontal or vertical.
4. Terminals on the correct boundary: from-side/to-side per `Shape` mapping unchanged.
5. Group disjointness: cluster/group frames do not overlap (`graph_groups` tests).
6. Budgets charged before insertion; no new unbounded loops; the permutation search is bounded (720 permutations or 64 passes).
7. Iterative traversal only; no recursion added to route planning.
8. Deterministic order: identical input gives identical SVG; no `HashMap`/`HashSet` iteration in output or in cost search; use `Vec` indices and `total_cmp` where floats appear.
9. Finite coordinates and checked scene bounds unchanged.
10. Public API and typestate pipeline unchanged; `src/domain/` holds no SVG code; new cost module lives in `src/layout/`.
11. Library builds without CLI dependencies; no new dependencies.

## Slices

Each slice ends with: focused tests green, full gate (section below) for the slice if it changes `src/`, one commit only if measured improvement (commits are not made by this plan unless the user asks).

### S0 - Baseline capture (no src edits)
- Scope: record per-example crossing count and the list of crossing route pairs, with skip-route flags, into the scratchpad. Record `git rev-parse HEAD`, dirty state, `tools/svg_snapshot.sh` output hashes.
- Files: scratchpad only.
- Byte identity: none changed.
- Done when: a table of 10 nonzero examples with pair lists exists to compare against later.

### S1 - Failing-first cost fixtures
- Scope: add a pure cost test fixture: two skip routes in one gap on the same side in the wrong nesting order must report 1 crossing and the permuted order must report 0. Add an end-to-end fixture in `tests/crossing_routes.rs`: a 3-node graph with two rank-skipping edges sharing an exterior lane where the current order crosses (use an edge list found in S0); assert the metric count equals 0 and that node envelopes stay disjoint.
- Files: `tests/crossing_routes.rs` (new test), `src/layout/graph_skip_cost.rs` (new file, `#[cfg(test)]` module only; function stubbed to return the wrong value is NOT allowed: stub `unimplemented!` is not acceptable either, so define the function signature with the correct algorithm in S2 and keep S1's unit fixture against it, which fails on HEAD because the lane order is not yet permuted).
- Preferred order: write the end-to-end test first (fails on HEAD with count > 0); write unit fixtures in S2 alongside the function.
- Byte identity: none (tests only).
- Failing-first: the end-to-end test must fail on HEAD with the measured count printed. If it passes on HEAD, pick another fixture from S0; do not weaken it.

### S2 - Lane permutation by crossing cost
- Scope: add `graph_skip_cost.rs` with `skip_crossings` and unit tests (crossing and non-crossing orders, deterministic tie). Wire the exhaustive/descent lane-order search into `graph_lanes.rs` after `assign_lanes`.
- Files: `src/layout/graph_skip_cost.rs` (new), `src/layout/mod.rs` (module declaration), `src/layout/graph_lanes.rs`, `src/layout/graph_core.rs` (call site and route-geometry handoff only), `tests/crossing_routes.rs`.
- Byte identity: expected changes only in examples whose lane order changes (class-routing, and any of c4-container, c4-component, components, usecase-boundary, endpoint-labels, cyclic-classes, objects, state with lanes). Each changed example must show a crossing decrease in the ratchet measurement; any example with changed SVG and unchanged count must be justified in the commit notes or reverted. Examples with no skip lanes must stay byte-identical (`tools/svg_snapshot.sh`).
- Ratchet: lower `CROSSING_BASELINE` entries to measured values in `tests/crossing_budget.rs` for changed examples only.
- Visual check: regenerate changed examples, rasterize with native resvg (temporary project outside repo), inspect that routes still avoid nodes and labels.
- Done when: S1 test passes; total nonzero crossings decrease; no zero-baseline example gains crossings.

### S3 - Track permutation within gaps
- Scope: extend `order_skip_tracks` to choose the slot permutation by `skip_crossings` when a gap has at most 6 skip tracks; otherwise keep the 1c27342 order.
- Files: `src/layout/graph_core.rs` (function `order_skip_tracks` and its unit tests), `src/layout/graph_skip_cost.rs`, `tests/crossing_routes.rs`.
- Byte identity: only examples with gaps holding 2 or more skip tracks whose best permutation differs; justify per example.
- Failing-first: add a unit test in `graph_core.rs` tests where endpoint order puts two tracks in a crossing order that the cost search must reverse. It must fail before the change.
- Ratchet: lower only measured values.
- Stop condition: if S3 reduces nothing beyond S2 on any example, revert S3 source edits and keep only its test as a documented negative result (no commit of the unused code).

### S4 - Stop gate and documentation
- Scope: if S2+S3 measured no net reduction, revert all src/ changes (`git checkout -- src tests`) and record the negative result. Otherwise document the new design.
- Files: `docs/graph-families.md` (section "Edge crossing metric and ratchet": add a Slice E entry with before/after counts, changed examples, and remaining crossings and cause), `docs/compatibility.md` only if a visible layout behavior claim changes.
- Byte identity: none.
- Visual check: rasterize class-routing, components, c4-container before and after; note result in the doc entry.

### S5 - Remaining-crossing audit (optional, separate session)
- Scope: list the remaining nonzero crossings after S4 by cause (adjacent-edge tracks, lane-band routes, label routes). Output a recommendation only; no code.
- Files: scratchpad or a docs section in `docs/graph-families.md`.

## Invariant tests to keep running

- Node avoidance and orthogonality: existing geometry tests in `tests/` (graph family geometry suite) and the 40-node/90-edge stress graph.
- Label clearance: existing label-clearance tests; `CLEAR` untouched.
- Group disjointness: `graph_groups` tests.
- Deterministic repeated output: run the same example twice and compare SVG bytes.
- Crossing metric unit tests: `tests/crossings.rs`.
- Ratchet: `tests/crossing_budget.rs` (must not increase; zero entries stay zero).

## Final gate (AGENTS.md, from repository root, run after the last slice that changes src/)

```sh
cargo fmt --check
cargo test --all-features
cargo test --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --manifest-path tests/consumer/Cargo.toml
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --features cli
git diff --check
```

Use `--offline` when dependencies are cached. Environment failures are reported separately from product failures. Also run `tools/svg_snapshot.sh` and attach the list of changed SVGs to the report.

## Visual check procedure (S2, S3, S4)

- Regenerate examples through the maintained example command documented in `docs/` (do not hand-edit SVG).
- Rasterize with native resvg in a temporary project outside the repository, using the bundled font.
- Inspect: routes avoid node boxes, labels are not overdrawn, arrowheads sit on the correct boundary, and no route leaves its lane band.

## Blocking uncertainties

- The exact `SkipRoute` geometry handoff from `graph_core.rs` to the cost module is not yet read in full; S2 must read `graph_core.rs` lines ~420-600 before coding. Default: pass integer (lane, gap-low, gap-high, column-index) tuples, not floats.
- Whether left-lane width shifts change when lanes are permuted is assumed not to change (lane count fixed); S2 verifies by bounds test. If it changes, S2 limits permutation to right-side lanes.
