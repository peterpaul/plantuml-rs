# Label owners implementation plan

Date: 2026-12-16. Branch `native-renderer`, base HEAD `b49454e`. Read `AGENTS.md` first.
Decision: [layout quality priorities](../../layout-quality.md) (binding), with the user's label decision: priority is hard correctness > crossings and clarity > adjacency > bends > surface > aspect (report only) > length. Labels may overlap routes only as measured by clarity; the label's own entity must stay adjacent. This plan does not authorize pushing, merging or releasing. One commit per slice; slices are sized for one medium-effort session.

## Verified facts at `b49454e`

- `src/domain/scene.rs`: `Primitive` is a public enum (`Text { position, text, style, metrics }` has no owner). `Scene` has private fields; `Scene::new`, `push`, `line`, `rect`, `node` are `pub(crate)`; readers use `primitives()`, `bounds()`, `presentation()`. `push` checks finiteness, dimension and the primitive limit before inserting. `lib.rs` re-exports `domain::scene::*`.
- `src/adapters/svg.rs` matches every `Primitive` variant and writes only geometry/style/text; it does not see anything outside `Primitive`.
- Ownership is known in layout and lost at the scene: `graph_core::EdgeGeometry` (per input edge index) carries `points`, `label`, `from_label`, `to_label`; families draw them in loops over their model lists (`graph.rs` 109-143, `state.rs` 168-190, `component.rs` ~141, `object.rs` ~108, `usecase.rs` ~121-132, `c4.rs`, `activity.rs` ~339-360, `sequence.rs` ~350-490, `tree.rs` ~97-117, `graph_notes.rs::draw`). Titles are drawn by `text::draw(.., title, ..)` first in each family.
- `graph_core.rs` 1057-1068 places an edge label at `x = left + 6`, `y = t1 + CLEAR` with `left = qx` for a self loop, else `min(px, lane x or qx)`. Endpoint labels (1069-1088) depend on gap y and `label_offsets`, not on track order.
- `graph_skip_cost.rs`: `Cost = (overlaps, crossings, length)`; `varying_cost` uses a branch-and-bound cut that is valid because every component only grows. `refine_skip_tracks` (`graph_core.rs` 1465) skips every gap without a skip track and charges `TRACK_SEARCH_BUDGET` (4,000,000 pairs).
- `tests/common/labels.rs::label_report(prims)` guesses owners by nearest route centre (wrong for `dispatch` in class-routing, which touches `warm` while its own route is about 4 units away), and classifies titles/containers geometrically.
- Uncommitted in `tests/crossing_routes.rs`: `route_through_a_label_is_shifted_off_it` (red), `label_touching_its_route_stays_touching_it` (green only because of the wrong owner guess), helpers `rendered_labels`, `clarity_violations`, fixtures `LABEL_THROUGH_ROUTE`, `CLASS_ROUTING`, and `use common::labels::{LabelRecord, label_report}`.
- Earlier rejected attempts are scratch patches only (`label-route-shift-candidate.patch`, `adjacency-tier-variant-touch-any-above-clarity.patch`); they reconstructed the label rectangle separately from `graph_core.rs` 1057 and judged adjacency with the guessed owner. Do not apply them; S4 is a fresh implementation.

## 1. Design

### 1.1 Representation

Owners are a side table of `Scene`, parallel to `primitives`, not a field of `Primitive`. `Primitive` keeps its exact shape, so no existing constructor or match changes and the SVG adapter cannot see owners.

```rust
/// What a scene primitive belongs to. Analysis metadata only: never serialised.
/// Indexes are positions in the family's semantic model list for that kind (source order),
/// stable for identical input and options. `#[non_exhaustive]`: match with a `_` arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Owner {
    Title,
    Legend,
    Node(usize),              // node box, its texts, separators, glyphs, lifelines
    Group(usize),             // package, boundary, composite state, swimlane, fragment frame and header
    Note(usize),              // note box, text and its connector
    Edge(usize),              // route polyline and its arrowhead/diamond/chevron
    EdgeLabel(usize),         // main label of edge i
    EndpointLabel { edge: usize, end: EdgeEnd, node: Option<usize> }, // cardinality/role text
}
/// End of an edge. Exhaustive (two variants).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EdgeEnd { Source, Target }
```

`node` is `Some(n)` when that end attaches to `Owner::Node(n)`, `None` for a group or border end. Index spaces per family: graph families (class, state, component, object, use case, C4) use the model's node, relation/transition, package/boundary/composite and note lists; activity uses its node, flow, swimlane and note lists; sequence uses participant index for `Node` and the event index for `Edge`, `EdgeLabel`, `Note` and `Group` (fragments, dividers, refs, delays); tree families use node index for `Node` and the child node index for the `Edge` connecting it to its parent.

`Scene` gains `owners: Vec<Option<Owner>>` and `current: Option<Owner>`:

- `pub(crate) fn with_owner<T>(&mut self, owner: Owner, f: impl FnOnce(&mut Self) -> Result<T, Diagnostic>) -> Result<T, Diagnostic>`: saves `current`, sets it, runs `f`, restores the saved value on both `Ok` and `Err`. Nesting is allowed; the innermost owner wins.
- `push` appends `self.current` to `owners` only after every existing check passed and the primitive was inserted (same budget order; `owners.len() == primitives.len()` always).
- Public readers: `pub fn owners(&self) -> &[Option<Owner>]` (same length as `primitives()`), `pub fn owner(&self, index: usize) -> Option<Owner>` (`None` when unowned or out of range).

### 1.2 Public API change and exhaustive-match impact

Additive only: new public enums `Owner` (`#[non_exhaustive]`, downstream matches need `_`) and `EdgeEnd` (exhaustive; adding a variant later is breaking), two new `Scene` methods. `Primitive`, `Scene` constructors, adapters, ports and the typestate pipeline are unchanged. `Scene`'s `Debug` output gains the two fields (not a stability contract). Rustdoc on each new item states this; `docs/compatibility.md` gets one sentence in the API/embedding paragraph (S1). `tests/consumer` must still compile unchanged.

### 1.3 SVG impact

None. `SvgGenerator` reads only `primitives()`. Every slice except S4 must keep `tools/svg_snapshot.sh` byte-identical (61 SVGs, examples and reference fixtures). Owner metadata is never written to SVG (no `data-*` attributes, ids or comments): it would change every example and has no user benefit yet.

### 1.4 How layout sets owners (S2)

Wrap the existing draw code; do not reorder primitives or change coordinates.

| Drawn thing | Owner |
| --- | --- |
| Title text | `Title` |
| Node box, header, members, stereotypes, actor figure and name, participant header/lifeline/destroy glyph | `Node(i)` |
| Package/boundary/composite frame and header, swimlane header and divider, sequence fragment/divider/ref/delay | `Group(k)` |
| Note box, text, dashed connector | `Note(k)` |
| Edge route polyline, arrowhead, diamond, chevron | `Edge(i)` |
| Main edge/message label (every line of it) | `EdgeLabel(i)` |
| `from_cardinality` / `to_cardinality` (and family equivalents) | `EndpointLabel { edge: i, end: Source/Target, node: Some(from/to) or None }` |
| C4 legend | `Legend` |

Primitives not listed may stay `None`; every `Text` and every route found by `tests/common/crossings.rs::edge_routes` must be owned.

## 2. Slices

Common rules: failing-first test before the change (a test that does not compile against the base counts as red; record it). Commit subject in Conventional Commits; message ends with the trailer in section 6. Snapshot = `tools/svg_snapshot.sh <release cli> <empty scratch dir>`; compare `manifest.sha256` with the base slice's snapshot. Do not stage `tests/crossing_routes.rs` before S4 (section 4).

### S0 - Park the red test (no commit)

1. `git diff tests/crossing_routes.rs > <scratchpad>/red-test.patch` (backup), then `git stash push -m "label-owners S4 red test" -- tests/crossing_routes.rs`. `git status --short` must be clean.
2. Build the release CLI at `b49454e` and take snapshot `snap-base`; run `cargo test --test layout_quality label_adjacency_report -- --nocapture > <scratchpad>/labels-base.txt`.

### S1 - Scene owner model (no layout change)

- Files: `src/domain/scene.rs`, `docs/compatibility.md` (one sentence), unit tests in `src/domain/scene.rs` and `src/adapters/svg.rs`.
- Failing-first tests:
  - `scene.rs::owners_parallel_primitives`: push 3 primitives (one inside `with_owner(Owner::Edge(2), ..)`); assert `owners() == [None, Some(Edge(2)), None]` and `owner(9) == None`.
  - `scene.rs::with_owner_restores_on_error`: closure returns `Err`; next push is `None`; nested `with_owner` innermost wins and the outer owner is restored.
  - `scene.rs::rejected_push_records_no_owner`: push beyond `limits.primitives` inside `with_owner`; assert `owners().len() == primitives().len()`.
  - `svg.rs::owners_do_not_change_svg`: two scenes with identical primitives, one owned, one not; generated bytes equal.
- Acceptance: snapshot identical to `snap-base`; consumer check passes; full gate.
- Stop rule: if any existing test or consumer needs editing to compile, the design leaked into `Primitive`; revert and fix the design, do not patch callers.
- Commit: `feat: record primitive owners in the scene`.

### S2 - Layout sets owners for every label kind

- Files: `src/layout/{graph.rs,state.rs,component.rs,object.rs,usecase.rs,c4.rs,activity.rs,sequence.rs,tree.rs,graph_notes.rs}` (wrap draw blocks in `scene.with_owner`); new `tests/scene_owners.rs`.
- Failing-first tests (`tests/scene_owners.rs`, pipeline to `layout` with `DenyIncludes` and `BundledFont`, iterate every `examples/diagrams/*.puml` and every `tests/reference/**/*.puml` that lays out):
  - `every_text_has_an_owner`: no `Primitive::Text` has `None`; failure lists file and text.
  - `every_edge_route_is_owned_by_an_edge_or_note`: each polyline route (by primitive index, see S3 helper `route_indices`, added here) is `Edge(_)` or `Note(_)`.
  - `class_routing_labels_name_their_relation` (geometry + semantics): in class-routing, text `dispatch` is `EdgeLabel(0)` (`Gateway --> Service`), the `Edge(0)` polyline starts on Gateway's border and ends on Service's border; `records` is `EdgeLabel(5)`; `"1"` is `EndpointLabel { edge: 5, end: Source, node: Some(Repository index) }`, `many` is `EdgeEnd::Target` with `node: Some(Audit index)`; `Class routing stress` is `Title`.
  - `node_and_group_texts_are_owned_by_them`: class-packages package header is `Group(_)`; usecase actor `Customer` is `Node(_)`; sequence participant header is `Node(_)`; a note text is `Note(_)`.
  - `owners_are_deterministic`: two layouts of class-routing and c4-container give equal `owners()`.
- Acceptance: snapshot identical to `snap-base` (owners only); full gate.
- Stop rule: if a family needs a coordinate or order change to attach owners, stop that family, leave it `None`, mark the test with a named exclusion list in the test (not `#[ignore]`) and record it.
- Docs: `docs/graph-families.md` one paragraph: owners exist and how indexes are defined.
- Commit: `feat: set scene owners for nodes, routes and labels`.

### S3 - Label metric uses scene owners (re-baseline)

- Files: `tests/common/labels.rs`, `tests/common/crossings.rs` (add `pub fn route_indices(prims) -> Vec<(usize, Vec<Point>)>`; `polyline_routes` becomes its `.map(|(_, r)| r)`, behaviour identical), `tests/layout_quality.rs`, `docs/layout-quality.md`.
- New `owned_label_report(prims: &[Primitive], owners: &[Option<Owner>]) -> LabelReport` and `scene_label_report(scene: &Scene)`. Keep the heuristic `label_report(prims)` unchanged until S4 (the parked test uses it).
- Rules: titles = texts owned by `Title`; containers = texts owned by `Node`, `Group`, `Note`, `Legend`; labels = all texts with one `EdgeLabel(i)` or one `EndpointLabel{..}` owner, unioned into one rectangle per owner, ordered by first primitive index; text with `None` counts `unowned` (must be 0 for examples). Edge-label adjacency = distance to the nearest `Polyline` owned by `Edge(i)`. Endpoint adjacency = distance to the union of non-text primitives owned by `Node(n)`; with `node: None`, distance to the route terminal at that end. Clarity = number of routes from `route_indices` whose owner is not `Edge(i)` at distance 0 (unowned routes count as other). `ties` is always 0 and is dropped from new tables.
- Failing-first tests (`tests/layout_quality.rs`):
  - `owned_label_uses_its_owner_not_the_nearest_route`: hand-built prims: label touching route B, owned by `Edge(A)` 4 units away; assert adjacency 4, clarity 1 (heuristic gives 0, 0).
  - `owned_multi_line_label_is_one_label`, `owned_endpoint_label_measures_to_its_node`, `unowned_text_is_counted_unowned`.
  - `dispatch_true_owner_adjacency` (class-routing): `dispatch` adjacency > 0 and clarity >= 1 (measures the real defect).
  - `examples_do_not_gain_clarity_violations`: new ratchet `CLARITY_BASELINE` (every example, measured value) and `every_example_has_a_clarity_baseline`.
- Switch `label_adjacency_report` and `label_adjacency_sanity` to the owner rules; update `multi_line_label_is_one_label`, `two_point_chevron_edge_is_a_route` only if their hand-built inputs need owners (keep their assertions).
- Acceptance: no `src/` change; snapshot not needed. Record in `docs/layout-quality.md` a new section `Label adjacency baseline (owners)`: full table, a list of changed rows versus the corrected table with the reason (owner instead of guess; actor/participant/C4 names are now containers), and per-label true-owner adjacency and clarity for class-routing `dispatch`, `first`, `second` and for every label of the parked `LABEL_THROUGH_ROUTE` fixture (measure it with a temporary scratch test, not committed). Update the priority list in that file to the user's order (crossings and clarity at 2, adjacency at 3, bends 4, surface 5, aspect 6 report only, length 7) and add clarity (ratchet) and adjacency (report) rows to the metric table.
- Stop rule: if any example has `unowned > 0`, fix S2 first (new commit under S2 rules).
- Commit: `test: measure label adjacency and clarity from scene owners`.

### S4 - Clarity and adjacency in the track cost (retry, true owners)

- Start: `git stash pop` (the parked change); confirm `route_through_a_label_is_shifted_off_it` is red.
- Test edits in `tests/crossing_routes.rs` (keep test names and fixtures verbatim): `rendered_labels` uses `scene_label_report(scene)`; rewrite `label_touching_its_route_stays_touching_it` to the S3-recorded true-owner values: every listed label whose S3 adjacency is 0 must stay 0; a label with S3 adjacency > 0 (expected: `dispatch`) must not exceed its S3 value, and its clarity must not rise. Update its comment to the true facts. Add `label_rect_in_cost_matches_placed_label` as a unit test in `graph_core.rs` (see below). Then delete the heuristic `label_report` if unused.
- Runtime, `src/layout/graph_core.rs` and `src/layout/graph_skip_cost.rs`:
  1. Extract `fn edge_label_rect(path: &TrackPath, t1: f64, size: (f64, f64)) -> Bounds` (self loop: `left = end.0`; else `min(start.0, lane.unwrap_or(end.0))`) and use it both at line ~1057 and in the cost, so placement and cost cannot diverge. Unit test asserts identity for every edge of the stress graph and class-routing geometry.
  2. `Cost` becomes `(overlaps, crossings, clarity, adjacency, length)`; `clarity` = number of (label of route r, route s != r) pairs where a segment of s touches the closed label rect (moving labels against varying+fixed segments, fixed labels against varying segments); `adjacency` = sum over moving labels of quantised (`LENGTH_QUANTUM`) distance from the label rect to its own route's segments. Partial costs start these at 0, so the branch-and-bound cut stays valid; add `varying_cost_bound_is_a_lower_bound` unit test.
  3. Hard rule: an order in which a moving label that touches its own route (distance 0) in the current order stops touching it is rejected. The identity order is never rejected.
  4. Gaps without a skip track are searched only when their current order has clarity > 0 (keeps other output identical); same `MAX_MIXED_TRACKS`, same `TRACK_SEARCH_BUDGET`, label work counted in the charge.
  5. Endpoint labels and group-border routes are not modelled (record as remaining).
- Failing-first: `route_through_a_label_is_shifted_off_it` (red at S3 head), plus `graph_skip_cost.rs::clarity_breaks_crossing_ties` and `touching_label_is_not_moved_off` on hand-built segments.
- Acceptance (against S3 head, `quality_report`, `label_adjacency_report` and snapshot): no crossing, overlap, bend or surface increase in any example or reference fixture; `CLARITY_BASELINE` lowered only where improved, no example or fixture gains a clarity violation; every label with adjacency 0 at S3 stays 0; no edge label's adjacency rises above `ADJACENCY_LIMIT` (24) unless it was already above; length may rise only in examples whose clarity improved; lib tests within 25 s; two snapshot runs identical. Visual check of every changed SVG (rsvg-convert, scratchpad).
- Stop rule: on any acceptance failure, one narrowing is allowed (restrict step 4 to gaps whose clarity hit involves a moving label). If it still fails: revert `src/`, re-park the test edits (`git stash push -- tests/crossing_routes.rs`), record a negative result in `docs/layout-quality.md` (as L2), commit docs only. The red test is never committed red.
- Docs: `docs/layout-quality.md` results paragraph (before/after per changed example, label names, snapshot count); `docs/graph-families.md` slice paragraph on the track cost.
- Commit: `feat: keep route tracks off other edges' labels` (includes `tests/crossing_routes.rs`).

### S5 - Regenerate examples

Only if S4 landed and changed example SVGs. Follow L5 of `2026-12-16-layout-quality.md`: base `b49454e`, snapshot both, copy changed `svg/examples/diagrams/<name>/` outputs over `examples/diagrams/<name>.svg` (never hand-edit), rasterize and inspect each, record the final table in `docs/layout-quality.md`. Full gate. Commit: `docs: regenerate examples after label-aware track order`. If S4 stopped, skip S5 and say so in S6.

### S6 - Review

Opus reviewer, low effort, read-only: diff `b49454e..HEAD`; check section 3 invariants, the byte-identity claims (S1-S3 snapshots identical), public API docs, that no commit has a red test (`git rebase --exec` is not allowed; instead check out each slice commit in a scratch worktree and run `cargo test --all-features --offline`), and that recorded numbers match a fresh `quality_report` and `label_adjacency_report`. Findings go back to the slice that caused them as a new commit under that slice's rules.

## 3. Invariants (after every slice)

1. Node avoidance: no segment enters a node interior; nonterminal segments clear node envelopes (`assert_core_guarantees`, stress graphs).
2. Label clearance: labels disjoint and 4 units from nodes; `CLEAR`, `TRACK` unchanged; labels still ride their own first track.
3. Terminals on the correct borders; sides per `Shape` unchanged.
4. Orthogonal segments only; overlap 0 except the recorded `activity-fork` value.
5. Deterministic: identical input gives byte-identical SVG and identical `owners()`; ties keep the current order; floats quantised or compared with `total_cmp`.
6. No `HashMap`/`HashSet` iteration in output, owners or any cost; owner indexes come from model `Vec` positions.
7. Budgets: owners are recorded only after `push` accepted the primitive; `owners.len() == primitives.len()`; `TRACK_SEARCH_BUDGET`, `MAX_TRACKS`, `MAX_MIXED_TRACKS` unchanged and every new search is charged to them.
8. Iterative traversal only; no recursion added.
9. Public API: `Primitive`, adapter and typestate signatures unchanged; additions limited to section 1.2; library-only build and dependencies unchanged; owner metadata never in SVG.

## 4. The uncommitted red test

- `route_through_a_label_is_shifted_off_it` and its companion stay out of every commit before S4: parked by `git stash` in S0 (backup patch in the scratchpad), so S1-S3 gates run on a clean tree.
- S4 pops it, switches it to scene owners, and commits it in the same commit that makes it green. If S4 stops, it is re-parked, never committed red, and the stash is reported to the user.
- Never `git stash drop` it; never `git checkout` the file without the backup.

## 5. Default decisions

- Side table on `Scene`, not a `Primitive` field (API stability, SVG blind by construction).
- `Owner` is `#[non_exhaustive]`; `EdgeEnd` is exhaustive; indexes are per-kind model positions, sequence events by event index.
- Only `Text` and edge routes must be owned; other primitives may be `None`.
- One label per owner (union of its texts), replacing the geometric grouping rule for owned scenes.
- Clarity is ratcheted from S3 (`CLARITY_BASELINE`); adjacency is report-only plus the S4 rule that touching labels stay touching.
- Within priority 2, crossings come before clarity (lexicographic); a clarity fix never adds a crossing.
- Track cost models edge labels only; endpoint labels and group-border routes are out of scope.
- Gaps without skip tracks are searched only when their current order has a clarity hit.
- No new `Options` field and no SVG metadata.
- A slice that stops does not block later independent slices, but S5 depends on S4.

## 6. Final gate and trailer

After every slice that changes `src/` and in S5 (add `--offline` when dependencies are cached):

```sh
cargo fmt --check
cargo test --all-features
cargo test --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --manifest-path tests/consumer/Cargo.toml
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --features cli
git diff --check
```

S3 (tests and docs only) runs `cargo fmt --check`, the touched test targets, clippy and `git diff --check`. Report environment failures separately. Every commit message ends with exactly:

```text
Co-Authored-By: Claude Haiku 5.5 <noreply@anthropic.com>
```

## Blocking uncertainties

None. Expected values for `label_touching_its_route_stays_touching_it` are taken from the S3 measurement, not assumed here; if S3 shows `first` or `second` do not touch their true route, only labels measured at 0 are asserted to stay at 0.
