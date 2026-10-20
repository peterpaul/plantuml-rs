# Graph Families Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Improve existing class routing and add bounded native state/component support, with reproducible reference evidence.

**Architecture:** Keep the existing typed pipeline and adapters. Separate class drawing from shared measured graph geometry; use dedicated state/component semantic models and renderers. Share only placement and routing.

**Tech Stack:** Rust edition 2024, MSRV 1.91, existing bundled font and SVG scene, usage-rs 7.0.0 optional CLI; Python/Java only for development evidence.

**Spec:** [Graph layout hardening, flat states, and components](../specs/2026-10-20-graph-families-design.md). Read it before execution; grammar, alias rules, limits, exclusions, and evidence requirements are normative.

This plan is a proposed handoff, not an implementation record. The user requested documents only in the authoring session. Claude is the intended implementer. If the named workflow skills are unavailable in Claude's environment, follow the task/test/review sequence directly; installing workflow tools is not a deliverable. Use one implementation context by default; independent review is useful at the end if available, but agents are not a product requirement.

## Global Constraints

- Runtime rendering is entirely native Rust. No Java, Graphviz, browser, remote service, or external rendering fallback.
- Retain Rust edition 2024, MSRV 1.91, `unsafe_code = "forbid"`, and the existing optional `cli` feature using usage-rs 7.0.0. Add no runtime dependencies for this slice.
- Preserve existing typestate transitions and input, include, measurement, generator, and output adapter signatures. New `Diagram` variants and exported family model types are intentional pre-1.0 API additions; document exhaustive-match impact.
- Keep the existing font, presentation rules, plain text behavior, and resource limits. Charge model elements before insertion; retain the 200,000 physical source-line default and cumulative document budgets.
- Keep source/include provenance on new nodes, transitions/links, and diagnostics. Do not introduce recursive graph traversal or an unbounded route search.
- Output must be finite, bounded, deterministic, selectable-text SVG through the existing scene and generator. Pixel or coordinate parity with Java is not required.
- Java PlantUML is permitted only for development reference checks and benchmarks. Pin the actual JAR version/hash in evidence; never silently substitute the documented language target.

## Review Focus

1. Family-looking text in brackets, quotes, descriptions, notes, and members must remain text; task 3/4 dispatch regressions.
2. Forward or implicit aliases must not duplicate nodes, bypass budgets, or lose provenance; task 3/4 symbol and limit regressions.
3. Edge direction, pseudostate identity, and class diamond ownership must survive shared geometry; task 1/3/4 model and decoration assertions.
4. Long labels, large fonts, uneven rows, and parallel edges must not hide meaning behind nodes; task 2 geometry regressions.
5. Deep sparse graphs and invalid public model indexes must not panic or recurse; task 3/4 validation and task 5 stress tests.

## Before execution

- [ ] Inspect `git status`, applicable `AGENTS.md`, this spec/plan, and current changes since `fa91a05652e08898d220b0fbeb3c64cee262218b`. Preserve unrelated work. Use the existing local branch or an isolated worktree as repository instructions require; do not reset or discard changes.
- [ ] Run the existing focused/full baseline checks. On this host prepend `RUSTC_WRAPPER=` because sccache fails in the sandbox; use `--offline` when dependencies are cached. Collect a fresh `cargo bench --offline --features cli --bench render` baseline before product edits, with environment/revision metadata in a new evidence file.

## File and interface map

- Keep `src/layout/graph.rs` as the class measuring/drawing adapter, so its existing pipeline call remains valid. Create `src/layout/graph_core.rs` for pure geometry and internal tests.
- Create `src/domain/state.rs` and `src/domain/component.rs`; re-export their public model types through `domain/model.rs`, which is already re-exported by `lib.rs`. Register modules in `domain/mod.rs`.
- Create `src/frontend/state.rs`, `src/frontend/component.rs`, `src/layout/state.rs`, `src/layout/component.rs`; register modules in their existing `mod.rs` files.
- Modify `frontend/dispatch.rs`, `frontend/syntax.rs`, `frontend/presentation.rs`, `application/pipeline.rs`, and `domain/model.rs` only at the relevant family integration points.
- Tests belong in `tests/{classes,layout,state,components,pipeline,embedding,presentation,preprocess,svg}.rs`; new files are `state.rs` and `components.rs`. Unit-test internal geometry/validation where public stage construction cannot express the invalid input.
- Evidence extends `benches/render.rs`, `tools/bench_java_compare.py`, existing `tools/java/PlantUmlBench.java` only if needed, `examples/diagrams/`, and documentation. No new runtime adapters.

### Task 1: Extract measured graph geometry without changing class semantics

**Files:** Create `src/layout/graph_core.rs`; modify `src/layout/{graph,mod}.rs`; extend `tests/{classes,layout}.rs`.

**Interfaces:** Introduce these crate-private types/functions in `graph_core.rs`:

```rust
pub(crate) struct GraphEdgeSpec {
    pub from: usize,
    pub to: usize,
    pub label_size: Option<(f64, f64)>,
    pub from_label_size: Option<(f64, f64)>,
    pub to_label_size: Option<(f64, f64)>,
}
pub(crate) struct EdgeGeometry {
    pub points: Vec<crate::Point>,
    pub label: Option<crate::Bounds>,
    pub from_label: Option<crate::Bounds>,
    pub to_label: Option<crate::Bounds>,
}
pub(crate) struct GraphGeometry {
    pub nodes: Vec<crate::Bounds>,
    pub edges: Vec<EdgeGeometry>,
}
pub(crate) fn layout_geometry(
    sizes: &[(f64, f64)],
    edges: &[GraphEdgeSpec],
    origin: crate::Point,
    limits: &crate::Limits,
) -> Result<GraphGeometry, crate::Diagnostic>;
```

Input/output indexes retain source order; do not reorder result arrays. `None` means no emitted label. Label bounds are measured text rectangles; family adapters draw at their top-left using `text::draw`. Decorations stay outside the core. Keep `graph::layout`'s existing signature unchanged. This task extracts current placement/routing; task 2 strengthens its guarantees.

- [ ] Add `class_geometry_extraction_preserves_semantics`: existing association, dependency, inheritance, realization, undirected, composition and aggregation retain endpoint direction, dashed/hollow/filled decorations, cardinalities and all text. Assert repeated SVG equality and node count on disconnected/cyclic input. Run it against the original implementation to establish preservation proof.
- [ ] Add internal `geometry_results_keep_input_indexes` and `geometry_rejects_invalid_indexes_and_metrics`: assert result arrays align with deliberately shuffled input, endpoint index `sizes.len()` returns `UnknownIdentifier`, and NaN/negative node sizes return `InvalidMetrics`. Run `RUSTC_WRAPPER= cargo test --offline --lib graph_core`; observe missing-core failures before adding the core.
- [ ] Move iterative SCC/rank/order work and current polyline calculation into `layout_geometry`; move measured text rectangle placement there. Keep class sizing, text, and decoration drawing in `graph.rs`. Validate endpoints and metrics before indexing. Preserve limits and source-order tie breaks.
- [ ] Run `cargo test --offline --test classes --test layout` and internal core tests with the wrapper override. Both preservation and new interface checks must pass. Commit this extraction independently.

### Task 2: Make routes and label placement avoid nodes

**Files:** Modify `src/layout/graph_core.rs` and `src/layout/graph.rs`; extend `tests/{classes,layout}.rs`.

**Interfaces:** Strengthen task 1 geometry guarantees without changing its signatures. Drawing consumes `EdgeGeometry`; all cardinality/main text placement uses returned rectangles.

- [ ] Add `rank_skipping_routes_avoid_intermediate_nodes`, `uneven_rows_keep_routes_in_reserved_gaps`, `parallel_and_reverse_edges_have_distinct_tracks`, and `large_labels_and_cardinalities_stay_outside_nodes`. Use class fixtures with A→B→C plus A→C, different member heights, three A→B links, B→A and A→A; test fonts 4, 14, 48, 256. Assert positive node separation, correct terminal boundary points, orthogonal segments, no nonterminal segment entering any node envelope, and label rectangles at least 4 units from nodes. Assert loops have nonzero area and parallel point lists differ. Add private core tests for rectangle geometry; integration tests prove the class adapter uses it. Observe the current overlap failures.
- [ ] Reserve tracks and measured label/cardinality space before node placement. Add deterministic local routes plus the specified row-gap/exterior-lane fallback. Keep terminal corridors large enough for 14-unit diamonds and 9-unit heads; allocate distinct tracks for self/parallel/reverse edges. Reject exhausted dimensions/primitives using existing `ResourceLimit`; never hide an intersecting route under a node or add a retry search.
- [ ] Run the focused geometry/class suites, including all task 1 preservation tests. Compare output labels/decorations rather than historical coordinates. Add a large-label fixture that deliberately exceeds `Limits.dimension` and assert `ResourceLimit`, not malformed geometry. Commit this improvement independently.

### Task 3: Add flat states and safe family selection

**Files:** Create state model/parser/layout and `tests/state.rs`; modify registration, `dispatch.rs`, `syntax.rs`, `presentation.rs`, `pipeline.rs`, `model.rs`; extend `tests/{pipeline,preprocess,presentation}.rs`.

**Interfaces:** Public model types in `domain/state.rs`:

- `StateDiagram { nodes: Vec<StateNode>, transitions: Vec<StateTransition> }`.
- `StateNode { alias: Option<String>, kind: StateNodeKind, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `StateNodeKind::{Simple { label: String, descriptions: Vec<StateDescription> }, Initial, Final}`.
- `StateDescription { text: String, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `StateTransition { from: usize, to: usize, label: String, span: SourceSpan, context: Vec<DiagnosticContext> }`.

Add `Diagram::State(StateDiagram)`. Parser-local symbol records track explicit versus implicit declarations; do not expose parser bookkeeping in the semantic model. New `frontend::state::{parse(Block, usize) -> Result<CompiledDiagram, Diagnostic>, validate(&StateDiagram) -> Result<(), Diagnostic>}` are crate-private. `layout::state::layout` takes `&StateDiagram`, `Option<&str>`, `&text::TextLayout<'_, impl TextMeasurer>`, `&Limits` and returns `Result<Scene, Diagnostic>`, matching existing layout conventions. Consume task 1 geometry. Shared directive extraction and label decoding must happen exactly once, as for existing families.

- [ ] Add `flat_states_preserve_transitions_and_descriptions`: the spec example yields one Initial, one Final, Idle then Running simple states in first-use order, and five transitions with correct labels/endpoints. Assert descriptions retain line order, including blank description text. Add implicit-forward-reference upgrade and duplicate-explicit tests; aliases must retain indexes and no extra node charge.
- [ ] Add `states_allow_disconnected_and_nonterminal_graphs`, `history_and_hierarchy_are_explicitly_unsupported`, `state_diagnostics_keep_include_context`, and `state_model_indexes_are_validated` (the last may be a module unit test). Assert disconnected/simple cyclic states validate, braces/history/stereotypes are `UnsupportedFeature`, duplicates are `DuplicateAlias`, bad indexes are `UnknownIdentifier` with transition context, and tiny element budgets fail before node/description/transition insertion. Include `[*] --> [*]` exclusion.
- [ ] Add `state_markers_do_not_leak_from_literal_text` and mixed-marker tests. `state A` plus `participant B`, `class B`, or activity `start` returns `AmbiguousFamily` at the conflicting statement. Existing message `A -> B : [*]` stays sequence; class member `state Hidden`, existing multiline note/action text, and `A : component Hidden` inside a selected state block remain text. Bare `A -> B` remains sequence. Observe intended failures before adding state behavior.
- [ ] Implement quoted/bracket-aware structural marker inspection, preserving all existing literal scopes; add the bounded state parser and validation with element accounting/provenance. Treat source and target `[*]` separately. Add rounded state headers/descriptions and start/final glyphs using existing primitives. Wire `element_count`, label decoding, validation and layout exhaustive matches.
- [ ] Run `cargo test --offline --test state --test pipeline --test preprocess --test presentation`, internal validation tests, and all prior class/layout/sequence/activity suites. Include repeated state SVG equality, XML escaping and measured long labels. Commit the complete vertical slice.

### Task 4: Add components with bracket-aware links

**Files:** Create component model/parser/layout and `tests/components.rs`; modify the same registration/integration points as task 3; extend embedding/pipeline tests.

**Interfaces:** Public model types in `domain/component.rs`:

- `ComponentDiagram { nodes: Vec<ComponentNode>, links: Vec<ComponentLink> }`.
- `ComponentNode { alias: String, label: String, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `ComponentLink { from: usize, to: usize, kind: ComponentLinkKind, label: String, span: SourceSpan, context: Vec<DiagnosticContext> }`.
- `ComponentLinkKind::{Directed, Dependency, Undirected, DashedUndirected}`.

Add `Diagram::Component(ComponentDiagram)`. Normalize reverse links into endpoint indexes. Parser and validator use the same signatures as state with `ComponentDiagram`; layout likewise uses the same family signature. Add crate-private `syntax::component_relation(input: &str) -> Result<Option<(&str, &str, &str)>, Diagnostic>`: return trimmed endpoints/operator outside quote/bracket scopes, diagnose unterminated scopes, and never split operators inside labels. Do not regress the existing class relation scanner.

- [ ] Add `component_declarations_and_links_preserve_identity`: cover every grammar-table row, implicit bracket nodes, one explicit upgrade, forward declared aliases, duplicate declarations, and three parallel links including reversed dashed direction. Assert exact model counts, key/label separation, endpoint direction and link style. `[API]` plus `component API` share one node when the bracket node was implicit; two explicit declarations fail.
- [ ] Add `component_labels_do_not_contain_operators`: `[A --> B: worker] --> [Storage] : read` creates two components and one link; quoted names behave equivalently. Add `[Foo]-->[Bar]`, bare `Foo-->Bar` after declarations, escaped newlines, unclosed bracket/quote and empty bracket cases. Assert malformed syntax diagnostics and single decoding.
- [ ] Add `unknown_component_aliases_and_excluded_shapes_fail`, `component_limits_and_include_context_survive`, and invalid-index unit tests. Undeclared bare aliases are `UnknownIdentifier`; interface/ports/packages/stereotypes/nesting are `UnsupportedFeature`; state/component and class/component strong markers are `AmbiguousFamily` in either order. Aliases declared after links resolve; failed links retain original include line/context.
- [ ] Observe focused failures, then implement the bracket-aware parser, buffered alias resolution, model validation/counts, and component glyph renderer. Reserve icon space at all supported font sizes. Integrate dispatch and common decoding without extending the global preprocessor or adding scene primitives/adapters.
- [ ] Run component, embedding, pipeline, class, state and presentation tests. Add repeated component SVG equality and custom-measurer geometry assertions. Commit the complete vertical slice.

### Task 5: Integration, Java comparisons, performance and documentation

**Files:** Extend `tests/{embedding,pipeline,svg,layout}.rs`, `tests/consumer/src/main.rs`, `benches/render.rs`, `tools/bench_java_compare.py`; create `benches/fixtures/graph-families/{state-100,state-1000,component-100,component-1000}.puml`, `examples/diagrams/{state,components,class-routing}.{puml,svg}`, `docs/graph-families.md`, new files in `docs/benchmark-data/`; update README/compatibility.

**Interfaces:** Keep existing benchmark records and case names. Add optional `--fixture-dir PATH` to the Java comparison tool: read `PATH/manifest.json` and compare both engines on exactly the named source bytes; preserve existing four-case behavior when absent. The manifest schema is `{"cases":[{"name":"state-100","file":"state-100.puml","expected_labels":["S0","S1"]}]}`; actual label lists contain every expected node/edge label. List the state/component 100-node cases only, in that order. Reject duplicate names, missing files, paths outside the fixture directory, empty label lists, and invalid SVG/missing labels. Do not load unlisted 1,000-node files. Keep the existing Java warm library renderer unless new evidence actually requires an extension. Rust benchmarks use `include_str!` on the four committed fixtures so there is one input source for each case.

- [ ] Add `six_family_document_preserves_artifact_order_and_adapters`: sequence/class/mindmap/activity/state/component in one include-backed input, output count six and correct order, custom generator called once per scene, and expected state/component primitives/text. Extend external consumer source to exercise both new families without CLI features.
- [ ] Add `new_graphs_are_deterministic_bounded_and_iterative`: build 1,000-node sparse graphs of each new family, assert repeated output equality and finite bounds on successful layout; when an intentionally tiny dimension/primitive budget is used, require `ResourceLimit`. Assert no panic, no stack overflow, and cumulative cross-block node/edge/description limits. Assert XML parses and escapes labels. Run failures first where behavior is not yet covered, then close only integration gaps.
- [ ] Create three original examples and rasterize with a native SVG renderer for visual inspection, including class bypass routing, state pseudostates/descriptions, and component self/parallel links. Keep rasterization tooling in development scope. Record inspection findings and fix actual regressions with tests.
- [ ] Build the four committed sparse fixtures: declare N nodes, chain node i to i+1, and for each positive multiple of ten i add i to i-5; short ASCII node/edge labels, deterministic bytes. Add them to the native stage/full benchmark. Extend the Java tool with manifest-backed fixture loading and output validation; test manifest failures, missing labels, and unchanged default cases before trusting timings.
- [ ] Execute the native five-warmup/30-sample benchmark. Run the existing four-case Java comparison and a separate two-case state/component 100-node comparison with 50 Java warmups/30 samples, including paired cold CLI results. Use `/home/peterpaul/Downloads/plantuml-gplv2-1.2026.8.jar` if still available; record actual hash/version. Preserve historical files. Compare unchanged native fixtures to the fresh baseline; investigate repeatable regressions above 20% and record justified quality tradeoffs.
- [ ] Run six positive small syntax/content fixtures per new family against Java, check no PlantUML error diagram, parse SVG XML, and verify selected expected labels. Use fixtures exercising all categories in the spec. Record source hashes, version/hash and acceptance evidence separately from timing records; no visual-equivalence claim.
- [ ] Run the final checks below. Record command results, example/reference limitations, exact coverage/exclusions and API enum additions in `docs/graph-families.md`; update compatibility/README. Seek a focused independent read-only review if the execution environment supports it. Fix important findings with regressions; disclose remaining limitations. Commit coherent work locally; no push, merge, release, or publication requested.

## Final verification commands

Run from the project root; prefix Cargo commands with `RUSTC_WRAPPER=` on the current host:

```bash
cargo fmt --check
cargo test --offline --all-features
cargo test --offline --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --offline --manifest-path tests/consumer/Cargo.toml
cargo clippy --offline --all-targets --all-features -- -D warnings
cargo build --offline --release --features cli
cargo bench --offline --features cli --bench render
git diff --check
```

Run Java comparisons after rebuilding that final release binary; tool default is `target/release/plantuml-rs`. Use `--output` with new evidence filenames. If no Java/Graphviz toolchain is available, complete native work, record the unavailable evidence precisely, and do not claim full acceptance of task 5. Performance numbers must identify the measured source revision and any dirty patch; documentation-only commits after measurement may link back to that revision.

## Self-review and stop condition

The five tasks cover every grammar, model, route, diagnostic, integration and evidence requirement in the specification. Every Review Focus item is assigned tests above. Geometry types are internal and shared consistently; family parsers/layouts follow existing signatures. No runtime dependencies, typestate redesign, direction syntax, nesting, interface support, or general rich-text work is included.

Implementation is complete only after final tests/evidence are recorded and remaining exclusions are honest. Return a concise completion report with files, verification, Java findings, performance, and unresolved gaps. Do not start the next slice automatically.
