# Label clearance implementation plan

Date: 2026-12-17. Branch `native-renderer`, base HEAD `855847e`. Read `AGENTS.md` first.
Binding decisions: [layout quality priorities](../../layout-quality.md) and the user's label rule: a label may move only along its own route, never off it; the route-side fix is preferred; clarity ranks above adjacency; adjacency must not grow for a label that already touches its own route. This plan does not authorize pushing, merging or releasing. One commit per slice. `stash@{0}` (`label-owners S4 red test`) is not touched by any slice.

## 1. Diagnosis at `855847e`

Scratch dump (a throwaway crate in the session scratchpad, path dependency on the repository, `#[path]` include of `tests/common/crossings.rs`, owner rules of `tests/common/labels.rs`; not committed). For each label it printed the label rectangle, its own route, every touching segment of another route, and clear positions along its own route (same rules as the metric, 2 units margin to other routes, 4 to nodes, disjoint from labels, own route not through the interior).

Placement today (`src/layout/graph_core.rs`): an edge label is `x = left + 6`, `y = t1 + CLEAR`, `left = min(px, lane or qx)` (line ~1057; group-end routes the same at ~1239). The label hangs below its labelled track inside a band reserved in the gap, and extends to the right of the route's left vertical. Endpoint labels sit in their stacked row at `port x + 6` (~1069, ~1259). The band keeps other horizontal tracks out, but not vertical runs. `label_rect` from L6 does not exist at HEAD (L6 was reverted); S2 creates the shared function.

Current clarity violations: 17 labels (the 8 examples, plus `c4-component`). The `CLARITY_BASELINE` still records `state 2` and `usecases 1`. Measured values are 1 and 0, and they were not lowered after `563cb65`/`4407746`.

Every intruder is a **port column of a sibling edge on the same node side** as the label's own route end: the first or last vertical of another edge leaving or entering the same node. In no case is it a lane, a horizontal track, or a moved column. The label is wider than the horizontal run of its own route, so it reaches the sibling's port column.

| Example | Label (kind) | Own run (x) / width | Intruder (sibling port column) | Mechanism | Clear position along own route |
| --- | --- | --- | --- | --- | --- |
| c4-component | `Signs in [JSON/HTTPS]` (edge) | 131-568 / 81 | Edge 8, x 175 | long run, label anchored left | slide right in band, x 177.7, adj 4 |
| c4-container | `Uses [HTTPS]` (edge) | 112-522 / 46 | Edge 8, x 146.7 | same | slide in band, x 98.9, adj 4 |
| c4-container | `Corresponds` (edge) | 78-87 / 87 | Edge 8, x 146.7 | short run | slide left in band, x 0.1, adj 0 (far) |
| c4-container | `Reads/writes [SQL]` (edge) | 522-537 / 86 | Edge 3, x 567.5 | short run | only beside own vertical, adj 6 |
| c4-context | `Gets account information from` (edge) | 706-755 / 205 | Edge 2, x 835.4 | short run | slide left in band, x 550.7, adj 0 |
| class-routing | `dispatch` (edge) | 132-149 / 52 | Edge 3, x 180 | short run | only beside own vertical, adj 6 |
| class-routing | `first` (edge) | 122-125 / 23 | Edge 9, x 141.8 | jog | slide left in band, x 102.6, adj 0 |
| class-routing | `second` (edge, adj 0) | 142-149 / 45 | Edge 3, x 173.5 | own target vertical also crosses it | none at adj 0 |
| class-routing | `many` (endpoint) | port 132.7 | Edge 6, x 165.3 | endpoint label right of port | mirror left of port, same row |
| cyclic-classes | `many` (endpoint) | port 99.3 | Edges 1, 3 | same | mirror left of port, same row |
| cyclic-classes | `requests` (edge) | 132-133 / 54 | Edge 5, x 148.3 | jog | only beside own vertical, adj 6 |
| endpoint-labels | `many many many many` (endpoint, edge 0) | port 172.3 / 149 | Edges 1-4 | five ports about 16 apart | mirror left of port, same row |
| endpoint-labels | `many many many many` (endpoint, edge 1) | port 188.7 / 149 | Edges 2-4 | same | none |
| endpoint-labels | `zero or more items` (endpoint) | port 221.3 / 117 | Edges 3, 4 | same | only far (move above 150) |
| endpoint-labels | `loop` (endpoint, self loop) | port 205 | Edge 2 | same | only beside own vertical, adj 6 |
| endpoint-labels | `itself` (edge, self loop) | 205-270 / 29 | Edges 2, 4 | label anchored left | slide right in band, x 240.2, adj 4 |
| state | `submit [valid] / begin` (edge) | 114-154 / 128 | Edge 3, x 185.8 | short run | none |

Own-route crossings (the metric does not count these: clarity skips the own route). `objects` `contains`: its own target vertical at x 164.3 runs through the label (run 113-164, width 52), so the sweep's "`1..*` route" is its own edge. `usecases` `include`: its own vertical at x 210.8 runs through it. `class-routing` `second` has the same defect. Both `contains` and `include` have a clear slide in band at adjacency 0: `contains` x 112.8, `include` x 166.9.

## 2. Options, ranked

L6 failed because it changed track order. Track order only decides whether a sibling's port drop passes through the label band, so it reached a few labels and moved other drops into labels that had been clear (`returns` in endpoint-labels). It is also blind to the dominant mechanism: a label wider than its own run.

1. **(d) with (a) and (b): placement-time clearance along the own route. Recommended.** Run one pass after all routes are final, before extents are computed. For each label in edge order, keep the current rectangle if it is clear. Otherwise choose, from candidates on its own route, the clear rectangle nearest to the current one, using the shared `label_rect`/obstacle test. Routes, tracks, ports and gap heights stay unchanged, so crossings, overlap, bends, spacing and length cannot change. Expected result: 11 labels cleared without leaving the band (S3: 6 edge-label slides and 2 own-crossing fixes; S4: 3 endpoint mirrors). S5 can clear up to 4 more (`dispatch`, `requests`, `Reads/writes`, `loop`). 3 remain: `submit`, `many` edge 1, `zero or more items`. Why L6 failed does not apply: other routes are never moved, so no other label can gain a clash.
2. **(a) alone, a slide within the reserved band.** This is S3 of option 1: 6 clarity labels plus `contains` and `include`. It is the lowest-risk part, since x moves only and y stays in its own band.
3. **(b) alone, the other side of the route.** Useful only for endpoint labels (a mirror left of the port in the same row: `many` ×3). Above-track placement for edge labels leaves the band and collides with the band of the previous track, except in 2 cases. Included in option 1 as S4.
4. **(c) route column shift for vertical intruders.** The intruders are port columns, which come from the even port spread of the node side. Moving them changes the port spread, then crossings, spacing and bends in every diagram with fan-out. It cannot fit 117 to 149 wide labels between ports 16 apart (endpoint-labels). L6's lesson applies: moving routes creates new clashes elsewhere. Rejected as a first step. It is kept as the route-side follow-up if the user insists on a route-side fix (see section 5).

## 3. Slices

Common rules: failing-first test before the change, recorded red. A test that does not compile at base counts as red. Snapshot = `tools/svg_snapshot.sh <release cli> <empty scratch dir>` (61 SVGs); compare `manifest.sha256` with the previous slice. Measurement: `cargo test --test layout_quality quality_report -- --nocapture`, `label_adjacency_report`, `spacing_report`, saved per slice in the scratchpad. Do not regenerate `examples/diagrams/*.svg` before S7.

**Acceptance for every `src/` slice (S3 to S5), against the previous slice, all 24 examples and 37 fixtures:**

- Clarity: no label gains a clarity hit. A label that reaches clarity 0 is accepted even if its adjacency rises (clarity wins), within the slice's adjacency bound.
- Crossings, overlap, bends and spacing (pairs and value) are identical everywhere: routes must be byte-identical. Check with a scratch diff of every route polyline from `route_indices` for all 61 inputs. Any route difference stops the slice.
- Adjacency: every label at adjacency 0 stays at 0 (per label, not only mean and max). Per example, the mean and max over labels that were at 0 do not rise. Other labels obey the slice bound.
- Length recorded (expected identical). Surface does not rise: candidates must lie inside the pre-pass extents.
- `assert_core_guarantees` holds (labels disjoint, 4 units from nodes). Deterministic: two snapshots identical.
- Changed SVGs only in the files the slice predicts. Rasterize each changed SVG (rsvg-convert, scratchpad) and inspect it.

**Stop rule (every `src/` slice):** one narrowing is allowed (named per slice). If it still fails, revert `src/` and the slice's tests (`git checkout -- src tests`), record the negative result in `docs/layout-quality.md` Results (next free `L` number), and commit docs only. A red test is never committed.

### S1 - Measure own-route crossings, align ratchets (tests and docs only)

- `tests/common/labels.rs`: add `own_cross: usize` to `LabelRecord`. It counts own route segments that enter the open interior of the label rectangle; touching the border does not count. Add `own_cross` to `LabelReport` and to the summary. Document it in the module doc.
- Tests (`tests/layout_quality.rs`), red at base because they do not compile: `owned_label_counts_own_route_through_it` (hand-built: own vertical through the label, `own_cross` 1, adjacency 0, clarity 0) and `own_route_touching_border_is_not_a_cross` (expects 0).
- New ratchet `OWN_CROSS_BASELINE` (per example, measured; expected `objects 1`, `usecases 1`, `class-routing 1`, others measured) and `every_example_has_an_own_cross_baseline`.
- Lower `CLARITY_BASELINE` to measured values only: `state 2 to 1`, `usecases 1 to 0`. Re-measure first, and change nothing that is not measured.
- Docs: `docs/layout-quality.md`: add an `own cross` row to the metric table, and a new section `## Label clearance` with subsection `### Diagnosis` (the table of section 1, measured values).
- Gate: `cargo fmt --check`, `cargo test --test layout_quality`, clippy, `git diff --check`. No snapshot needed (no `src/`).
- Commit: `test: count own routes through their labels and align clarity ratchet`.

### S2 - Shared label rectangle and obstacle test (refactor, byte-identical)

- `src/layout/graph_core.rs`: extract `fn edge_label_rect(left: f64, t1: f64, size) -> Bounds` and `fn endpoint_label_rect(..)`. Use them at all four placement sites (~1057, ~1069, ~1239, ~1259). New crate-private module `src/layout/graph_label_clear.rs` with `fn label_hits(rect, own_edge, routes, nodes, labels) -> Hits { other: usize, own_cross: bool, node: bool, label: bool }`. It uses the same closed-set rules as the test metric, with a `CLEAR` margin for nodes and disjointness for labels.
- Failing-first unit tests (red: the functions do not exist): `label_rect_matches_placed_label` (every edge of `stress_graph` and the class-routing geometry: the rect equals `EdgeGeometry.label`), `label_hits_counts_touching_route` and `label_hits_ignores_own_border_touch`.
- Acceptance: snapshot byte-identical to base (61 SVGs). Full gate.
- Stop rule: any SVG difference means the extraction changed semantics. Fix the extraction; there is no narrowing.
- Commit: `refactor: share label rectangles and the label obstacle test`.

### S3 - Slide edge labels within their band

- Rule: after all `EdgeGeometry` are built (in `layout_core`, before extents, in the unflipped frame, so directed layouts are covered), for each edge label in edge index order:
  - If `label_hits` is clear (no other route, no own interior cross), keep it.
  - Otherwise compute the free x-intervals for the label's band `[y, y + h]` from the other edges' segments, own segments other than the labelled run, nodes (plus `CLEAR`) and already placed labels. Candidate x values must keep `[x, x + w]` overlapping the labelled run (the run the current rect hangs from; for self loops the bottom run). Take the free x nearest the current x; ties go to the smaller x.
  - Accept the candidate only if it is inside the pre-pass extents, and if the label was at adjacency 0, it stays at 0. Otherwise keep the current rectangle.
- Bound: work is charged to a new `LABEL_CLEARANCE_BUDGET` (segment-label checks, 1,000,000). When it is exhausted, the remaining labels keep their rectangles. Iterative only, no `HashMap`.
- Failing-first (`tests/crossing_routes.rs`, new tests):
  - `edge_label_slides_off_sibling_port_column`: c4-context `Gets account information from` has clarity 0 and the same y as before.
  - `long_run_label_slides_along_its_run`: c4-component `Signs in [JSON/HTTPS]` clarity 0, adjacency at most 4.0.
  - `label_is_not_crossed_by_its_own_route`: objects `contains` and usecases `include` have own_cross 0 and adjacency 0.
  - `label_touching_its_route_stays_touching`: every label at adjacency 0 at S2 is still at 0 (all examples).
- Expected changes (labels): c4-component `Signs in`, c4-container `Uses [HTTPS]` and `Corresponds`, c4-context `Gets account...`, class-routing `first`, endpoint-labels `itself`, objects `contains`, usecases `include`. The SVGs change only in those 6 examples, plus any fixture with the same mechanism (record which).
- Narrowing (one): candidates must keep at least `min(w, run)` overlap with the run, instead of any overlap.
- Ratchets: lower `CLARITY_BASELINE` and `OWN_CROSS_BASELINE` to measured values only.
- Commit: `feat: slide edge labels along their run off other routes`.

### S4 - Mirror endpoint labels across their port

- Rule: an endpoint label that is not clear tries its mirror in the same row: `x = port - 6 - w` (the mirror of `port + 6`). `Side::Right` ends (label right of the node) are not mirrored. Same acceptance tests and budget as S3. The node adjacency of an endpoint label must not rise above `ADJACENCY_LIMIT` (24) unless it was already above.
- Failing-first: `endpoint_label_mirrors_off_sibling_ports`: class-routing `many`, cyclic-classes `many` and endpoint-labels `many many many many` (edge 0) have clarity 0, with the same y.
- Expected changes: class-routing, cyclic-classes, endpoint-labels.
- Narrowing: mirror only when the mirrored rect does not cross the port column of any sibling.
- Commit: `feat: mirror endpoint labels off sibling port columns`.

### S5 - Beside the own vertical (out of band, bounded adjacency; optional)

- Rule: a label that is still not clear may sit beside a vertical of its own route (`x = vx + 6` or `vx - 6 - w`). It is first placed at the y of its band, then at the nearest free y along that vertical. Accept only if adjacency is at most 6.0 (2 units above the band position), the label was not at adjacency 0, and every S3 check holds (routes, nodes plus `CLEAR`, labels, extents).
- Failing-first: `short_run_label_moves_beside_its_vertical`: class-routing `dispatch` and cyclic-classes `requests` have clarity 0 and adjacency at most 6.0.
- Expected: `dispatch`, `requests`, `Reads/writes [SQL]`, possibly `loop`. `second` stays (adjacency 0 rule). `submit`, `many` (edge 1) and `zero or more items` stay and are recorded as remaining.
- Narrowing: y must stay at the band's y (no slide along the vertical).
- Commit: `feat: place short-run labels beside their own vertical`.

### S6 - Docs and ratchet check

- `docs/layout-quality.md`: in `## Label clearance`, add `### Placement pass` (rule, budget, why not track order), `### Results` (before and after per example: clarity labels and pairs, own_cross, adjacency mean and max, changed label names, surface and length unchanged, changed SVG count), and `### Remaining` (labels that stay, with their mechanism). Add a Results paragraph (next `L` number). Update the clarity row of the priority list if needed. `docs/graph-families.md`: one paragraph on the placement pass. `docs/compatibility.md` only if user-visible label behavior is described there.
- Check that every ratchet equals a fresh measurement.
- Commit: `docs: record label clearance results`.

### S7 - Regenerate examples (end only)

Follow L5 of `2026-12-16-layout-quality.md`: snapshot base `855847e` and HEAD, copy only changed example outputs over `examples/diagrams/<name>.svg` (never hand-edit), rasterize and inspect each, and record the list. Full gate. Commit: `docs: regenerate examples after label clearance`.

## 4. Invariants (after every slice)

1. Routes, ports, tracks and gap heights are byte-identical to base in S1 to S5. Only label rectangles move.
2. Labels: pairwise disjoint and at least `CLEAR` from nodes; a label stays on its own route (band of its labelled run, its port row, or beside its own vertical within 6 units).
3. Deterministic: edge index order, nearest candidate, ties to the smaller x then y; no hash iteration; float comparisons with `total_cmp`.
4. Budgets: `LABEL_CLEARANCE_BUDGET` is charged before the work; `TRACK_SEARCH_BUDGET`, `MAX_TRACKS` and `MAX_MIXED_TRACKS` are unchanged.
5. Public API, `Primitive`, adapters and typestate are unchanged. No new `Options` field.

## 5. Default decisions

- Recommended option: placement-time clearance along the own route (section 2, item 1). The user prefers a route-side fix, but the diagnosis shows that every intruder is a sibling port column. Moving those columns is what failed in L6 and L2. A route-side retry (L6 with the decision "reject any order that adds a clash to any label") is not planned. It is kept as a follow-up only if the user asks, and it runs after S5 on the remaining labels.
- "Along its own route" means: hanging in the band of its own labelled run (overlapping the run in x), in its own endpoint row beside its own port, or beside its own vertical within 6 units. Never detached.
- A label at adjacency 0 stays at 0, even when a move would clear an own-route crossing (`second` stays).
- Own-route crossings are measured and ratcheted (`OWN_CROSS_BASELINE`), but they are a clarity-tier defect only for reporting; they do not enter `CLARITY_BASELINE`.
- Surface must not rise: candidates stay inside the pre-pass extents.
- The parked stash (`label-owners S4 red test`) stays parked. Its `error` fixture is measured in S3 for the record only.
- A slice that stops does not block later independent slices. S7 depends on at least one landed `src/` slice.

## 6. Final gate and trailer

After S2 to S5 and S7, from the repository root (add `--offline` when dependencies are cached):

```sh
cargo fmt --check
cargo test --all-features
cargo test --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --manifest-path tests/consumer/Cargo.toml
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --features cli
git diff --check
```

S1 and S6 (tests or docs only) run `cargo fmt --check`, the touched test targets, clippy and `git diff --check`. Report environment failures separately. Every commit message ends with exactly:

```text
Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>
```

## Blocking uncertainties

- User preference: the recommended fix is label-side (along the own route), not route-side. Confirm before S3. If the user requires route-side, S3 to S5 are replaced by an L6 retry with the "no label gains a clash" decision, and expected coverage drops to the L6 table (about 5 labels).
- Layout label `Bounds` come from `label_size`. The scratch dump used scene text bounds. S2's `label_rect_matches_placed_label` and the S3 measurements fix the actual numbers; section 1 values are expectations, not ratchet values.
