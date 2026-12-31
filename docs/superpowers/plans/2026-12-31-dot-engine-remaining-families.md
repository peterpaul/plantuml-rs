# Dot Engine (Slices 3–8): Remaining Families Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Land the remaining five graph-family dot-engine slices (state, component, object, use case, C4) plus graph-note placement, each proven by DOT and geometry parity against the pinned PlantUML 1.2026.10 references.

**Architecture:** Slices 0–2 landed the toolchain (feature, font metrics, reference driver, fixtures), the class family, and the `--layout` CLI flag. This plan extracts the family-agnostic geometry machinery from the class slice into a shared module, then implements each remaining family the same way: probe the jar's svek DOT for the family's constructs, emit equivalent DOT, run it through `graphviz-pure`, map the JSON geometry onto the `Scene`, and prove parity with fixture-based tests. Note placement (slice 8) lands last because it changes every note-bearing family at once.

**Tech Stack:** Rust (edition 2024, MSRV 1.91, `unsafe_code = "forbid"`), `graphviz-pure =1.2.0` behind the `dot-engine` feature, Python reference tool `tools/dot_engine_reference.py`, pinned `plantuml.jar` (SHA-256 `e9bc9e6b…8686`) with JDK 21 and `dot` 16.1.2 as development-only reference tools.

**Spec:** [docs/superpowers/specs/2026-12-30-dot-engine-design.md](../specs/2026-12-30-dot-engine-design.md) — slices 3–8 are the remaining work; slices 0–2 are already merged (PR #3, merge commit `91ae600`).

## Global Constraints

- Runtime stays native Rust: no Java, Graphviz process, browser, or remote renderer. Java/`dot` are development reference tools only, never runtime or test dependencies.
- Default-mode output bytes never change. Snapshot gate: `tools/svg_snapshot.sh` manifest must diff IDENTICAL against the baseline recorded on this plan's base commit (expected `ca45d704388e4369fd8f8c38ac2940a3e55c88c84ba3fd18e84eed570bf79ce0`, 67 SVGs, carried from Plan 1; recompute on the base commit and record the actual value in the ledger).
- `graphviz-pure` stays an exact `=1.2.0` pin behind the optional `dot-engine` feature; `cargo test --no-default-features` and `cargo tree --no-default-features` show no `graphviz-pure`.
- Deterministic output: identical input and options produce byte-identical SVG; no hash-order iteration.
- No panics on user input; `GraphvizError` maps to existing `Diagnostic` codes; scene limits/owners preserved exactly as the orthogonal path maps them.
- A construct whose DOT cannot be reproduced produces an explicit `UnsupportedFeature` diagnostic, never a silently different layout. Per-slice unsupported lists are in the spec's slice sections.
- Parity bar: DOT equality (required) and geometry equality (required). Geometry tolerance convention carried from Plan 1: general geometry 0.02 (JSON 3-decimal rounding), cardinality anchors and title baseline 0.01. `textLength` ignored. Visual tier (`rsvg-convert` side-by-side) recorded in `tests/reference/dot-engine/EVIDENCE.md` per family.
- `Options::limits` bridged with existing values only; no new public limits field. Iterative traversal for deep structures (Plan 1's package-recursion lesson applies to every family's cluster nesting).
- Conventional Commits; each family's implementation commit message is named in its task.
- Full gate from `AGENTS.md` before reporting any task complete; the known environmental failure `tests/cli.rs::non_utf8_paths_work` (APFS) is reported, not fixed.

## Review Focus

The failure modes most likely to bite a user of this feature, and the task that pins each:

1. **Assumed DOT attributes instead of probed ones.** Each family's node shapes and edge kinds carry jar-specific attributes (state pseudostates, component icons, C4 boundary clusters). Wrong attributes silently change spline clip points. → Task 2–6 probe step + `fixture_dot_equality` per family.
2. **Deep cluster nesting crashes.** State composites (16-level limit) and C4 nested boundaries recurse; Plan 1 proved recursion overflows on adversarial input. → Task 2 and Task 6 deep-nesting regression tests on a small-stack thread.
3. **Note placement changing default-mode bytes or owner mapping.** Slice 8 touches six families' emit and the orthogonal note path's semantics. → Task 7 snapshot gate + owner assertions + `--layout orthogonal` byte-identity.
4. **Wiring a family's dot arm regressing its orthogonal output.** Every `GraphvizDot` arm replacement must leave the `Orthogonal` path untouched. → Snapshot gate + a per-family `--layout orthogonal` byte-identity check in Task 8's CLI coverage.
5. **Cardinality/label anchors on curves for object and use-case edges.** The class slice's collision rule must generalize, not be re-guessed. → Task 4/5 geometry equality at 0.01 for cardinality anchors.

## File Structure

- Create: `src/layout/dot_engine/common.rs` — family-agnostic geometry mapping extracted from `class.rs` (Task 1).
- Create: `src/layout/dot_engine/{state,component,object,usecase,c4,notes}.rs` — one module per family slice plus the shared note-placement helper (Tasks 2–7).
- Modify: `src/layout/dot_engine/mod.rs` — module declarations.
- Modify: `src/layout/dot_engine/class.rs` — consume `common.rs`; keep emit + scene mapping.
- Modify: `src/layout/{state,component,object,usecase,c4}.rs` — replace the `GraphvizDot` stub with the family's `dot_engine::<family>::layout`.
- Modify: `tests/dot_engine.rs` — per-family fixture sets, DOT-equality unit tests, geometry-equality cases.
- Create: `tests/reference/dot-engine/<family>-*.puml/.dot/.json/.svg` — generated fixtures; `EVIDENCE.md` probe/visual records.
- Modify: `docs/compatibility.md`, `docs/graph-families.md`, `README.md` — status records (Task 8).

---

### Task 1: Shared dot-engine extraction module (output-preserving refactor)

**Files:**
- Create: `src/layout/dot_engine/common.rs`
- Modify: `src/layout/dot_engine/class.rs`, `src/layout/dot_engine/mod.rs`
- Test: existing `tests/dot_engine.rs` + snapshot gate (no new behavior; the gate is byte-identity)

**Interfaces:**
- Consumes: everything `class.rs` has today (`emit`, `layout`, `extract_placed`, `render_placed`, marker/cardinality/spline/title helpers).
- Produces (used by Tasks 2–7): `common::{extract_placed, render_placed_common, label_box, resolve_cardinality_origin, move_away_from, trim_spline, marker_at_start, marker_at_end, diamond_at_end, TITLED_TOP_MARGIN, TITLE_BASELINE, ColorCounter, inches, trunc, hex_color, uid, map_graphviz_error, geometry_error}` with the same signatures they have in `class.rs` today. `class.rs` keeps `emit` and its scene mapping.

- [ ] **Step 1: Record the snapshot baseline on the base commit**

Run: `bash tools/svg_snapshot.sh target/release/plantuml-rs <tmp>` after `cargo build --release --features cli,dot-engine`; record the manifest SHA-256 in the SDD ledger. Expected `ca45d704…` if default bytes are unchanged since the Plan 1 merge.

- [ ] **Step 2: Move the family-agnostic machinery into `common.rs`**

Move out of `class.rs` (signatures unchanged): the JSON extraction path (`extract_placed` and its `Bounds`/`RawNode`/`RawCluster`/`RawEdge`/`Ink` helpers), the ink-origin/flip logic, `label_box`, the cardinality rule (`resolve_cardinality_origin`, `move_away_from`, `CARDINALITY_*` constants), spline trimming, the marker geometry constants and helpers (`FILLED_HEAD_*`, `HOLLOW_HEAD_*`, `DIAMOND_*`, `marker_at_start`, `marker_at_end`, `diamond_at_end`), `TITLED_TOP_MARGIN`, `TITLE_BASELINE`, title placement, `ColorCounter`, `inches`, `trunc`, `hex_color`, `uid`, `map_graphviz_error`, `geometry_error`. Keep in `class.rs`: `emit`, `allocate`, `package_indices`, `push_clusters`, node/edge line emission, dimensions, member parsing, and the class scene mapping (`render_placed`'s body, calling into `common`).

- [ ] **Step 3: Run the dot-engine suites**

Run: `cargo test --features dot-engine --test dot_engine && cargo test --features dot-engine --lib dot_engine`
Expected: all pass unchanged.

- [ ] **Step 4: Snapshot gate**

Run the snapshot script; diff against the Step 1 baseline. Expected: IDENTICAL.

- [ ] **Step 5: fmt + clippy + commit**

Run: `cargo fmt && cargo clippy --all-targets --all-features -- -D warnings`
Commit: `refactor: extract shared dot-engine geometry mapping from the class slice`

---

### Task 2: State family (slice 3)

**Files:**
- Create: `src/layout/dot_engine/state.rs`, `tests/reference/dot-engine/state-*.puml/.dot/.json/.svg`
- Modify: `src/layout/dot_engine/mod.rs`, `src/layout/state.rs`, `tests/dot_engine.rs`, `tests/reference/dot-engine/EVIDENCE.md`

**Interfaces:**
- Consumes: `common::*` from Task 1; `StateDiagram` (`src/domain/state.rs`); `graphviz_pure::{parse_dot, layout_graph, render_graph}`; `font_metrics::{measure, measure_bold}`.
- Produces: `dot_engine::state::emit(model: &StateDiagram, font_size: f64) -> Result<String, Diagnostic>` (rejects `font_size != 14.0` like `class::emit`); `dot_engine::state::layout<M: TextMeasurer>(model: &StateDiagram, title: Option<&str>, m: &text::TextLayout<'_, M>, limits: &Limits) -> Result<Scene, Diagnostic>`.

- [ ] **Step 1: Generate reference fixtures and probe the jar's DOT**

Copy the slice-3 acceptance inputs into `tests/reference/dot-engine/` with the `state-` prefix and no name collisions: `examples/diagrams/state.puml` → `state-basic.puml`, plus `tests/reference/graph-families/state-topology.puml`, `state-pseudostates.puml`, `state-self-parallel.puml`, `state-labels.puml`; add a new `state-composites.puml` covering nested composites to the 16-level limit, choice/fork/join/end pseudostates, initial/final `[*]`. Generate with `python3 tools/dot_engine_reference.py --java /opt/homebrew/opt/openjdk@21/bin/java <inputs>` (GRAPHVIZ_DOT pinned per EVIDENCE.md). Record in `EVIDENCE.md`: the exact attribute set the jar emits per state kind (shape/rounded/doublecircle/diamond/filled-circle), per relation kind (arrowhead, label, cardinality), and cluster structure for composites. Do not assume attributes — the spec requires probing.

- [ ] **Step 2: Write the failing DOT-equality test**

In `tests/dot_engine.rs`, add a `state_fixture_dot_equality` test (mirroring the class pattern: `CARGO_MANIFEST_DIR` fixture path + `dot_engine::normalize_dot`) comparing `dot_engine::state::emit` output against each captured `.dot`. Run: `cargo test --features dot-engine --test dot_engine state_fixture_dot_equality` — Expected: FAIL (module missing).

- [ ] **Step 3: Implement `emit` in `src/layout/dot_engine/state.rs`**

Reproduce the probed DOT: state nodes with their shapes, composite clusters, transition edges with labels and cardinalities. Unsupported per spec: region syntax, history, entry/exit stereotypes → `UnsupportedFeature`. Charge the element budget before emitting (same as `class::emit`).

- [ ] **Step 4: Implement `layout` and wire the stub**

`layout` runs parse → `layout_graph(Dot)` → `render_graph(Json)` → `common::extract_placed` → scene mapping (state draw code keeps owning glyphs: pseudostate icons, composite tabs). Replace the `GraphvizDot` arm in `src/layout/state.rs:94-99` with `dot_engine::state::layout(...)`.

- [ ] **Step 5: Add geometry-equality fixtures and the deep-nesting regression**

Add the generated fixture sets to `tests/dot_engine.rs` FIXTURES so `geometry_equality` covers them (title baseline asserted at 0.01 per the Plan 1 convention). Add a deep-composite regression mirroring `deeply_nested_packages_do_not_overflow_dot_mode` on a 256 KB-stack thread: deep composites must render or return a clean diagnostic, never overflow.

- [ ] **Step 6: Gates, snapshot, visual tier, commit**

Run the full gate + snapshot (IDENTICAL). Rasterize the state fixtures with `rsvg-convert`, inspect side by side with the references, record findings in `EVIDENCE.md`. Commit: `feat: lay out state diagrams with the dot engine backend`

---

### Task 3: Component family (slice 4)

**Files:**
- Create: `src/layout/dot_engine/component.rs`, `tests/reference/dot-engine/component-*.puml/.dot/.json/.svg`
- Modify: `src/layout/dot_engine/mod.rs`, `src/layout/component.rs`, `tests/dot_engine.rs`, `tests/reference/dot-engine/EVIDENCE.md`

**Interfaces:**
- Consumes: `common::*`; `ComponentDiagram` (`src/domain/component.rs`).
- Produces: `dot_engine::component::emit(model: &ComponentDiagram, font_size: f64) -> Result<String, Diagnostic>`; `dot_engine::component::layout<M>(model, title, m, limits) -> Result<Scene, Diagnostic>`.

- [ ] **Step 1: Generate fixtures and probe** — copy the acceptance inputs into `tests/reference/dot-engine/` with the `component-` prefix and no name collisions: `examples/diagrams/components.puml` → `component-basic.puml`, `examples/diagrams/component-packages.puml` → `component-packages.puml`, plus `tests/reference/graph-families/component-topology.puml`, `component-aliases.puml`, `component-labels.puml`, `component-reverse.puml`, `component-self-parallel.puml`. Record in EVIDENCE.md: component box + header-icon attributes, lollipop interface circles and their label anchors, package clusters, link-edge attributes.
- [ ] **Step 2: Failing `component_fixture_dot_equality` test** (same pattern as Task 2 Step 2).
- [ ] **Step 3: Implement `emit`** — unsupported per spec: interface bodies, ports, sockets → `UnsupportedFeature`.
- [ ] **Step 4: Implement `layout`; wire `src/layout/component.rs:35-40`.**
- [ ] **Step 5: Geometry fixtures + deep-package-nesting regression (small-stack thread).**
- [ ] **Step 6: Gates, snapshot IDENTICAL, visual tier, commit `feat: lay out component diagrams with the dot engine backend`.**

---

### Task 4: Object family (slice 5)

**Files:**
- Create: `src/layout/dot_engine/object.rs`, `tests/reference/dot-engine/object-*.puml/.dot/.json/.svg`
- Modify: `src/layout/dot_engine/mod.rs`, `src/layout/object.rs`, `tests/dot_engine.rs`, `tests/reference/dot-engine/EVIDENCE.md`

**Interfaces:**
- Consumes: `common::*` (including the cardinality rule); `ObjectDiagram` (`src/domain/object.rs`).
- Produces: `dot_engine::object::emit(model: &ObjectDiagram, font_size: f64) -> Result<String, Diagnostic>`; `dot_engine::object::layout<M>(model, title, m, limits) -> Result<Scene, Diagnostic>`.

- [ ] **Step 1: Generate fixtures and probe** — copy the acceptance inputs into `tests/reference/dot-engine/` with the `object-` prefix: `examples/diagrams/objects.puml` → `object-basic.puml`, plus `tests/reference/structural-expansion/object-fields.puml`, `object-ownership.puml`, `object-self-parallel.puml`, `object-topology.puml`, `object-aliases.puml`, `object-escapes.puml`. Record: object box + field-compartment attributes, `map` table shapes, link-edge cardinality anchors (the class collision rule must generalize here — verify, do not re-guess).
- [ ] **Step 2: Failing `object_fixture_dot_equality` test.**
- [ ] **Step 3: Implement `emit`** — no diamonds, inheritance or packages (matching current syntax); unsupported constructs → `UnsupportedFeature`.
- [ ] **Step 4: Implement `layout`; wire `src/layout/object.rs:29-34`.**
- [ ] **Step 5: Geometry fixtures; cardinality-anchor equality asserted at 0.01.**
- [ ] **Step 6: Gates, snapshot IDENTICAL, visual tier, commit `feat: lay out object diagrams with the dot engine backend`.**

---

### Task 5: Use case family (slice 6)

**Files:**
- Create: `src/layout/dot_engine/usecase.rs`, `tests/reference/dot-engine/usecase-*.puml/.dot/.json/.svg`
- Modify: `src/layout/dot_engine/mod.rs`, `src/layout/usecase.rs`, `tests/dot_engine.rs`, `tests/reference/dot-engine/EVIDENCE.md`

**Interfaces:**
- Consumes: `common::*`; `UseCaseDiagram` (`src/domain/usecase.rs`).
- Produces: `dot_engine::usecase::emit(model: &UseCaseDiagram, font_size: f64) -> Result<String, Diagnostic>`; `dot_engine::usecase::layout<M>(model, title, m, limits) -> Result<Scene, Diagnostic>`.

- [ ] **Step 1: Generate fixtures and probe** — copy the acceptance inputs into `tests/reference/dot-engine/` with the `usecase-` prefix: `examples/diagrams/usecases.puml` → `usecase-basic.puml`, `examples/diagrams/usecase-boundary.puml` → `usecase-boundary.puml`, plus `tests/reference/structural-expansion/usecase-*.puml` (list the directory; copy each with its existing name). Record: ellipse node attributes, actor figure geometry (drawn by family code; graphviz supplies position), `rectangle` boundary clusters, link edges.
- [ ] **Step 2: Failing `usecase_fixture_dot_equality` test.**
- [ ] **Step 3: Implement `emit`** — unsupported per spec: `include`/`extend` semantics, business variants, nested boundaries → `UnsupportedFeature`.
- [ ] **Step 4: Implement `layout`; wire `src/layout/usecase.rs:30-35`.**
- [ ] **Step 5: Geometry fixtures + boundary-cluster nesting regression (small-stack thread).**
- [ ] **Step 6: Gates, snapshot IDENTICAL, visual tier, commit `feat: lay out use case diagrams with the dot engine backend`.**

---

### Task 6: C4 family (slice 7)

**Files:**
- Create: `src/layout/dot_engine/c4.rs`, `tests/reference/dot-engine/c4-*.puml/.dot/.json/.svg`
- Modify: `src/layout/dot_engine/mod.rs`, `src/layout/c4.rs`, `tests/dot_engine.rs`, `tests/reference/dot-engine/EVIDENCE.md`

**Interfaces:**
- Consumes: `common::*`; `C4Diagram` (`src/domain/c4.rs`).
- Produces: `dot_engine::c4::emit(model: &C4Diagram, font_size: f64) -> Result<String, Diagnostic>`; `dot_engine::c4::layout<M>(model, title, m, limits) -> Result<Scene, Diagnostic>`.

- [ ] **Step 1: Generate fixtures and probe** — copy the acceptance inputs into `tests/reference/dot-engine/` with the `c4-` prefix and no name collisions: `examples/diagrams/c4-context.puml` → `c4-context.puml`, `examples/diagrams/c4-container.puml` → `c4-container-example.puml`, `examples/diagrams/c4-component.puml` → `c4-component-example.puml`, plus `tests/reference/c4/c4-person.puml`, `c4-system.puml`, `c4-container.puml`, `c4-component.puml`, `c4-nested-boundaries.puml`, `c4-back-birel.puml`, `c4-legend.puml`. Record: person/system/container/component shapes, `Enterprise_Boundary`/`System_Boundary`/`Container_Boundary`/`Boundary` cluster nesting, `Rel`/`Rel_Back`/`BiRel` edge attributes with open arrowheads, legend placement.
- [ ] **Step 2: Failing `c4_fixture_dot_equality` test.**
- [ ] **Step 3: Implement `emit`** — unsupported per spec: deployment, dynamic → `UnsupportedFeature`.
- [ ] **Step 4: Implement `layout`; wire `src/layout/c4.rs:334-339`.**
- [ ] **Step 5: Geometry fixtures + nested-boundary regression (small-stack thread; C4 boundaries nest arbitrarily deep).**
- [ ] **Step 6: Gates, snapshot IDENTICAL, visual tier, commit `feat: lay out C4 diagrams with the dot engine backend`.**

---

### Task 7: Graph notes (slice 8)

**Files:**
- Create: `src/layout/dot_engine/notes.rs`, `tests/reference/dot-engine/<family>-notes.puml/.dot/.json/.svg` (one per note-bearing family: class, state, component, object, use case — C4 has a legend, not notes, and is covered by Task 6)
- Modify: `src/layout/dot_engine/{class,state,component,object,usecase}.rs`, `tests/dot_engine.rs`, `tests/reference/dot-engine/EVIDENCE.md`, `docs/compatibility.md`

**Interfaces:**
- Consumes: `common::*`; each family's `emit`; the existing note model (grep `graph_notes` for the orthogonal note path's semantics and owner mapping).
- Produces: `dot_engine::notes::note_node(...)` — the shared DOT-node emission for a placed note, used by every family's `emit`.

- [ ] **Step 1: Probe note DOT in the jar** — create `<family>-notes.puml` inputs per note-bearing family using `note left|right|top|bottom of Id` and the block form. Generate references; record in EVIDENCE.md the rank/pos attributes the jar emits for note nodes and how the note's target rank is forced.
- [ ] **Step 2: Failing tests** — per-family DOT-equality updates (notes now emitted) + geometry fixtures asserting the note box sits on the same rank as its target on the requested side (within 0.02; side proven by comparing note-box x/y against the target box).
- [ ] **Step 3: Implement `notes.rs` and wire every note-bearing family's `emit`** — remove the class slice's notes `UnsupportedFeature`; add the same for the other four. Floating notes, `note "x" as N`, notes on links and colors stay `UnsupportedFeature`.
- [ ] **Step 4: Owner mapping** — every note primitive keeps the same `Owner` mapping the orthogonal note path uses today (assert in tests).
- [ ] **Step 5: Gates, snapshot IDENTICAL, visual tier, docs** — remove the D8 deviation from `docs/compatibility.md` for these forms. Commit: `feat: place graph notes with the dot engine backend`

---

### Task 8: Documentation records and the full gate

**Files:**
- Modify: `docs/compatibility.md`, `docs/graph-families.md`, `README.md`, `tests/reference/dot-engine/EVIDENCE.md`

- [ ] **Step 1: Compatibility status** — every family now dot-backed; remaining `UnsupportedFeature` lists updated per slice; parity claims scoped to the pinned jar/`dot`/anchor font.
- [ ] **Step 2: Timings** — dot-engine vs orthogonal for the five new families (class timings already recorded in Plan 1) in the `docs/graph-families.md` table format, with method (warm library vs cold CLI, machine, build flags) and raw samples inline (auditable per AGENTS.md).
- [ ] **Step 3: README** — dot-engine family list updated.
- [ ] **Step 4: Full gate** — `cargo fmt --check`, `cargo test --all-features`, `cargo test --no-default-features`, consumer check, clippy `-D warnings`, release build, `git diff --check`, snapshot IDENTICAL. Report the known `non_utf8_paths_work` failure honestly.
- [ ] **Step 5: Commit** — `docs: record dot-engine family status and timings`

---

## Completion boundary

Stop when slices 3–8 all pass their acceptance criteria (DOT + geometry parity per family, visual tier recorded, full gate green) and the whole-branch review is clean. Do not extend syntax to chase an upstream example. Do not remove a limit to make a fixture pass. Do not claim complete PlantUML compatibility or image equivalence from DOT acceptance alone.