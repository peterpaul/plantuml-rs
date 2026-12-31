# Dot Engine (Slices 0–2): Toolchain, Class Family, CLI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add an opt-in `dot-engine` layout backend that produces PlantUML-exact graph geometry for class diagrams, selected through `Options::layout` and a `--layout` CLI flag, with parity proven against pinned PlantUML 1.2026.10 references.

**Architecture:** Dual engine. The orthogonal `graph_core` engine stays default; `graphviz-pure` (a pure-Rust Graphviz 16.1.0 port) becomes a second backend behind the `dot-engine` Cargo feature. Both engines produce one engine-neutral `PlacedGraph` that the six graph-family renderers consume; family code draws decorations, the engine supplies positions. Exactness is proven by DOT equality against Java's `svek.dot` traces and geometry equality (node boxes, cluster boxes, Bézier control points, label anchors) within 0.01 units.

**Tech Stack:** Rust (edition 2024, MSRV 1.91, `unsafe_code = "forbid"`), `graphviz-pure =1.2.0` (optional), `ttf-parser`, Java 21 + PlantUML 1.2026.10 jar (development reference only), Python 3 (dev tooling), `rsvg-convert` (visual tier).

**Spec:** `docs/superpowers/specs/2026-12-30-dot-engine-design.md`. This plan covers slices 0–2 (toolchain and refactor gate, class family, CLI flag). Plans for the remaining family slices (state, component, object, use case, C4, graph notes) are written after slice 1 locks the pipeline pattern, per the spec's consecutive-slices order.

## Global Constraints

- Edition 2024, `rust-version = "1.91"`, `[lints.rust] unsafe_code = "forbid"` stay unchanged; `graphviz-pure` 1.2.0 (MSRV 1.88, no unsafe) moves nothing.
- `graphviz-pure` pinned exactly: `graphviz-pure = { version = "=1.2.0", optional = true }`; feature `dot-engine = ["dep:graphviz-pure"]`; `default = []` and `cli` unchanged.
- No runtime dependency on Java, Graphviz, a browser or a network renderer. The jar, the Java driver and the Python tools are development-only and never bundled or required by tests at runtime.
- `cargo test --no-default-features` and `cargo tree --no-default-features` must show no `graphviz-pure` crate.
- Default-mode output bytes never change: the `tools/svg_snapshot.sh` manifest is identical before and after every task that touches layout code.
- No `textLength`, no PlantUML SVG emitter; our `SvgGenerator` stays the only output adapter.
- Do not relax existing ratchets or quality gates; do not remove limits to make a fixture pass.
- Deterministic output: identical input and options produce byte-identical SVG; no hash-order iteration in DOT emission or geometry extraction.
- EPL-2.0: record the `graphviz-pure` dependency, license and source-availability obligation in README and `docs/dependencies.md`; never modify `graphviz-pure` sources.
- The metrics table is derived data from the OFL-1.1 Liberation Sans faces; record the derivation in `assets/fonts/LICENSE` and `docs/dependencies.md` and keep the reserved name "Liberation" unchanged.
- Pinned reference jar: repo-root `plantuml.jar`, the official v1.2026.10 release asset, SHA-256 `e9bc9e6b2eb715e8c0c929f3dcb5fc1923be13f37599b09c293c66d354e88686`; record version, hash, JDK and bounder mechanism in `tests/reference/dot-engine/EVIDENCE.md`.
- The reference `dot` binary is pinned through `GRAPHVIZ_DOT`; record `dot -V` output and the binary SHA-256 in the evidence file.
- A construct whose DOT cannot be reproduced produces an explicit `UnsupportedFeature` diagnostic, never a silently different layout.
- Source spans, include provenance and `Scene::owners` are preserved for dot-mode primitives exactly as the orthogonal engine does today.
- Conventional Commits per task, matching the repo's existing style (`feat:`, `docs:`, `refactor:`, `chore:`).

## Review Focus

These are the failure modes most likely to bite a user of this software that no single family test covers. Each is pinned to a task below.

1. `Options { layout: LayoutBackend::GraphvizDot }` compiled **without** the `dot-engine` feature must return `DiagnosticCode::UnsupportedFeature` from `Pipeline::new` — never a compile failure, never a silent fall back to orthogonal layout. → Task 1, test `dot_backend_without_feature_is_diagnostic`.
2. The geometry-interface refactor must not change one default-mode byte. → Task 2 gate: `tools/svg_snapshot.sh` manifests before/after diff empty; re-run at every later task that touches layout.
3. `GraphvizDot` on a non-graph family (sequence, mind map, activity) renders unchanged; on an unimplemented graph family it returns the explicit not-yet-implemented diagnostic. → Task 2, tests `sequence_ignores_dot_backend` and `dot_backend_stub_diagnostic`.
4. Dot mode must not panic on adversarial input: oversized graphs hit the existing limits as diagnostics, and non-ASCII labels measure without panic through the metrics table. → Task 7, tests `dot_mode_respects_limits` and `dot_mode_accent_labels`.
5. Determinism: rendering the same input with the same options twice produces byte-identical SVG in dot mode. → Task 7, test `dot_mode_is_deterministic`.

## File Structure

**New files:**
- `src/layout/geometry.rs` — engine-neutral placed-graph result consumed by family renderers (`Route`, `PlacedEdge`, `PlacedCluster`, `PlacedGraph`) plus the two orthogonal adapters.
- `src/layout/font_metrics.rs` — generated font-unit metrics table and anchor measurement (Regular face only).
- `src/layout/dot_engine/mod.rs` — feature-gated dot-backend modules and the DOT normalization used by parity tests.
- `src/layout/dot_engine/class.rs` — class family: DOT emission, geometry extraction, scene mapping.
- `tools/gen_font_metrics.py` — regenerates `font_metrics.rs` from the bundled TTFs; deterministic.
- `tools/dot_engine_reference/ReferenceDriver.java` — forces `StringBounderEmbeddedFont`, emits svek DOT and reference SVG.
- `tools/dot_engine_reference.py` — orchestrates reference generation, writes fixtures and `EVIDENCE.md`.
- `tests/dot_engine.rs` — feature-gated parity tests (DOT equality, geometry equality, determinism, limits).
- `tests/reference/dot-engine/` — pinned fixtures (`<name>.puml`, `<name>.dot`, `<name>.json`, `<name>.svg`) plus `EVIDENCE.md`.

**Modified files:**
- `Cargo.toml` — `dot-engine` feature, `graphviz-pure` exact pin.
- `src/application/options.rs` — `LayoutBackend` enum, `Options::layout` field.
- `src/application/pipeline.rs` — no-feature diagnostic; backend passed to graph families.
- `src/domain/scene.rs` — `Primitive::Bezier` variant and bounds.
- `src/adapters/svg.rs` — Bézier `<path>` emission.
- `src/layout/mod.rs` — module declarations; tangent-aware `head_tangent` / `diamond_tangent`.
- `src/layout/{graph,state,component,object,usecase,c4}.rs` — `backend` parameter; consume `PlacedGraph`.
- `src/cli/args.rs`, `src/cli/run.rs` — `--layout` flag.
- `tests/pipeline.rs`, `tests/cli.rs`, `tests/svg.rs`, `tests/layout_quality.rs`, `tests/scene_owners.rs`, `tools/svg_snapshot.sh` — new tests and dot-engine walker exclusions.
- `docs/compatibility.md`, `docs/dependencies.md`, `docs/graph-families.md`, `README.md`, `assets/fonts/LICENSE` — documentation records.

### Task 1: Feature wiring, `LayoutBackend` option, no-feature diagnostic

**Files:**
- Modify: `Cargo.toml` (features block, dependencies block)
- Modify: `src/application/options.rs`
- Modify: `src/application/pipeline.rs` (in `Pipeline::new`)
- Modify: `Cargo.lock` (resolved by cargo)
- Test: `tests/pipeline.rs`

**Interfaces:**
- Consumes: nothing.
- Produces: `pub enum LayoutBackend { Orthogonal, GraphvizDot }` (re-exported at `crate::LayoutBackend` via `pub use application::options::*`), `Options::layout: LayoutBackend`. Later tasks match on these names.

- [ ] **Step 1: Write the failing tests in `tests/pipeline.rs`**

```rust
#[cfg(not(feature = "dot-engine"))]
#[test]
fn dot_backend_without_feature_is_diagnostic() {
    let mut options = Options::default();
    options.layout = LayoutBackend::GraphvizDot;
    let err = Pipeline::new(
        vec![SourceDocument::new("x", "@startuml\nA -> B\n@enduml")],
        options,
    )
    .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
    assert!(err.message.contains("dot-engine"));
}

#[test]
fn default_backend_is_orthogonal() {
    assert_eq!(Options::default().layout, LayoutBackend::Orthogonal);
}
```

Check `Diagnostic`'s actual field names (`code`/`message` or accessor methods) and adapt the assertions; the pinned expectations are: code `UnsupportedFeature`, message mentions `dot-engine`.

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --test pipeline dot_backend default_backend`
Expected: compile error — `LayoutBackend` and `Options::layout` do not exist.

- [ ] **Step 3: Add the feature and the option**

In `Cargo.toml`: `dot-engine = ["dep:graphviz-pure"]` under `[features]`; `graphviz-pure = { version = "=1.2.0", optional = true }` under `[dependencies]`. Run `cargo check` to resolve the lockfile. If `graphviz-pure` 1.2.0 is not fetchable or its MSRV exceeds 1.91, stop and report — do not substitute a version.

In `src/application/options.rs`, add the enum and the field:

```rust
/// Layout backend for graph families.
///
/// Added before 1.0; exhaustive matches need an arm. `GraphvizDot` requires the
/// `dot-engine` feature; selecting it without the feature returns an
/// `UnsupportedFeature` diagnostic instead of failing to compile, so embedders
/// can branch on it. Struct literals of `Options` must set `layout` or use
/// `..Options::default()` (the repo's documented pattern).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutBackend {
    /// The measured orthogonal engine in `graph_core`. The default.
    #[default]
    Orthogonal,
    /// The `graphviz-pure` Graphviz engine; requires the `dot-engine` feature.
    GraphvizDot,
}
```

and `pub layout: LayoutBackend,` on `Options`. `Options` derives `Default`, and every existing literal in the repo uses `..Options::default()` or `Options::default()`, so no existing call site changes.

- [ ] **Step 4: Add the no-feature diagnostic in `Pipeline::new`**

In `src/application/pipeline.rs`, inside `Pipeline::new`, after the existing validation:

```rust
#[cfg(not(feature = "dot-engine"))]
if options.layout == LayoutBackend::GraphvizDot {
    return Err(Diagnostic::new(
        DiagnosticCode::UnsupportedFeature,
        "dot-engine layout backend is not compiled in; rebuild with --features dot-engine",
    ));
}
```

With the feature enabled, `Pipeline::new` accepts the request; layout-stage dispatch lands in Task 2.

- [ ] **Step 5: Run to verify pass**

Run: `cargo test --test pipeline` (no features — exercises the diagnostic test) and `cargo test --features dot-engine --test pipeline` (feature present — diagnostic test is skipped, default test passes).
Expected: PASS in both configurations.

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock src/application/options.rs src/application/pipeline.rs tests/pipeline.rs
git commit -m "feat: add dot-engine feature and layout backend option"
```

### Task 2: Geometry interface, output-preserving refactor, dot dispatch stubs

**Files:**
- Create: `src/layout/geometry.rs`
- Modify: `src/layout/mod.rs` (declare `pub(crate) mod geometry;`)
- Modify: `src/layout/graph.rs`, `src/layout/state.rs`, `src/layout/component.rs`, `src/layout/object.rs`, `src/layout/usecase.rs`, `src/layout/c4.rs`
- Modify: `src/application/pipeline.rs` (pass backend in `layout()`)
- Test: `src/layout/geometry.rs` (unit), `tests/pipeline.rs`

**Interfaces:**
- Consumes: `LayoutBackend` (Task 1), `GraphGeometry`/`EdgeGeometry` (`graph_core`), `GroupGeometry` (`graph_groups`), `GraphDirection`, `Limits`, `Point`, `Bounds`.
- Produces: `Route`, `PlacedEdge`, `PlacedCluster`, `PlacedGraph`, `from_directed`, `from_grouped` in `crate::layout::geometry`; the six family `layout` functions gain a trailing `backend: LayoutBackend` parameter. Task 7's dot engine produces `PlacedGraph`; family renderers never touch either engine's internals.

- [ ] **Step 1: Record the snapshot baseline**

Run:
```bash
cargo build --features cli
rm -rf /tmp/snap-before && tools/svg_snapshot.sh target/debug/plantuml-rs /tmp/snap-before
```
Expected: manifest written; note the manifest hash. This baseline is compared after every layout-touching task.

- [ ] **Step 2: Write the failing unit tests in `src/layout/geometry.rs`** (create the file with the module and tests; implementation comes next)

Tests pin: `from_directed` maps `EdgeGeometry.points` to `Route::Polyline` and carries `label`/`from_label`/`to_label` through; `from_directed` yields empty `clusters`; `from_grouped` maps each `GroupGeometry` to a `PlacedCluster { bounds, header }` preserving order.

- [ ] **Step 3: Run to verify failure**

Run: `cargo test --lib geometry`
Expected: FAIL (adapters undefined).

- [ ] **Step 4: Implement `src/layout/geometry.rs`**

```rust
pub(crate) enum Route {
    Polyline(Vec<Point>),
    Spline { start: Point, segments: Vec<[Point; 3]> },
}
pub(crate) struct PlacedEdge {
    pub route: Route,
    pub label: Option<Bounds>,
    pub from_label: Option<Bounds>,
    pub to_label: Option<Bounds>,
}
pub(crate) struct PlacedCluster {
    pub bounds: Bounds,
    pub header: Bounds,
}
pub(crate) struct PlacedGraph {
    pub nodes: Vec<Bounds>,
    pub clusters: Vec<PlacedCluster>,
    pub edges: Vec<PlacedEdge>,
}
pub(crate) fn from_directed(g: &GraphGeometry) -> PlacedGraph { /* clusters empty */ }
pub(crate) fn from_grouped(g: &GraphGeometry, frames: &[GroupGeometry]) -> PlacedGraph { }
```

- [ ] **Step 5: Run to verify pass**

Run: `cargo test --lib geometry` — Expected: PASS.

- [ ] **Step 6: Refactor `src/layout/graph.rs` to the interface**

Change the signature to `pub(crate) fn layout(c: &ClassDiagram, title: Option<&str>, m: &text::TextLayout<'_, impl TextMeasurer>, limits: &Limits, backend: LayoutBackend) -> Result<Scene, Diagnostic>`. At the top of the function body:

```rust
match backend {
    LayoutBackend::GraphvizDot => {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "dot-engine layout is not yet implemented for this diagram family",
        ));
    }
    LayoutBackend::Orthogonal => {}
}
```

Then adapt the existing orthogonal body: replace `geometry.nodes`/`edge.points`/`edge.label` consumption with the `PlacedGraph` produced by `from_directed` / `from_grouped`, and `Route::Polyline(points)` → the existing `scene.line(points, dashed)` calls. Every push, owner mapping and constant stays identical.

- [ ] **Step 7: Repeat Step 6 for `state.rs`, `component.rs`, `object.rs`, `usecase.rs`, `c4.rs`**

Each file: same signature change, same stub, same `PlacedGraph` adaptation of its existing `layout_geometry_directed` / `layout_grouped` consumption. Mechanical; no behavior change.

- [ ] **Step 8: Pass the backend through `pipeline.rs`**

In `Pipeline::layout`, pass `self.options.layout` as the new trailing argument to the six graph-family calls (`graph`, `state`, `component`, `object`, `usecase`, `c4`). `sequence`, `activity` and `tree` (mind map) calls are unchanged — those families ignore the backend.

- [ ] **Step 9: Add the dispatch tests to `tests/pipeline.rs`**

Gated `#[cfg(feature = "dot-engine")]` — without the feature, Task 1's `Pipeline::new` diagnostic fires first:

```rust
#[cfg(feature = "dot-engine")]
#[test]
fn sequence_ignores_dot_backend() {
    // sequence diagram, Options::default() vs Options{layout: GraphvizDot, ..}
    // -> identical SVG bytes in both configurations
}
```

And `dot_backend_stub_diagnostic` (same gate) — class diagram with `GraphvizDot` returns `UnsupportedFeature` with the not-yet-implemented message from the layout stage.

- [ ] **Step 10: Run the full test suite and the snapshot gate**

Run:
```bash
cargo test && cargo test --all-features && cargo test --no-default-features
cargo build --features cli
rm -rf /tmp/snap-after && tools/svg_snapshot.sh target/debug/plantuml-rs /tmp/snap-after
diff /tmp/snap-before/manifest.sha256 /tmp/snap-after/manifest.sha256 && echo IDENTICAL
```
Expected: all tests PASS in every feature configuration; `diff` prints `IDENTICAL` (zero changed SVG bytes).

- [ ] **Step 11: Commit**

```bash
git add src/layout/ src/application/pipeline.rs tests/pipeline.rs
git commit -m "refactor: route graph families through a shared geometry interface"
```

### Task 3: Bézier scene primitive, SVG emission, tangent-aware arrowheads

**Files:**
- Modify: `src/domain/scene.rs` (`Primitive` enum, `Primitive::bounds`, unit tests)
- Modify: `src/adapters/svg.rs` (emission match, unit tests)
- Modify: `src/layout/mod.rs` (`head_tangent`, `diamond_tangent`, unit tests)

**Interfaces:**
- Consumes: `Primitive`, `Scene`, `Point`, `Bounds`, existing `head`/`diamond` in `layout/mod.rs`.
- Produces: `Primitive::Bezier { start: Point, segments: Vec<[Point; 3]>, dashed: bool }` (documented as a breaking exhaustive-match addition, matching the repo's `FontWeight`/`Owner` doc style); `pub(crate) fn head_tangent(scene: &mut Scene, tip: Point, tangent: Point, filled: bool) -> Result<(), Diagnostic>` and `pub(crate) fn diamond_tangent(...)` with the same signature shape. Task 7 uses these to draw spline arrowheads. The existing chord-based `head`/`diamond` keep their exact geometry and bytes.

- [ ] **Step 1: Write the failing tests**

In `src/domain/scene.rs` tests: `Bezier` bounds equal the control hull (bbox of `start` plus every segment point); a `Bezier` beyond `limits.primitives` is rejected like any primitive.

In `src/adapters/svg.rs` tests: a `Bezier` scene emits a `<path>` whose `d` starts with `M x,y` followed by one `C` command per segment with six numbers each; `dashed: true` emits the same dash attributes the existing `Polyline` arm uses (read the current dash handling and mirror it exactly); `fill="none"`.

In `src/layout/mod.rs` tests: `head_tangent`/`diamond_tangent` with `tangent` equal to a normalized chord direction produce the same polygon points as the existing `head`/`diamond` (regression guard); with a rotated tangent the polygon rotates by the same angle (assert a representative point).

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --lib scene::tests svg::tests layout::tests`
Expected: FAIL (variant and helpers do not exist).

- [ ] **Step 3: Implement**

`Primitive::Bezier` variant with the doc comment pinned in the spec ("A cubic Bézier route. `start` is the first point; each entry in `segments` is one `C` command's three control points. Added before 1.0; exhaustive matches need a new arm."). `Primitive::bounds` arm: union of `start` and all segment points' bbox.

`svg.rs`: `Primitive::Bezier` arm emitting `<path d="M{start} C{c1} {c2} {end} ...">`; every other attribute mirrors the `Polyline` arm (stroke, width, dash).

`layout/mod.rs`: `head_tangent`/`diamond_tangent` copy the existing `head`/`diamond` geometry but orient by `tangent` (angle = `tangent.y.atan2(tangent.x)`) instead of the chord. No change to `head`/`diamond`.

- [ ] **Step 4: Run to verify pass**

Run: `cargo test --lib && cargo test --all-features --lib && cargo test --no-default-features --lib`
Expected: PASS in all configurations.

- [ ] **Step 5: Commit**

```bash
git add src/domain/scene.rs src/adapters/svg.rs src/layout/mod.rs
git commit -m "feat: add bezier scene primitive and tangent-aware arrowheads"
```

### Task 4: Font-metrics table generated from the bundled Liberation Sans

**Files:**
- Create: `tools/gen_font_metrics.py`
- Create: `src/layout/font_metrics.rs` (generated; committed)
- Modify: `src/layout/mod.rs` (declare `pub(crate) mod font_metrics;`)
- Modify: `assets/fonts/LICENSE` (derivation note)

**Interfaces:**
- Consumes: `assets/fonts/LiberationSans-{Regular,Bold,Italic}.ttf` (bundled, OFL-1.1).
- Produces: `src/layout/font_metrics.rs` with `pub(crate) struct AnchorMetrics { pub width: f64, pub ascent: f64, pub descent: f64, pub line_gap: f64 }` and `pub(crate) fn measure(text: &str, size: f64) -> AnchorMetrics` measuring with the Regular anchor face. Task 6's DOT emission and Task 7's label anchors use `measure`.

- [ ] **Step 1: Write the failing unit tests in `src/layout/font_metrics.rs`**

Create the file with tests only (the generator produces the tables next). Tests:
- `anchor_width_matches_font_units`: for a pinned string (e.g. `"hello"`), `measure(text, 14.0).width` equals `Σ advance_units × 14.0 / upem` with the advance constants extracted from `LiberationSans-Regular.ttf` and pinned as test constants (upem is 2048 for Liberation Sans; assert it).
- `vertical_metrics_scale_with_size`: ascent/descent/line_gap scale linearly with `size`.
- `missing_glyph_falls_back`: a codepoint absent from the Regular cmap (e.g. `'\u{0E01}'`) measures `upem / 2 × size / upem` wide — the same fallback `BundledFont` uses; record in `EVIDENCE.md` later whether the reference bounder agrees (Task 5).
- `measure_is_deterministic`: two calls return identical values.

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --lib font_metrics`
Expected: FAIL (tables and `measure` do not exist).

- [ ] **Step 3: Write `tools/gen_font_metrics.py`**

The script reads the three bundled TTFs (pure-Python TTF parsing or a committed one-shot extraction; no new runtime dependency) and writes `src/layout/font_metrics.rs`:
- Per face: `upem`, `ascent`, `descent`, `line_gap` (hhea values) as font-unit constants, and a block-compressed table of u16 advances — one 256-entry row per codepoint block present in the face's cmap, BMP only.
- Generated Rust: `pub(crate) fn measure(text: &str, size: f64) -> AnchorMetrics` computing `width = Σ advance × size / upem` with no intermediate rounding, no kerning, no ligatures; missing glyph → `upem / 2` fallback; `ascent`/`descent`/`line_gap` = face constants × `size / upem`.
- Bold and Italic tables are generated too (all three bundled faces), but `measure` uses Regular only — the anchor convention; the spec records this.
- The script is deterministic: same TTFs → byte-identical output.

- [ ] **Step 4: Generate and verify**

Run: `python3 tools/gen_font_metrics.py && cargo test --lib font_metrics`
Expected: `font_metrics.rs` written; tests PASS. Then run the generator a second time and `git diff --stat src/layout/font_metrics.rs` — expected: no change (determinism).

- [ ] **Step 5: Record the derivation in `assets/fonts/LICENSE`**

Add a short note: the metrics table in `src/layout/font_metrics.rs` is derived data (advances and vertical metrics) generated from the bundled Liberation Sans faces; it is not an OFL Modified Version; the reserved name "Liberation" is unchanged.

- [ ] **Step 6: Commit**

```bash
git add tools/gen_font_metrics.py src/layout/font_metrics.rs src/layout/mod.rs assets/fonts/LICENSE
git commit -m "feat: add font metrics table generated from bundled liberation sans"
```

### Task 5: Reference toolchain, corpus check, first fixtures

**Files:**
- Create: `tools/dot_engine_reference/ReferenceDriver.java`
- Create: `tools/dot_engine_reference.py`
- Create: `tests/reference/dot-engine/EVIDENCE.md`
- Create: `tests/reference/dot-engine/probe-class.puml`, `probe-class.dot`, `probe-class.json`, `probe-class.svg`
- Modify: `tests/svg.rs`, `tests/layout_quality.rs`, `tests/scene_owners.rs`, `tools/svg_snapshot.sh` (exclude `tests/reference/dot-engine/` from the orthogonal walkers)

**Interfaces:**
- Consumes: repo-root `plantuml.jar` (downloaded before this plan; verify its hash first — Step 1), `font_metrics::measure` (Task 4), `graphviz-pure` (Task 1 feature), local `dot` (Homebrew 16.1.2, pinned via `GRAPHVIZ_DOT`).
- Produces: the fixture convention (`<name>.puml` input, `<name>.dot` reference svek DOT, `<name>.json` reference geometry, `<name>.svg` reference SVG) and `EVIDENCE.md` that Tasks 6–7 and all parity tests read. Also the walker exclusions that keep dot-mode fixtures out of the orthogonal quality corpus.

- [ ] **Step 1: Verify the jar and pin the environment**

Run: `shasum -a 256 plantuml.jar` — must equal `e9bc9e6b2eb715e8c0c929f3dcb5fc1923be13f37599b09c293c66d354e88686`; `java -jar plantuml.jar -version` — must report `1.2026.10 / a00edda`. Record `dot -V` output, the resolved `dot` binary SHA-256 (`GRAPHVIZ_DOT` or PATH), and `java -version` in `tests/reference/dot-engine/EVIDENCE.md`. If the hash or version mismatches, stop and report.

- [ ] **Step 2: Verify the `graphviz-pure` API surface**

Inspect the fetched crate (source in the cargo registry or `cargo doc`): confirm the actual names and signatures for DOT parsing, layout (`LayoutEngine::Dot`), rendering, and its limits struct. The spec names them `parse_dot`, `layout_graph`, `render_graph`, `Limits`; if reality differs, record the actual API in `EVIDENCE.md` — Tasks 6–7 code against the real names.

- [ ] **Step 3: Probe the driver seam for `StringBounderEmbeddedFont`**

The bounder is selected by `FileFormat.getDefaultStringBounder` only for TeaVM C builds; on a plain JVM the reference pipeline measures with AWT (macOS system metrics here — wrong font) or the `--svg-vega` byte table (coarse; mis-measures styled text — rejected). Find, within a bounded probe, a way to pass `new StringBounderEmbeddedFont(FileFormat.SVG)` into the svek pipeline (`DotStringFactory.getSvg` takes a `StringBounder` — trace who supplies it and whether a seam exists: constructor, setter, `FileFormatOption`, system property). If no seam exists, fall back to a containerized JVM configured so AWT resolves the logical sans font to Liberation Sans, and record the mechanism in `EVIDENCE.md`. Do not modify the jar.

- [ ] **Step 4: Implement `ReferenceDriver.java`**

Compiles against the jar (`javac -cp plantuml.jar`). For one input file it emits, to stdout or a directory: (a) the svek DOT string Java produced (capture rather than relying on the `-debugsvek` trace-file naming, which varies with basefile), and (b) the reference SVG rendered with the embedded-font bounder. Output format flags are explicit — this jar's CLI defaults to PNG.

- [ ] **Step 5: Implement `tools/dot_engine_reference.py`**

For each input `.puml`: run the driver (jar hash re-verified, `GRAPHVIZ_DOT` pinned), write `<name>.puml` (copy), `<name>.dot` (reference DOT), `<name>.svg` (reference SVG), and `<name>.json` extracted from the reference SVG geometry: node boxes (`x`,`y`,`width`,`height` per entity rect), cluster boxes, edge splines (start + `C` control-point triples parsed from `<path d="... C ...">`), and label anchors (text positions). Append to `EVIDENCE.md`: inputs, jar/dot/JDK versions and hashes, bounder mechanism, driver revision, generation date. The script is a development tool; it is never invoked by `cargo test`.

- [ ] **Step 6: Cross-check the metrics table against the reference bounder**

Have the driver emit measured widths for a fixed probe string set (ASCII, accents, a bold label). Compare against `font_metrics::measure` output (one-off comparison script or temporary test). Record the maximum delta in `EVIDENCE.md`. Any delta above 0.001 units means the table or the formula is wrong — fix before proceeding.

- [ ] **Step 7: Run the `graphviz-pure` corpus check**

For every DOT in the corpus (the probe-class trace plus the DOT traces of the four acceptance inputs from Task 7's fixture list — generate them with the driver now): render each through `graphviz-pure` and through the pinned `dot -Tsvg`, extract node boxes and spline control points from both, and compare. The harness shape is the implementer's choice (temporary bin, example, or script) but must be reproducible from `EVIDENCE.md`. **Any difference stops the work and is reported, not worked around** (spec slice 0). Record the result. Remove any ad-hoc harness artifacts afterward.

- [ ] **Step 8: Exclude dot-engine fixtures from the orthogonal walkers**

`tests/svg.rs` (`graph_reference_fixtures_render_natively_with_escaped_labels`), `tests/layout_quality.rs` (`reference_fixtures`), `tests/scene_owners.rs` (walk) and `tools/svg_snapshot.sh` (find) all scan `tests/reference/**`. Add an exclusion for the `tests/reference/dot-engine/` subdirectory in each — dot-mode fixtures are not orthogonal-quality fixtures. Verify: `cargo test --test svg --test layout_quality --test scene_owners` still passes and the fixture count drops accordingly.

- [ ] **Step 9: Generate and commit the first fixture**

Run the tool for `probe-class.puml` (the minimal `A : hello` / `B : world` / `A --> B` probe). Commit the four fixture files plus `EVIDENCE.md`. Run the snapshot gate (`tools/svg_snapshot.sh` before/after — unchanged, since default mode ignores the new directory).

- [ ] **Step 10: Commit**

```bash
git add tools/ tests/reference/dot-engine/ tests/svg.rs tests/layout_quality.rs tests/scene_owners.rs
git commit -m "chore: add dot-engine reference toolchain and first fixtures"
```

### Task 6: Class DOT emission

**Files:**
- Create: `src/layout/dot_engine/mod.rs` (declared `#[cfg(feature = "dot-engine")]` from `src/layout/mod.rs`)
- Create: `src/layout/dot_engine/class.rs`
- Modify: `src/layout/mod.rs`

**Interfaces:**
- Consumes: `ClassDiagram` (model), `font_metrics::measure` (Task 4), the probe findings recorded in `EVIDENCE.md` (Task 5): Java's class-box sizing conventions, node uid scheme, graph attribute values.
- Produces: `pub(crate) fn emit(model: &ClassDiagram) -> Result<String, Diagnostic>` in `dot_engine::class` — the svek DOT string for a class diagram; and `pub(crate) fn normalize_dot(dot: &str) -> String` in `dot_engine::mod` (the equality allowlist: `digraph` name and the incrementing color-index counter). Task 7's parity tests compare `emit` output against `<name>.dot` after `normalize_dot`.

- [ ] **Step 1: Probe Java's class-box sizing and attribute set**

From the Task 5 probe trace (`probe-class.dot`: `sh0006 [shape=rect,label="",width=0.627523,height=0.895671,...]`, graph attrs `nodesep=0.486111`, `ranksep=0.833333`, `remincross=true`, `searchsize=500`) and the reference SVG rects: derive (a) the uid numbering rule, (b) how Java computes node width/height for a plain class box (name compartment, member rows, paddings — the `WIDTH`/`HEIGHT` inch values at `%6.6f` precision are the acceptance target), (c) the color-index counter behavior, and (d) the exact edge-attribute set per relation kind — `arrowhead`, `tailport`, `headport`, `constraint` — because they change spline clip points. Probe with the jar on the four acceptance inputs plus stereotype variants; do not assume. Record findings in `EVIDENCE.md`.

- [ ] **Step 2: Write the failing unit tests in `dot_engine::class`**

`emit` for a fixed two-class model with one relation produces the pinned expected DOT string (inline in the test), covering: `digraph` header, the four graph attributes, node lines in `shNNNN [shape=rect,label="",width=...,height=...,color="..."]` form, edge lines with `arrowtail=none,arrowhead=none,minlen=1`, no `newrank`, no arrowhead attributes, no labels. `emit` with `left to right direction` emits `rankdir=LR`. `emit` with a package emits `subgraph cluster_N`. `emit` with a note returns `UnsupportedFeature` (notes land in the spec's slice 8). Sizes come from `font_metrics::measure` at the class font size.

- [ ] **Step 3: Run to verify failure**

Run: `cargo test --features dot-engine --lib dot_engine`
Expected: FAIL.

- [ ] **Step 4: Implement `emit`**

Mirror the probe-confirmed attribute set exactly. Node sizes: measured compartment layout using `font_metrics::measure` with Java's padding conventions from Step 1, converted with `SvekUtils.pixelToInches` semantics: `format!("{:.6}", pixel / 72.0)` with `Locale::ROOT` formatting (no thousands separators, fixed 6 decimals). Deterministic ordering: nodes and edges in model source order. The `normalize_dot` allowlist normalizes only the digraph name and color-index counter; everything else compares exactly.

- [ ] **Step 5: Run to verify pass**

Run: `cargo test --features dot-engine --lib dot_engine` and `cargo test --lib dot_engine` (no feature — module absent, trivially green) and `cargo clippy --features dot-engine --all-targets -- -D warnings`.
Expected: PASS.

- [ ] **Step 6: Commit**

```bash
git add src/layout/dot_engine/ src/layout/mod.rs
git commit -m "feat: emit svek dot strings for class diagrams"
```

### Task 7: Class geometry extraction, scene mapping, parity tests

**Files:**
- Modify: `src/layout/dot_engine/class.rs` (extraction + mapping)
- Modify: `src/layout/graph.rs` (replace the Task 2 stub in the dot arm)
- Create: `tests/dot_engine.rs`
- Create fixtures: `tests/reference/dot-engine/class-*.puml/.dot/.json/.svg` for `classes`, `class-packages`, `class-routing`, `cyclic-classes`, plus `class-accents` (non-ASCII labels)

**Interfaces:**
- Consumes: `dot_engine::class::emit` + `normalize_dot` (Task 6), `graphviz-pure` real API (Task 5 Step 2), `Route::Spline` / `PlacedGraph` (Task 2), `Primitive::Bezier` + `head_tangent`/`diamond_tangent` (Task 3), `font_metrics::measure` (Task 4), fixtures (Task 5 convention).
- Produces: `pub(crate) fn layout(model: &ClassDiagram, title: Option<&str>, m: &text::TextLayout<'_, impl TextMeasurer>, limits: &Limits) -> Result<Scene, Diagnostic>` in `dot_engine::class`; `graph.rs`'s dot arm calls it. `tests/dot_engine.rs` is the feature-gated parity suite later family slices extend.

- [ ] **Step 1: Generate the acceptance fixtures**

Copy `examples/diagrams/{classes,class-packages,class-routing,cyclic-classes}.puml` into `tests/reference/dot-engine/` as `class-classes.puml` etc. (self-contained copies; no includes), add `class-accents.puml` with accented class and member labels. Run `tools/dot_engine_reference.py` to produce `.dot`/`.json`/`.svg` for each. Commit.

- [ ] **Step 2: Write the failing tests**

In `tests/dot_engine.rs` (file-level gate `#![cfg(feature = "dot-engine")]`; it links the library through the public API only):
- `geometry_equality` — for each fixture: render with `GraphvizDot`, parse our SVG and `<name>.svg` with `roxmltree` (dev-dependency already present): entity rects, cluster frames, spline `C` control points, label anchor positions, and arrowhead polygon points all equal within 0.01 units.
- `dot_mode_is_deterministic` — render each fixture twice; byte-identical SVG.
- `dot_mode_accent_labels` — `class-accents` renders without panic and passes the geometry tier.
- `dot_mode_respects_limits` — a generated 10,000-node class graph with `GraphvizDot` returns a diagnostic (limit exceeded) or renders, and never panics; `Limits` bridging: map `options.limits.source_bytes` and `elements` onto `graphviz_pure::Limits` (real field names from Task 5 Step 2); record the mapping in `EVIDENCE.md`.

In `src/layout/dot_engine/class.rs` (unit tests — integration tests cannot reach `pub(crate)`):
- `fixture_dot_equality` — for each fixture: `emit` the model, apply `normalize_dot`, compare byte-for-byte against `<name>.dot` read from `tests/reference/dot-engine/` via `CARGO_MANIFEST_DIR`.

Default-mode byte-identity is not a test: it is the `tools/svg_snapshot.sh` gate in Step 7, which catches any leak of the dot arm into the default path.

- [ ] **Step 3: Run to verify failure**

Run: `cargo test --features dot-engine --test dot_engine`
Expected: FAIL (geometry extraction and mapping do not exist).

- [ ] **Step 4: Implement extraction**

In `dot_engine::class::layout`: emit the DOT (Task 6), parse with `graphviz-pure`, lay out with the Dot engine, render. Geometry source: `plain-ext` per the spec; confirm it carries node boxes, cluster boxes, spline control points and label anchors for these fixtures — if any value is absent, fall back to `svg` parsing and record the choice in `EVIDENCE.md`. Build a `PlacedGraph` with `Route::Spline` edges. Map `Options::limits` → `graphviz_pure::Limits`; map `GraphvizError` → `Diagnostic` with existing codes; user input must not panic.

- [ ] **Step 5: Implement scene mapping**

Node boxes → `Primitive::Rect`/`RoundedRect` (radius probed from the reference SVG for `style=rounded` nodes); cluster frames → `Primitive::Package` with header text; spline routes → `Primitive::Bezier`; arrowheads/diamonds → `head_tangent`/`diamond_tangent` at the spline's terminal tangent, with the exact hollow-head and diamond geometry probed from the reference SVGs (record in `EVIDENCE.md`); labels → `Primitive::Text` at extracted anchor positions, measured with `font_metrics::measure`. Title handling mirrors the orthogonal path (`text::draw_title`, `Owner::Title`). Every primitive carries the same `Owner` mapping as the orthogonal path (`with_owner` per node/group/edge/label); `Scene::push` limit checks apply unchanged. Notes remain `UnsupportedFeature` until slice 8.

- [ ] **Step 6: Wire the class dot arm**

In `graph.rs`, replace the Task 2 stub's `GraphvizDot` arm with a call to `dot_engine::class::layout`. The `#[cfg(not(feature = "dot-engine"))]` path is unchanged (Task 1's diagnostic fires first at `Pipeline::new`).

- [ ] **Step 7: Run the parity suite and the gates**

Run:
```bash
cargo test --features dot-engine --test dot_engine
cargo test --all-features && cargo test --no-default-features
cargo build --features cli
rm -rf /tmp/snap7 && tools/svg_snapshot.sh target/debug/plantuml-rs /tmp/snap7
diff /tmp/snap-before/manifest.sha256 /tmp/snap7/manifest.sha256 && echo IDENTICAL
```
Expected: all parity tests PASS; snapshot identical to the Task 2 baseline. Then the visual tier: `rsvg-convert` each dot-mode fixture SVG side by side with its `reference.svg`; record findings in `EVIDENCE.md`.

- [ ] **Step 8: Commit**

```bash
git add src/layout/dot_engine/ src/layout/graph.rs tests/dot_engine.rs tests/reference/dot-engine/
git commit -m "feat: lay out class diagrams with the dot engine backend"
```

### Task 8: `--layout` CLI flag

**Files:**
- Modify: `src/cli/args.rs`, `src/cli/run.rs`
- Test: `tests/cli.rs`

**Interfaces:**
- Consumes: `LayoutBackend` (Task 1), `Options::layout`.
- Produces: the `--layout` flag: `orthogonal` (default) or `dot`; unknown values are usage errors (exit 2), consistent with `unknown_flags = "error"`.

- [ ] **Step 1: Write the failing tests in `tests/cli.rs`**

```rust
#[cfg(not(feature = "dot-engine"))]
#[test]
fn layout_flag_dot_without_feature_is_diagnostic() {
    let result = run(&["--diagnostics".as_ref(), "json".as_ref(), "--layout".as_ref(), "dot".as_ref()], INPUT_CLASS);
    assert_eq!(result.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert_eq!(v["code"], "UnsupportedFeature");
}

#[cfg(all(feature = "cli", feature = "dot-engine"))]
#[test]
fn layout_flag_dot_renders_with_bezier_paths() {
    let result = run(&["--layout".as_ref(), "dot".as_ref()], INPUT_CLASS);
    assert!(result.status.success());
    let svg = String::from_utf8_lossy(&result.stdout);
    assert!(svg.contains(" C "), "dot-mode class edges should be Béziers");
}

#[test]
fn layout_flag_rejects_unknown_values() {
    assert_eq!(run(&["--layout".as_ref(), "bogus".as_ref()], INPUT_CLASS).status.code(), Some(2));
}

#[test]
fn layout_flag_orthogonal_matches_default() {
    // `--layout orthogonal` output == default output, byte-identical
}
```

`INPUT_CLASS` is a small class diagram inline (e.g. `"@startuml\nA\nB\nA <|-- B\n@enduml"`); the exact text is the implementer's choice as long as it renders in both modes.

- [ ] **Step 2: Run to verify failure**

Run: `cargo test --features cli --test cli layout`
Expected: FAIL (flag does not exist; unknown-flag error exit 2 for the wrong reason).

- [ ] **Step 3: Implement**

`args.rs`: add, following the existing `diagnostics` field pattern:

```rust
/// Layout backend for graph families.
#[usage(long, default = "orthogonal", choices("orthogonal", "dot"))]
pub layout: String,
```

`run.rs`: after `let options = Options::default();`, set `options.layout` from `args.layout` (`"dot"` → `LayoutBackend::GraphvizDot`, `"orthogonal"` → `LayoutBackend::Orthogonal`). Help text comes from the doc comment automatically.

- [ ] **Step 4: Run to verify pass**

Run: `cargo test --features cli --test cli` and `cargo test --features cli,dot-engine --test cli`.
Expected: PASS in both configurations.

- [ ] **Step 5: Commit**

```bash
git add src/cli/ tests/cli.rs
git commit -m "feat: add layout backend selection flag to cli"
```

### Task 9: Documentation records and the full gate

**Files:**
- Modify: `docs/compatibility.md`, `docs/dependencies.md`, `docs/graph-families.md`, `README.md`, `tests/reference/dot-engine/EVIDENCE.md`

**Interfaces:**
- Consumes: everything from Tasks 1–8.
- Produces: the maintained records the spec's global constraints require; the full-gate evidence.

- [ ] **Step 1: `docs/dependencies.md`**

Add: `graphviz-pure` 1.2.0 (exact pin, EPL-2.0, file-level weak copyleft, source-availability obligation, why it is optional); the font-metrics table derivation (OFL-1.1 Liberation Sans, derived data, not a Modified Version); the pinned reference jar (version, SHA-256) and the note that `docs/comparison-analysis.md`'s historical jar hash does not match the official release asset.

- [ ] **Step 2: `README.md`**

Record the `dot-engine` feature: what it does, that it is opt-in, and the EPL-2.0 dependency notice.

- [ ] **Step 3: `docs/compatibility.md`**

Add the dot-engine status line: opt-in backend via `Options::layout` / `--layout dot`; class family supported in this phase; other graph families return `UnsupportedFeature` until their slices land; non-graph families unaffected; parity claims scoped to the pinned jar, pinned `dot` build and anchor font.

- [ ] **Step 4: `docs/graph-families.md`**

Record dot-engine class timings against the orthogonal baseline in the existing table format, with the measurement method (warm library vs cold CLI, machine, build flags) per `AGENTS.md` evidence rules.

- [ ] **Step 5: Run the full gate**

From the repository root:
```bash
cargo fmt --check
cargo test --all-features
cargo test --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --manifest-path tests/consumer/Cargo.toml
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --features cli
git diff --check
```
Expected: all green. Use `--offline` only if the network is unavailable and deps are cached.

- [ ] **Step 6: Commit**

```bash
git add docs/ README.md tests/reference/dot-engine/EVIDENCE.md
git commit -m "docs: record dot-engine dependencies, licenses and compatibility"
```

## Completion boundary

After Task 9, plan 1 is complete: the dot backend exists, is opt-in, is proven against pinned references for the class family, and is selectable from the library and CLI. Do not start the state/component/object/use-case/C4/graph-notes slices until those plans are written from the pattern this plan's Tasks 5–7 establish (probe procedure, fixture convention, `EVIDENCE.md` recording). Stop conditions from the spec apply throughout: corpus-check mismatch halts the work; a construct that cannot be reproduced gets an explicit diagnostic, never a silently different layout; no ratchet is relaxed and no limit is removed to make a fixture pass.