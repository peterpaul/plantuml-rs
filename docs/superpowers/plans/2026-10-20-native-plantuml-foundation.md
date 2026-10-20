# Native PlantUML Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking. Proposed execution: inline using executing-plans; no subagents unless the user selects delegation.

**Goal:** Deliver an embeddable native Rust pipeline with typestate, replaceable input/output adapters, tested sequence and class diagram subsets, and honest compatibility/performance reports.

**Architecture:** A single package contains domain models, application orchestration and ports, and outer adapters. Owned typestate transitions enforce processing order, and both CLI and convenience library API use those transitions. This plan is the first working milestone, not completion of the all-diagrams request.

**Tech Stack:** Rust edition 2024; evaluate `usage-rs` 7.x for optional CLI parsing; pure Rust font measurement and XML validation dependencies; SVG output. Pin exact resolved dependencies in Cargo.lock after checking their source/features.

**Spec:** `docs/superpowers/specs/2026-10-20-native-plantuml-design.md`

## Global Constraints

- Create `plantuml-rs` in `/home/peterpaul/Work/plantuml-rs`.
- The user explicitly requires entirely native Rust rendering.
- Do not invoke Java, Graphviz, Node, a browser, a remote service, or a foreign rendering engine.
- Unsupported syntax produces a diagnostic rather than silently dropping constructs or selecting an unrelated renderer.
- The library does not print or exit.
- `default-features = false` builds the library without argument-parser dependencies.
- Pin PlantUML v1.2026.9 as initial compatibility baseline; record exact upstream source revision and documentation retrieval date.
- Do not overwrite an input file.
- No speedup claim without comparable measurements.
- Persisted documentation uses normal prose, regardless of conversational brevity.

## Review Focus

- UTF-8 and multiline comments must preserve diagnostic spans, including errors from nested includes (Tasks 1–2).
- Ambiguous `@startuml` input and unsupported lines must fail explicitly rather than lose content (Task 3).
- Long labels and self-edges must remain inside finite scene bounds (Tasks 4–5).
- Embedded callers must use custom adapters and correct typestate ordering without CLI dependencies (Tasks 1, 6).
- Writer failures, source/output collisions, and multi-diagram output must have deterministic, non-destructive behavior (Tasks 6–7).

## Scope and continuation

The complete spec spans independent parsers and layout engines. This plan establishes the shared contract with two real vertical slices. It does not pre-approve deferring other families indefinitely. Follow with separate concrete plans for structural-family expansion and compound graphs; activity/state control flow; trees/data; scheduling/timing; grammar/wireframe/network; specialized engines; and full preprocessing/presentation/export parity. Update compatibility status as each passes its own fixtures.

Initial supported grammar is deliberately explicit:

- Block extraction: `@startuml`/`@enduml`, optional output-name metadata, blank lines, apostrophe line comments, `/' ... '/` multiline comments, single-line `title`, multiple blocks.
- Shared preprocessing: local `!include` via supplied resolver, with source mapping, cycle detection, and bounds. All other `!` directives report unsupported until a later interpreter plan implements them.
- Sequence: `participant` and `actor` declarations, quoted display names with `as` aliases, implicit participants, `->`, `-->`, `<-`, `<--` messages with labels, self-messages, explicit `activate`/`deactivate`, single-line `note over A: ...`, and nested `alt`/`else`/`loop`/`end` fragments. Reject unrelated arrow decorations and unsupported commands.
- Class: `class`/`interface` declarations, quoted display names and aliases, multiline member bodies, directed association `-->`, dependency `..>`, inheritance `<|--`, and realization `<|..`; labels and disconnected nodes. Reject packages, cardinalities, styles, and unsupported relationships until implemented.
- Family inference: explicit class/interface declarations select structural parsing; sequence-only declarations or message-only input select sequence parsing; contradictory declarations report ambiguity. Empty or unfamiliar blocks report a structured error. Do not infer support for other UML families.

## File structure and public contracts

- `src/lib.rs`: exports, convenience render API and crate documentation.
- `src/domain/{source,diagnostic,model,scene}.rs`: source map, diagnostics, family models, read-only scene.
- `src/application/{mod,ports,pipeline,compiler,options}.rs`: orchestration, ports, typestate, limits.
- `src/frontend/{blocks,preprocess,sequence,classes}.rs`: source processing and parsers.
- `src/layout/{sequence,graph,text}.rs`: native layout and text measurement integration.
- `src/adapters/{memory,filesystem,svg}.rs`: outer adapters.
- `src/bin/plantuml-rs.rs`, `src/cli/{mod,args,run}.rs`: optional command-line adapter.
- `tests/{pipeline,preprocess,sequence,classes,svg,cli,embedding}.rs`: behavioral tests; add unit tests beside algorithms where internal access helps.
- `tests/fixtures/`: small attributed input sources and expected semantics; store reference provenance separately.
- `examples/embed.rs`: in-memory integration example.
- `benches/render.rs`, `tools/bench_cli.py`: warm staged/end-to-end and cold process measurements.
- `docs/{compatibility,dependencies,benchmarks}.md`: tested scope and evidence.

Contract decisions shared across tasks:

- `SourceDocument::new(name: impl Into<String>, text: impl Into<String>) -> SourceDocument`; owns UTF-8 text and a stable source identity.
- `Diagnostic { code: DiagnosticCode, message: String, span: Option<SourceSpan>, context: Vec<DiagnosticContext> }`; public read access and display, no printing.
- `Options::default()` contains `Limits`: 8 MiB total source bytes, 64 include depth, 100_000 model elements, 1_000_000 scene primitives, 1_000_000 units per dimension; later interpreter work adds expansion/loop budgets. Limits are configurable and checked before allocation where possible.
- `SourceReader::read(&mut self) -> Result<Vec<SourceDocument>, Diagnostic>`.
- `IncludeResolver::resolve(&self, from: &SourceDocument, target: &str) -> Result<SourceDocument, Diagnostic>`; resolver implementations return canonical source identities for cycle detection.
- `TextMeasurer::measure(&self, text: &str, style: &TextStyle) -> Result<TextMetrics, Diagnostic>`; metrics include width, ascent, descent.
- `Artifact { media_type: String, bytes: Vec<u8>, diagram_index: usize, suggested_name: Option<String> }`.
- `Generator::generate(&self, scene: &Scene, diagram_index: usize) -> Result<Artifact, Diagnostic>`; generator receives immutable scene inspection API.
- `Pipeline<Loaded>::new(documents: Vec<SourceDocument>, options: Options) -> Result<Self, Diagnostic>`.
- Consuming transitions: `preprocess(self, resolver: &impl IncludeResolver) -> Result<Pipeline<Expanded>, Diagnostic>`, `parse(self) -> Result<Pipeline<Parsed>, Diagnostic>`, `validate(self) -> Result<Pipeline<Validated>, Diagnostic>`, `layout(self, measurer: &impl TextMeasurer) -> Result<Pipeline<LaidOut>, Diagnostic>`, `generate(self, generator: &impl Generator) -> Result<Vec<Artifact>, Diagnostic>`.
- `Compiler::new(options: Options) -> Compiler`; `compile(&self, documents: Vec<SourceDocument>, resolver: &impl IncludeResolver, measurer: &impl TextMeasurer, generator: &impl Generator) -> Result<Vec<Artifact>, Diagnostic>` composes the pipeline.
- `render_svg(source: &str, options: &Options) -> Result<Vec<Artifact>, Diagnostic>` uses memory input, a deny-includes resolver, bundled font metrics, and SVG generator. Includes require the advanced compiler API.
- `write_artifact(artifact: &Artifact, writer: &mut impl std::io::Write) -> std::io::Result<()>`; filesystem policy remains in the CLI adapter.

Private state payloads contain only the models for their stage plus source provenance and options; no bag of optional intermediate representations. Transition implementations land with their owning tasks. Add inspection methods as each state's representation becomes real; do not publish mutable validated models.

### Task 1: In-memory embedding contract and state ownership

**Files:** Create `Cargo.toml`, `src/lib.rs`, `src/domain/{mod,source,diagnostic}.rs`, `src/application/{mod,ports,pipeline,options}.rs`, `tests/pipeline.rs`.

**Interfaces:** Define the source, diagnostic, options, reader and include ports above, and `Pipeline<Loaded>::new`. Reserve later state names in design documentation only until their payloads exist.

- [x] Add failing tests `loaded_rejects_source_over_budget` and `unicode_span_uses_correct_line_column`; assert configured byte limit yields `ResourceLimit`, and span over `β` maps to its character column after a multibyte prefix.
- [x] Run `cargo test --no-default-features --test pipeline`; confirm failures concern absent implementation.
- [x] Create package/library, owned source storage, checked spans, finite configurable limits, and loaded-state constructor. Keep CLI optional and no binary target until Task 7. Set `unsafe_code = "forbid"` for project code.
- [x] Run targeted tests and `cargo test --no-default-features`; require success. Confirm the no-default dependency graph contains no CLI parser.
- [x] If a dedicated project Git repository exists or is initialized during implementation, commit only this task's files. Never commit through the parent workspace.

### Task 2: Source blocks and include preprocessing

**Files:** Create `src/frontend/{mod,blocks,preprocess}.rs`, `src/adapters/{mod,memory}.rs`, `tests/preprocess.rs`; modify pipeline with `Expanded` state and preprocessing transition.

**Interfaces:** Implement `preprocess` and a memory-map include resolver. Store block source maps, original identities, and diagram order in `Expanded`.

- [x] Add tests `nested_include_diagnostic_retains_origins`, `include_cycle_is_bounded`, `multiple_blocks_preserve_order`, `comments_do_not_split_blocks`, and `unimplemented_directive_is_not_ignored`. Assert cycle error, exact source identity/line, two extracted blocks, and `UnsupportedFeature` for `!procedure`.
- [x] Run `cargo test --no-default-features --test preprocess`; confirm intended failures.
- [x] Implement delimiter/comment scanning and bounded include expansion. Count cumulative included bytes, not only root input. Canonical identities detect include cycles; maximum depth still protects custom resolvers that return changing identities. Reject mismatched or unterminated blocks.
- [x] Re-run preprocessing and pipeline tests; require success and stable diagnostics.
- [x] Commit the verified task files.

### Task 3: Sequence parsing and semantic validation

**Files:** Create `src/domain/model.rs`, `src/frontend/sequence.rs`, `tests/sequence.rs`; add `Parsed`, `Validated`, `parse`, and `validate`.

**Interfaces:** `Diagram` is a family enum. Sequence models retain participant IDs, ordered events, fragment nesting, text, source spans, and activation state. `Parsed` may contain unresolved aliases; only `Validated` models enter layout.

- [x] Add tests for exact grammar listed above: aliases, reversed/dashed/self arrows, implicit participants, activations, and nested fragments. Assert endpoint IDs, order, labels, fragment membership, and activation intervals rather than implementation-private token shapes.
- [x] Add `unknown_line_is_error`, `mixed_family_is_ambiguous`, `unclosed_fragment_has_span`, `duplicate_alias_is_error`, `unmatched_deactivation_is_error`, and `unsupported_style_is_error`. Assert diagnostic codes and responsible source line.
- [x] Run `cargo test --no-default-features --test sequence`; confirm intended failures.
- [x] Implement token-aware parsing, family dispatch, alias resolution, nesting checks, and element budgets. Add class dispatch in Task 5; until then report structural input as unsupported.
- [x] Re-run sequence/preprocessing tests; require success. Commit verified task files.

### Task 4: Scene, measured text, and sequence layout

**Files:** Create `src/domain/scene.rs`, `src/layout/{mod,sequence,text}.rs`, font resource/license under `assets/fonts/`; extend `tests/sequence.rs` and add `tests/layout.rs`; add `LaidOut` and `layout`.

**Interfaces:** Define read-only `Scene`, finite bounds, typed primitives, `TextStyle`, `TextMetrics`, and `TextMeasurer`. Default measurer uses licensed bundled font bytes and an audited pure Rust dependency.

- [x] Add `long_message_expands_participant_spacing`, `self_message_has_loop_and_arrowhead`, `nested_fragments_enclose_events`, `activation_follows_lifeline`, `all_primitives_fit_bounds`, and `nonfinite_custom_metrics_are_rejected`. Assert finite geometry, positive bounds, correct endpoint direction and containment, and `InvalidMetrics` for NaN/negative metrics.
- [x] Run `cargo test --no-default-features --test layout`; confirm intended failures.
- [x] Implement measurement-aware participant spacing and event heights, self-loop routing, fragment bounds, notes, and activation rectangles. Check primitive and dimension budgets as geometry grows. Read-only scene access must suffice for external output generators.
- [x] Re-run layout/sequence tests; require success. Record font identity/license and dependency features. Commit verified task files and licensed asset.

### Task 5: Structural vertical slice with class notation

**Files:** Create `src/frontend/classes.rs`, `src/layout/graph.rs`, `tests/classes.rs`; extend model, dispatch, validation and layout enums.

**Interfaces:** Class models contain nodes with members, relationship kinds, labels and endpoint IDs. Structural parser/layout are distinct from sequence implementation and share only primitives, measurement, and graph helpers.

- [x] Add class fixtures for aliases, multiline members, interface notation, each supported relationship, cycles, disconnected components, and long edge labels. Assert preserved members, relationship directions/kinds, non-overlapping node bounds, visible labels, and deterministic scenes.
- [x] Add tests rejecting packages/cardinalities rather than dropping them; quoted `}` inside a member must not close its body. Run `cargo test --no-default-features --test classes` and confirm intended failures.
- [x] Implement structural parsing, validation, strongly connected components, ranked placement, bounded crossing-reduction sweeps, and routes intersecting shape outlines. Place labels explicitly. Render inheritance/realization heads with their correct notation.
- [x] Re-run class, layout, sequence, and dispatch tests; require success. Commit verified task files.

### Task 6: SVG output, orchestration, and adapter proof

**Files:** Create `src/adapters/svg.rs`, `src/application/compiler.rs`, `tests/{svg,embedding}.rs`, `examples/embed.rs`; expose convenience API and complete typestate transitions.

**Interfaces:** Implement `Generator`, `generate`, `Compiler::compile`, `render_svg`, and `write_artifact` as specified. Each artifact corresponds to exactly one diagram in source order. Any failed block causes the compile call to return an error without a success vector.

- [x] Add tests that parse emitted SVG as XML; check correct namespaces, escaped `&<>"`, preserved Unicode labels, lifelines, edges and viewBox. Assert repeated input emits identical SVG bytes.
- [x] Add `custom_generator_receives_scene`, `memory_include_works_without_filesystem`, `failing_writer_propagates_error`, and `convenience_matches_staged_api`; assert custom artifacts are returned and write errors stay errors.
- [x] Add rustdoc `compile_fail` examples for calling `generate` on `Loaded` and `layout` on `Parsed`, plus a compiling complete staged example. Run `cargo test --no-default-features --test embedding --test svg` and confirm intended failures before implementing these endpoints.
- [x] Implement generation/orchestration and a separate external-consumer fixture using `default-features = false`. Run doctests and that consumer's `cargo check`; verify no CLI parser appears in its dependency graph.
- [x] Render representative sequence and class SVGs through a native Rust development rasterizer, inspect resulting PNGs, and fix clipping/routing defects. The rasterizer is development-only and must satisfy the native Rust constraint. Commit verified task files and examples.

### Task 7: CLI adapter and usage-rs evaluation

**Files:** Create `src/bin/plantuml-rs.rs`, `src/cli/{mod,args,run}.rs`, `src/adapters/filesystem.rs`, `tests/cli.rs`, `docs/dependencies.md`; modify Cargo features.

**Interfaces:** Binary `plantuml-rs` requires `cli` feature. Arguments: zero or more input paths (`-` means stdin), `-o/--output PATH` for exactly one diagram, `--output-dir DIR` for multiple artifacts, `--diagnostics text|json`, `--include-root DIR` repeatable, and help/version. No input paths means stdin. Ordinary render failures exit 1, argument failures exit 2, help/version exit 0. Diagnostics go to stderr; stdout is SVG only for one diagram without an output destination. Multiple diagrams require an output directory.

- [x] Add process tests for stdin/file parity, spaces and non-UTF-8 OS paths where supported, unknown flags, help/version, include-root restrictions, JSON diagnostics, multiple diagrams, destination collisions, and late write failures. Assert failed compilation creates no success files and refuses any destination aliasing an input. Batch generation is transactional before writing; report I/O failure explicitly without claiming all files were saved.
- [x] Run `cargo test --features cli --test cli`; confirm intended failures.
- [x] Evaluate current `usage-rs` API/default features against these cases, including `OsString`/`PathBuf`. If adequate, add as optional dependency with minimal required features and a locked resolved version. Record any concrete blocker before substituting a parser. Keep parser-specific types inside CLI modules.
- [x] Implement filesystem/stdin readers, explicit include roots, memory compilation, and output delivery. Ignore source-suggested directory components for output naming. Use deterministic names `<input-stem>-<index>.svg`, reject duplicate destinations, check existing destinations against input canonical paths, and atomically replace completed output files. Do not promise batch rollback after an I/O failure.
- [x] Run CLI tests, no-default library tests, and external consumer check. Inspect feature dependency trees; parser dependencies must be absent when CLI disabled. Commit verified task files.

### Task 8: Benchmarks, compatibility evidence, and milestone review

**Files:** Create `benches/render.rs`, `tools/bench_cli.py`, `docs/{compatibility,benchmarks}.md`, `README.md`, representative source fixtures/examples; update dependency notes and Cargo bench target.

**Interfaces:** Use only public staged/convenience APIs for full-render comparisons. Stage timing cases may reconstruct previous stages outside the measured section and must document setup. Benchmark tool prints machine-readable sample data and a concise report; do not commit invented measurements.

- [x] Add benchmark fixture checks asserting 10/100/1,000 sequence messages and cyclic/disconnected structural nodes survive into semantic models. Ensure measured output is consumed with `std::hint::black_box`.
- [x] Implement release warm-render/stage benchmark with 30 measured rounds after warmup and median/p95 reporting; record repeated parse cost for representative CLI argument sets separately. Add 30 cold CLI invocations over the same stored inputs, timing process spawn through completion and checking every exit status. Record OS/CPU/compiler/profile, font, source/output sizes, and raw samples.
- [x] Run `cargo fmt --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo test --all-features`, `cargo test --no-default-features`, and external consumer check. Require successful results; classify unsupported valid inputs as coverage gaps, not passing conformance.
- [x] Run release benchmarks. Profile only measured bottlenecks; rerun affected measurements after changes. No upstream performance comparison unless controlled reference results exist.
- [x] Populate every spec inventory row in `docs/compatibility.md`, showing supported constructs, fixture paths, missing features, native closure work, feasibility and test limits. Pin upstream source revision from the v1.2026.9 tag before claiming the inventory baseline is complete. Clearly label this milestone incomplete relative to all-diagram coverage.
- [x] Document staged and convenience APIs, adapter extension, typestate guarantees, CLI usage, benchmark limits, and remaining roadmap. Check documentation examples compile. Commit verified task files.

## Self-review and handoff

This plan implements the shared architecture and first sequence/class slices. Full preprocessor interpretation, compound containers, other diagram families, styles/rich text, alternate exports, and comprehensive upstream parity remain explicit continuation work. No claim that these are covered by generic scene generation is permitted.

Before implementation, the user reviews this plan and chooses inline or delegated execution. Recommended: inline, because the early tasks establish shared state payloads and ports and the repository has no existing implementation to divide safely. Do not create product code while this review remains pending.

## Execution outcome

First milestone implemented and verified on 2026-10-20. Final independent review identified five important findings, all fixed with failing-then-passing regression tests. One minor improvement to the class determinism test is deferred; that test currently checks layout separation and label presence, while sequence SVG determinism has a separate assertion. The full PlantUML target remains unfinished. See `docs/compatibility.md` and `docs/implementation-notes.md`.
