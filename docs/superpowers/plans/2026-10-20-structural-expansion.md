# Structural Expansion Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Improve readability of existing structural graphs and add bounded object/use-case support.

**Architecture:** Retain the shared measured graph core and dedicated family models/renderers. Preserve reviewed endpoint-label reservations while changing temporary ranking orientation and exterior lane allocation without changing semantic edge directions. New frontends reuse existing stage and adapter contracts.

**Tech Stack:** Existing Rust library/CLI, scene primitives and font measurement; existing Python/Java development harnesses. No new runtime dependency.

**Spec:** [Structural layout improvements, objects, and use cases](../specs/2026-10-20-structural-expansion-design.md). Its grammar, alias rules, numeric clearances, exclusions, and evidence requirements are normative.

Status: unexecuted handoff plan, rebased onto reviewed revision `cd3653cfe9920661f9888189c1379aba2449ac09`. The authoring session is documentation only. Execution should use available workflows; absent named skills or agent tools do not require installing them. One implementation context is sufficient, with a final independent read-only review where available.

## Global Constraints

- Rendering remains entirely native Rust, with no external process/service fallback and no new runtime dependencies.
- Preserve the existing typestate transitions and adapter signatures. Add `Diagram::Object` and `Diagram::UseCase` as documented pre-1.0 public enum extensions; do not encode either family as classes, components, or sequences.
- Preserve edition 2024, MSRV 1.91, unsafe-code prohibition, optional CLI, default library-only dependency graph, font license, and current resource-limit defaults.
- Preserve source/include provenance, early cumulative budget charging, deterministic ordering, single-pass label decoding, XML escaping, and checked finite scene bounds.
- Use the existing presentation and measurement ports. No rich text, shaping/fallback, theme cascade, arbitrary CSS, or new output format is included.
- Java and Graphviz are development reference/benchmark tools only. Record the actual reference version/hash and distinguish it from the documented language target.
- Existing positive grammar and semantic regressions remain supported. Expected graph coordinates may change; correctness tests must not depend on historical SVG coordinates.

## Review Focus

1. Ranking reversals must never reverse semantic endpoints, generalizations, diamonds or cardinalities; task 1/3/4 tests.
2. Field text, quoted parentheses and message labels must not select families or change presentation; task 3/4 tests.
3. Shared actors must choose use cases only with a strong use-case marker, in either declaration order; task 4 tests.
4. Label reservations and lane reuse must retain clearance under extreme fonts, narrow nodes, self/parallel/opposite links; task 1/2/4 tests.
5. Buffered references must preserve source order, include provenance and early cumulative budgets; task 3/4/5 tests.

## Execution prerequisites

- [ ] Inspect AGENTS.md, git status/history, current coverage and both documents. Preserve unrelated work. Confirm changes since the baseline before using old line references or test counts.
- [ ] Read the completed independent-review/hardening record in docs/graph-families.md. Preserve all parser/dispatch and geometry regressions introduced by 7296832..cd3653c. Endpoint-label stacking is completed prerequisite behavior, not another implementation task. Inspect newly changed boundaries without repeating the completed review; document any new correctness problem separately.
- [ ] Run the existing all-feature suite and Python harness checks. Record a fresh native benchmark baseline before edits, including environment, revision and dirty state, in a new evidence file. Preserve the baseline release benchmark executable and matching source snapshot for alternating paired runs after changes. Existing historical files remain unchanged; unchanged SVG sizes do not prove unchanged timing.

## File ownership and shared interfaces

- `src/layout/graph_core.rs`: reservations, placement, route assembly and attachment policy; keep `GraphEdgeSpec`, `EdgeGeometry`, `GraphGeometry`, and the existing `layout_geometry` signature.
- Create `src/layout/graph_rank.rs`: iterative ordering/temporary DAG ranks. Create `src/layout/graph_lanes.rs`: interval allocation. Register both in `layout/mod.rs`; keep them crate-private.
- Create `src/domain/object.rs`, `src/frontend/object.rs`, `src/layout/object.rs`, `tests/objects.rs` and equivalent `usecase.rs` files. Register models in `domain/mod.rs`, re-export through `domain/model.rs`, and add the two `Diagram` variants and element counts there.
- Family integration modifies `frontend/{mod,dispatch,presentation,syntax}.rs`, `application/pipeline.rs`, and `layout/mod.rs`. Preserve the existing public APIs besides the specified model additions.
- Reuse `tests/common/mod.rs` geometry helpers. Keep pure-core assertions beside internal code where necessary; use integration tests to prove family adapters consume the resulting geometry.
- Evidence uses existing benchmark/reference tools and new fixture directories; do not add family-specific outer adapters or a second renderer pipeline.

### Task 1: Rank cyclic graphs without altering meaning

**Files:** Create `src/layout/graph_rank.rs`; modify `src/layout/{graph_core,mod}.rs`; extend class/state/component and core tests.

**Interfaces:** `graph_rank::rank_rows(n: usize, edges: &[GraphEdgeSpec]) -> Vec<Vec<usize>>` replaces the current private `rows` calculation after graph input validation. Returned rows contain each node exactly once; original edge/model arrays are untouched. Temporary ranking edges are internal only.

- [ ] Add `simple_cycle_uses_ten_distinct_ranks` for 0→1→…→9→0, plus `ranking_does_not_reverse_semantic_edges`. Assert ten distinct node y positions and each emitted head at the original semantic target; composition diamonds/cardinalities remain at their original owner. Cover DAG, disconnected nodes, self loops, parallel/opposite links and empty graphs. Repeat each shuffled-input fixture to prove determinism within that input.
- [ ] Add `feedback_edges_exercise_upward_adjacent_and_skip_routes`: a two-node cycle must include an upward adjacent route; a cycle of at least three nodes must include an upward skip route. Include parallel feedback edges, multiline main/endpoint labels, narrow nodes and fonts 4/14/48/256. Assert correct terminal points and decorations, distinct parallel routes, node clearance and all-pairs label disjointness. Add a 100-node simple cycle with maximum row population one; use a 40,000-node stress graph requiring either checked finite output or `ResourceLimit`, without panic or recursion. These tests extend coverage into previously unreachable route code.
- [ ] Run these tests against the one-row SCC behavior and observe the rank failure. Record passing preservation tests honestly.
- [ ] Implement iterative DFS with source-order roots/adjacency, reverse finishing order, and a ranking-only acyclic orientation by that total order. Compute longest-path ranks and the bounded ordering sweeps using the temporary DAG. Preserve original result indexes and route original `from`/`to` directions. Avoid recursive DFS and all-pairs cycle searches.
- [ ] Run core and class/state/component suites, including every post-review regression. Exercise a 1,000-node sparse cycle with default limits; require successful finite geometry for the committed short-label fixture. A tiny explicit dimension limit must return `ResourceLimit`. Verify all label pairs remain disjoint and avoid decorations; do not weaken those assertions to same-side labels only. Route-label crossings remain a disclosed limitation, not a new acceptance guarantee.
- [ ] Commit cyclic ranking independently; do not add public direction options or alter semantic models.

### Task 2: Reuse nonoverlapping exterior lanes

**Files:** Create `src/layout/graph_lanes.rs`; modify `graph_core.rs`/registration; extend core/layout tests.

**Interfaces:** In `graph_lanes.rs`, define `LaneInterval { start_gap: usize, end_gap: usize, edge: usize }` and `assign_lanes(intervals: &[LaneInterval]) -> Vec<(usize, usize)>`. Output pairs are `(edge index, lane index)` in input order. Call separately for each side; allocate closed normalized intervals using stable `(start, end, edge)` order and the lowest available lane. Keep zero-based lane indexes and the existing exterior lane spacing.

- [ ] Add `disjoint_detours_reuse_one_lane`, `touching_or_overlapping_intervals_keep_distinct_lanes`, and `parallel_and_opposite_routes_remain_distinct`. Four closed intervals `[1,2]`, `[3,4]`, `[5,6]`, `[7,8]` require one lane; `[1,3]`, `[3,5]` require two. Include shuffled interval input and assert stable indexed outputs. Add an end-to-end blocked-detour fixture proving actual lane reuse reduces outer width compared with one-lane-per-edge reservation while retaining all route/label/node guarantees.
- [ ] Observe the integration width/reuse failure against existing allocation. Unit tests may initially fail to compile for the new helper; record that distinction.
- [ ] Implement interval allocation using ordered heaps/sets and linear-sized state. Keep existing safe local routes; apply lane reuse only to exterior intervals. Recompute lane reservations before final placement/port assembly. Never reuse a lane for intervals sharing a gap or change arrow directions to save space.
- [ ] Run internal and class/state/component geometry suites, including reviewed all-pairs label-disjointness and decoration-clearance tests. Record detour width and lane count for the fixed comparison fixture; do not claim a global crossing/route-length improvement.
- [ ] Commit lane allocation independently.

### Task 3: Add objects with literal fields and structural links

**Files:** New object model/parser/layout/test files; family registration, dispatch, presentation, syntax, model and pipeline integration; small shared relation/decoration helpers only as needed.

**Interfaces:** Public types in `domain/object.rs`:

- `ObjectDiagram { nodes: Vec<ObjectNode>, links: Vec<ObjectLink> }`.
- `ObjectNode { alias: String, label: String, fields: Vec<ObjectField>, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `ObjectField { text: String, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `ObjectLink { from: usize, to: usize, kind: ObjectLinkKind, label: String, from_cardinality: Option<String>, to_cardinality: Option<String>, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `ObjectLinkKind::{Association, Directed, Dependency, DashedAssociation, Aggregation, Composition}`. Directed/dependency heads are at `to`; aggregation/composition owner is normalized to `from`. Swap cardinalities when normalizing reverse forms.

`frontend::object::parse(Block, usize) -> Result<CompiledDiagram, Diagnostic>` and `validate(&ObjectDiagram) -> Result<(), Diagnostic>` are crate-private. `layout::object::layout(&ObjectDiagram, Option<&str>, &text::TextLayout<'_, impl TextMeasurer>, &Limits) -> Result<Scene, Diagnostic>` follows existing family signatures. New variant is `Diagram::Object(ObjectDiagram)`.

- [ ] Add `object_fields_keep_source_order_and_provenance`: the spec example yields two objects, three field lines and two links, with correct labels, diamond owner/cardinalities and include context. Test body/external fields before and after declarations, empty bodies, blank field lines, duplicate aliases and unresolved field/link aliases. Nodes are charged on explicit declaration; buffered fields/links are charged once when recorded, not again on resolution.
- [ ] Add table-driven tests for every link form and quoted cardinality convention, compact names ending in `o`, once-decoded labels, XML escaping, self/parallel links, and invalid indexes. Add `object_body_markers_and_directives_stay_literal`, including `usecase Hidden`, `actor Hidden`, `skinparam defaultFontSize 80`, quotes and embedded braces. A standalone `}` closes the body. Nested declarations are literal fields inside a body; attempted structural nesting outside the bounded body grammar is excluded, not a new container model.
- [ ] Add negative tests for nonempty inline bodies, unclosed bodies, independent diamonds/maps, inheritance/realization, packages/notes/colors, and conflicting strong families in both orders. Run focused tests before implementation; distinguish missing-type compile failures from behavioral failures and then run against a compiling parser/layout stub where necessary.
- [ ] Implement exact bounded grammar, delayed reference resolution, provenance and budgets. Extend the existing literal-scope tracker to object bodies across extraction/dispatch/presentation, without changing class-body semantics. Draw measured underlined headers/field separators and consume shared geometry. Wire decoding, counts, validate/layout matches and registrations. Do not parse field values as executable expressions or copy class semantics into an object facade.
- [ ] Run `cargo test --test objects --test classes --test pipeline --test presentation --test preprocess --test svg` plus object validator tests. Assert visible per-line header underlines, no field underline, measured header/body containment, repeated SVG equality, custom measurement behavior and inherited geometry guarantees. Commit the complete object slice.

### Task 4: Add use cases with contextual actors and ellipse attachments

**Files:** New usecase model/parser/layout/test files; dispatch/syntax/presentation/pipeline integration; graph-core attachment policy; optional small shared actor helper if preservation tests justify it.

**Interfaces:** Public types:

- `UseCaseDiagram { nodes: Vec<UseCaseNode>, links: Vec<UseCaseLink> }`.
- `UseCaseNode { alias: String, label: String, kind: UseCaseNodeKind, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `UseCaseNodeKind::{Actor, UseCase}`.
- `UseCaseLink { from: usize, to: usize, kind: UseCaseLinkKind, label: String, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `UseCaseLinkKind::{Association, Directed, Dependency, Generalization}`. Head/parent at `to`.

Use the task 3 family parse/validate/layout signatures with `UseCaseDiagram`; add `Diagram::UseCase(UseCaseDiagram)`. Add internal `AttachmentPolicy::{Spread, Cardinal}` and `layout_geometry_with_attachments(sizes: &[(f64,f64)], edges: &[GraphEdgeSpec], attachments: &[AttachmentPolicy], origin: Point, limits: &Limits) -> Result<GraphGeometry, Diagnostic>`. Keep `layout_geometry` as a wrapper requesting the existing Spread behavior; reject an attachment-count mismatch with `InvalidMetrics`. Cardinal fixes top/bottom/right attachments to side midpoints, including self loops.

- [ ] Add `usecase_declarations_aliases_and_links_preserve_meaning`: the spec example yields two actors, two use cases and three links, with Admin as child/C as parent. Cover all accepted arrow forms, unknown and forward bare aliases, implicit parenthesized use cases and one explicit use-case upgrade, duplicate declarations and actor/use-case key collisions, invalid generalization across kinds, and same-label/different-key nodes. Budget is nodes + links; charge implicit nodes only once.
- [ ] Add `actors_are_contextual_in_either_order`: actor before/after usecase selects use cases; actor-only and actor+message fixtures retain sequence behavior. `participant`+usecase, object+usecase and completed activity action+usecase are `AmbiguousFamily`. Existing quoted labels/message labels/state descriptions/object fields containing parentheses or `usecase` remain literal. Colon actor shorthand remains rejected through existing activity/syntax diagnostics. A `usecase` line inside a multiline action stays action text; an unclosed action remains a syntax error. Test before adding the dispatch change.
- [ ] Add `ellipse_text_and_terminal_points_fit_the_glyph`: long/multiline text with custom metrics and fonts 4/14/48/256 must fit inside ellipses sized from padded text dimensions times sqrt(2), minimum 80×40. Check all four corners of the padded text rectangle against the ellipse equation. Arrow terminal points, including self-loop exits, lie at real ellipse cardinal points. Parallel full routes differ even when terminal segments coincide. Add malformed/nested parentheses, excluded declaration forms, quoted parentheses, XML, include context, invalid indexes and resource-limit cases.
- [ ] Observe failing assertions, then implement the bounded parser, node-kind validation, parenthesis-scoped scanner and contextual dispatch. Keep the cheap marker gate for ordinary sequence lines. Add Cardinal attachment support and measured actor/ellipse drawing with existing primitives. Extract actor glyph drawing only if it preserves sequence rendering; do not modify sequence event placement. Wire decoding, counts and pipeline matches.
- [ ] Run usecase, sequence, object, pipeline, presentation, layout and embedding suites. Assert repeated output equality and old family invariants. Commit the complete use-case slice.

### Task 5: Integration, native/Java evidence, review, and documentation

**Files:** Extend `tests/{pipeline,embedding,svg,layout}.rs` and `tests/consumer/src/main.rs`; add reference fixtures, examples, benchmark fixtures and documentation; reuse existing Python/Java tools.

**Interfaces:** New reference directory `tests/reference/structural-expansion/` uses the existing `expected.json` format and `tools/java_reference_check.py --fixtures`. New benchmark directory `benches/fixtures/structural-expansion/` contains `object-100.puml`, `object-1000.puml`, `usecase-100.puml`, `usecase-1000.puml` and exact-byte copies of the existing state/component 100-node files for the four-case comparison manifest. Hash-check copied bytes to avoid drift. `manifest.json` keeps the current `cases/name/file/expected_labels` schema. Rust benchmarks use `include_str!` on those committed files. Do not alter historical manifests to make new reports appear comparable retroactively.

- [ ] Add `eight_family_document_preserves_ports_and_artifact_order`, custom include/reader/measurer/generator cases and an external no-default consumer for both new families. Add cross-block budgets including buffered fields/links, deterministic output, XML, and 1,000-node sparse fixtures. Observe failures where integration is actually missing; mark preservation tests that already pass.
- [ ] Create 100/1,000-node fixtures exactly as the spec describes. Record total nodes/links/fields/input bytes. Keep the Rust harness's five warmups/30 samples and stage separation. Add correctness checks for the new benchmark labels and a manifest test alongside `tools/test_bench_java_compare.py`; use `python3 tools/test_bench_java_compare.py` to verify harness loading/output validation.
- [ ] Create/rasterize/inspect `examples/diagrams/{cyclic-classes,endpoint-labels,objects,usecases}.{puml,svg}` using native development tools and the bundled font. Verify underlines, ellipse text, generalization heads, cardinality bands, and loop visibility. Fix demonstrated regressions with tests. Report remaining crossings/detours; do not assert aesthetic parity.
- [ ] Add six small reference fixtures per new family covering the spec categories. Run identical bytes through both engines and retain deviations explicitly in evidence rather than deleting inconvenient probes. The reference checker may need an expected-deviation manifest entry: if so, add an explicit per-case expected native/Java outcome and explanation, keep unexpected acceptance/output failures fatal, and test that behavior before using it. Prefer fixtures in the accepted subset plus a separate documented probe directory when this avoids changing the existing successful-case contract.
- [ ] Run final native benchmarks into new evidence files. Alternate baseline/new release benchmark executables in at least three paired batches for unchanged cases/stages, with five warmups/30 samples per batch; exclude compilation and record run order and binary/source hashes. Investigate median regressions above 20% that repeat in at least two pairs, and report the paired spread and inconclusive results on the noisy host. Rebuild the final native release binary, run the four default Java cases and the new state/component/object/usecase 100-node manifest with 50 Java warmups/30 samples and paired cold timings. Record versions/hashes/revision/dirty state/environment and all samples; if tools are unavailable, record the evidence item as unverified.
- [ ] Run the final gates below, obtain one independent read-only review if available, and record whether review was independent or self-review. Fix important findings with regressions and rerun affected checks. Write `docs/structural-expansion.md`, update README/compatibility and examples, record both enum additions, and commit coherent work locally. No push, merge, release or publication.

## Final gates and outcome

Run the implementation gates from AGENTS.md: formatting, all-feature tests/doctests, library-only tests, external consumer, clippy with warnings denied, release CLI build and `git diff --check`. Use `--offline` with cached dependencies; on the known restricted host, `RUSTC_WRAPPER=` may be necessary. These are environment adaptations, not product changes.

The implementation report must identify exact added grammar, preserved all-pairs label and decoration guarantees, cycle/lane behavior, unchanged adapter contracts, API additions, actual test counts, visual findings, Java results/deviations, performance, review status and remaining work. Measurements belong to their actual source revision, not an unrelated later evidence commit.

Stop after all five tasks. Containers, hierarchical states, component ports/interfaces, direction syntax, global crossing optimization, rich text and further families are excluded. Do not start a subsequent slice automatically.

## Plan self-review

Tasks 1–2 implement cyclic ranks and lane reuse while preserving already-reviewed label spacing; tasks 3–4 cover grammar/models/dispatch and attachment extension; task 5 covers integration, references, native/Java measurements and documentation. Route-label avoidance remains deferred. All five Review Focus risks have named tests. Shared geometry outputs remain unchanged; the new attachment wrapper is internal. Field-order and link-direction ownership rules match the specification, and declared exclusions remain negative tests rather than permissive parsing.
