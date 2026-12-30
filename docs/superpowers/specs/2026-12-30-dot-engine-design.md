# Dot engine: exact PlantUML graph geometry via graphviz-pure

Status: proposed specification for implementation. Nothing below is implemented.

Baseline: `2532c17` on `main`, clean tree. Read with [compatibility](../../compatibility.md), [layout quality](../../layout-quality.md), [comparison analysis](../../comparison-analysis.md) and [dependency decisions](../../dependencies.md).

## Purpose and why

PlantUML does not draw graph-family diagrams with its own layout. For class, object, component, deployment, state, use case and legacy activity it builds a DOT string, calls `dot -Tsvg`, parses the returned node boxes, cluster boxes and cubic Bézier splines, and only then draws every shape, arrowhead and text in Java (`svek/DotStringFactory`, `svek/GraphvizImageBuilder`, `svek/SvekResult`). Graphviz computes geometry; PlantUML renders.

Our orthogonal engine in `src/layout/graph_core.rs` reproduces neither half. `docs/comparison-analysis.md` measures the result: a median 2.16x PlantUML canvas area, orthogonal detours where PlantUML draws one short curve, cycles collapsed into a single row, and notes placed in a gap row instead of beside their target.

[`graphviz-pure`](https://github.com/graphviz-pure/graphviz-pure) 1.2.0 removes the reason this was rejected before. It is a pure-Rust, `#![forbid(unsafe_code)]`, no-C/no-FFI port of Graphviz 16.1.0 with the same output on every platform, byte-identical to C Graphviz on 2,595 of 2,595 stable corpus inputs when C uses the same portable math library. Its dependency tree is six crates plus `libm`. Its MSRV is 1.88, below our 1.91.

This spec adds that engine as a second, opt-in layout backend for the six graph families we already have (class, state, component, object, use case, C4) and for graph note placement.

## Approaches considered

**Dual engine (chosen).** Keep the orthogonal engine as the default and add `graphviz-pure` as a selectable backend. Preserves current latency (10.85 ms for `state-1000`, 14.32 ms for `component-1000`), every crossing/overlap/spacing/bend ratchet and all committed SVG bytes. Cost: two layout paths, and a geometry interface refactor so the family renderers are written once.

**Full replacement.** Switch the six families to `dot` unconditionally and retire `graph_core`, `graph_groups`, `graph_rank`, `graph_lanes`, `graph_skip_cost` and `graph_label_clear`. Simpler long term and parity by default, but it reverses the decided orthogonal policy in `docs/layout-quality.md`, invalidates the whole quality-gate suite (which assumes axis-aligned polylines), and makes large graphs roughly 10-100x slower: published `dot` timings are about 230 ms for a 1k-node DAG and 4.3 s at 5k nodes. Rejected.

**Ranking-only bridge.** Use `dot` for node and cluster placement, keep our orthogonal router for edges. Gets compact canvases and correct cycle handling without curves, but still changes every geometry baseline and can never match PlantUML's splines. Rejected: it pays the parity cost without delivering the parity claim.

## Goals

- Exact graph geometry for every dot-backed family: node boxes, cluster boxes, spline control points and label anchors equal to what PlantUML 1.2026.10 produces with the pinned Graphviz build and the pinned reference bounder.
- The claim verified by DOT equivalence: our emitted DOT equals Java's `svek.dot` for a pinned corpus. Since `graphviz-pure` reproduces C Graphviz output, equal DOT implies equal geometry, subject to the rounding rules in [Verification](#verification).
- Opt-in. Default behavior, default dependencies and every committed SVG byte unchanged.
- A reproducible measurement anchor: a font-metrics table generated from the bundled Liberation Sans faces, reproducing the pinned reference bounder's arithmetic, so label sizes are platform-independent.

## Non-goals

- Byte-identical SVG. No `textLength`, no PlantUML SVG emitter, no `<?plantuml ...?>` header, no `data-source-line`. Our own `SvgGenerator` stays the only output adapter. Reference SVGs carry `textLength`; the geometry tier ignores it.
- New families. Deployment, legacy activity and embedded `@startdot` are follow-up work once the backend is proven.
- New syntax in the six families. Direction hints (`-left->`), `together`, generics, component ports and use-case `include`/`extend` stay `UnsupportedFeature`. This backend changes layout, not the grammar.
- Font changes in parity mode. `Presentation::font_family` still controls the SVG `font-family`, but geometry is measured with the anchor face.
- Curve-aware equivalents of the orthogonal metric suite. Dot-mode routes are Béziers the polyline metrics in `tests/common/` do not recognize; dot-mode quality is proven by the exact-equality tiers and visual checks instead. Extending those metrics to curves is follow-up work.

## Anti-goals

- Changing any existing orthogonal-engine output byte.
- Copying PlantUML's GPL sources or its `UnicodeFontWidthSansSerif` byte table.
- Making `graphviz-pure` a default dependency, or bundling `graphviz-pure-raster` (which would add OFL-1.1 Tinos/Arimo/Cousine fonts).
- Any runtime dependency on Java, Graphviz, a browser or a network renderer.
- Relaxing an existing ratchet to make a parity fixture pass.

## Decided in brainstorming

| Decision | Outcome |
| --- | --- |
| Engine policy | Dual engine; orthogonal stays default |
| Parity bar | Exact geometry via DOT equivalence, not byte-identical SVG |
| Curved edges | In scope. Splines are part of exact geometry |
| Scope | The six dot-backed families plus graph notes, each specified separately, implemented as consecutive slices |
| Measurement anchor | Generate our own metrics table from the bundled Liberation Sans |
| Font flexibility | Unchanged for rendering; parity mode measures with the anchor face |
| Packaging | Opt-in Cargo feature `dot-engine` |
| Family order | class, state, component, object, use case, C4, graph notes |

## Resolved during review (2026-12-30)

Probing the environment and the pinned PlantUML sources settled several open points:

- **Pinned jar.** The official GitHub release asset `plantuml.jar` for v1.2026.10 (version string `1.2026.10 / a00edda`), SHA-256 `e9bc9e6b2eb715e8c0c929f3dcb5fc1923be13f37599b09c293c66d354e88686`, downloaded to repo-root `plantuml.jar` (gitignored). The hash recorded in `docs/comparison-analysis.md` (`142e5069…c2739d4`) does not match the official asset; that jar's provenance is unverifiable and it is not used. The historical comparison references stay as they are; new parity fixtures are generated fresh.
- **Reference bounder.** `StringBounderEmbeddedFont` — the Liberation Sans metrics bounder embedded in the jar — forced through a development driver. `FileFormat.getDefaultStringBounder` selects it only for TeaVM C builds; no CLI flag selects it on a plain JVM. Two alternatives were probed and rejected: `--svg-vega` (`SVG_DETERMINISTIC`, byte table `UnicodeFontWidthSansSerif`) is coarse against real metrics (±0.05-0.17 units per label) and mis-measures styled text (a title measured 115.15 against the committed reference's 134.6); default `-f svg` on this machine measures with macOS AWT metrics, not Liberation Sans. The committed references match real Liberation Sans fractional metrics, consistent with the 113.503-vs-113.50 finding in `docs/comparison-analysis.md`.
- **`newrank` retry.** The pinned jar does not retry: the `newrank=true` line is commented out in `DotStringFactory.java`. The retry logic landed upstream after 1.2026.10. Parity mode emits DOT without `newrank`, matching the pinned oracle; fixtures record upstream behavior as-is, including any edges the default ranking drops. Revisiting when upstream versions move is future work.
- **Graphviz pin.** Empirical, not nominal. `GraphvizVersionFinder`'s behavioral switches fire only for Graphviz 2.28/2.30/2.39/2.40 and vizjs, so 16.1.0 and 16.1.2 produce identical DOT text (both `v = 1601`). The remaining risk is binary layout differences, so slice 0 verifies `graphviz-pure` against the local `dot` 16.1.2 on the pinned corpus and stops on any mismatch. Reference generation pins the binary through `GRAPHVIZ_DOT` and records its version and hash.
- **Metrics table contents.** Fractional advances in font units plus per-face vertical metrics (ascent, descent, line gap), reproducing Java's `advance × size / upem` arithmetic with no intermediate rounding. The coarse integer-at-reference-size-16 convention of the rejected byte-table mode is not used.
- **Slice 7 acceptance.** DOT/geometry equality against pinned references plus visual inspection. The polyline metric suite stays the gate for default-mode output.
- **CLI.** A backend-selection flag is in scope (user decision), landing as its own slice after class.

## Global constraints

- Retain edition 2024, MSRV 1.91 and `unsafe_code = "forbid"`. `graphviz-pure` 1.2.0 declares MSRV 1.88 and also forbids unsafe, so neither moves.
- Pin `graphviz-pure` with an exact `=` requirement and record the version and lockfile entry in `docs/dependencies.md`. Its own implementation crates are pinned with `=` and carry no semver promise, so a facade bump is the only update path.
- `cargo test --no-default-features` and `cargo tree --no-default-features` must show no `graphviz-pure` crate. The feature is additive to the existing `cli` pattern.
- EPL-2.0 is weak file-level copyleft. Linking it does not relicense our MIT code, but the crate license notice, README and `docs/dependencies.md` must record the dependency, its license and the source-availability obligation. Do not modify `graphviz-pure` sources without an EPL-2.0-compliant contribution path.
- The metrics table is derived data from the bundled OFL-1.1 Liberation Sans faces, not a font file. It is not an OFL Modified Version, but `assets/fonts/LICENSE` and `docs/dependencies.md` must record that the table is derived from the bundled Liberation Sans faces and that the reserved name "Liberation" is unchanged.
- Bridge `Options::limits` into `graphviz_pure::Limits` using existing values only (input bytes, model element budget). Do not add a new public limits field. Map `GraphvizError` to a `Diagnostic` with the existing codes; user input must not panic.
- Charge model budgets before insertion, as today. Scene bounds and primitive limits still apply through `Scene::push`.
- Preserve source spans, include provenance and `Scene::owners`. Every dot-engine primitive keeps the same owner mapping the orthogonal engine uses today.
- Java PlantUML and the reference driver are development tools only: the GPL jar is used as a library by a dev script, never bundled, linked, or required by any test at runtime. Pin the jar version and hash and the JDK actually used in the evidence file; `docs/comparison-analysis.md`'s probes ran on OpenJDK 27 while this machine has JDK 21, so record which ran each fixture batch. Never at runtime, never in a Rust test dependency.

## Architecture

### Feature and option

Add `dot-engine = ["dep:graphviz-pure"]` to `Cargo.toml`. `default = []` and `cli` are unchanged.

Add a public `LayoutBackend` enum with `Orthogonal` (default) and `GraphvizDot`, and a `pub layout: LayoutBackend` field on `Options`. `Options` derives `Default`, so `Options::default()` keeps working, but explicit struct literals must set the field. Document the struct-literal impact as this repo documents `ClassDiagram::packages`.

Selecting `GraphvizDot` without the feature returns `DiagnosticCode::UnsupportedFeature` naming the missing feature. It must not fail to compile, so embedders can branch on it.

### CLI flag

After the class slice lands, expose backend selection on the CLI: a `--layout` flag taking `orthogonal` (default) or `dot`, following existing flag conventions (name final per those conventions). Unknown flags stay explicit errors. Help text and `tests/cli.rs` gain coverage; the flag is inert without the `dot-engine` feature and returns the same diagnostic the library returns.

### Geometry interface

Introduce a geometry result type that both engines produce: node boxes with shape kinds, cluster boxes with headers, and routes. Routes stay an enum today (`Orthogonal` polyline or `Spline` Bézier segments) so family renderers branch once, at draw time.

The six family renderers in `src/layout/{graph,state,component,object,usecase,c4}.rs`, plus `graph_notes.rs` for the notes slice, consume that interface instead of calling `layout_geometry_directed` / `layout_grouped` directly. **This refactor must be output-preserving.** `tools/svg_snapshot.sh` must show zero changed SVGs before any `graphviz-pure` code lands. That is slice 0's gate.

### New scene primitive

`Primitive` is exhaustive today, so adding a variant is a breaking change for downstream matches. Add:

```rust
/// A cubic Bézier route. `start` is the first point; each entry in `segments` is one `C`
/// command's three control points. Added before 1.0; exhaustive matches need a new arm.
Bezier {
    start: Point,
    segments: Vec<[Point; 3]>,
    dashed: bool,
},
```

`SvgGenerator` emits `<path d="M... C...">`. `Primitive::bounds()` uses the control hull, which is conservative and safe for the scene dimension check. Arrowheads and diamonds need the terminal tangent, not a chord: add a tangent-aware sibling of `layout::head` / `layout::diamond` that takes the first or last segment direction. Existing orthogonal call sites keep the chord-based helpers and their bytes. Reference SVGs confirm the shape of the problem: Java emits Bézier links (`<path d="M31.99,71.79 C31.99,90.08 …">`) with five-point `<polygon>` arrowheads computed from the spline tangent.

### DOT bridge

New module `src/layout/dot_engine/` with three parts:

1. **DOT emission.** Reproduces PlantUML's `svek` DOT string from a family model. Grounded in `SvekNode.appendShape` and probe evidence: simple nodes are emitted as `uid [shape=rect|octagon|hexagon|diamond|circle|ellipse|rect,style=rounded,label="",width=<inches>,height=<inches>,color=".."]` with sizes from `SvekUtils.pixelToInches` (`String.format(Locale.ROOT, "%6.6f", pixel / 72.0)`), and as `shape=plaintext` with a `label=<TABLE …>` when shielded or ported. Graph attributes observed in probe traces include `nodesep`, `ranksep`, `remincross` and `searchsize`; `rankdir=LR` for `left to right direction`. Clusters are `subgraph cluster_N`. Node uids follow PlantUML's `shNNNN` scheme. The pinned jar emits no `newrank` and no edge arrowheads (Java draws them). The exact per-shape and per-edge-kind attribute set is probed, not assumed — see [Left to the builder](#left-to-the-builder).
2. **Geometry extraction.** Call `graphviz_pure::parse_dot`, `layout_graph` with `LayoutEngine::Dot`, then `render_graph`. Primary geometry source is `plain-ext`; the class slice must confirm it carries node boxes, cluster boxes, spline control points and label anchors, and fall back to `svg` parsing if any value is absent. Record the choice.
3. **Scene mapping.** Boxes to `Rect`/`RoundedRect`/`Ellipse`/`Package`, routes to `Bezier`, labels to `Text`, with the existing `Owner` mapping preserved. Probe evidence confirms the interlock: DOT inch sizes map exactly to reference SVG rect widths (`0.694078 × 72 = 49.974`).

Family draw code keeps owning glyphs, stereotypes, visibility icons, note dog-ears, package tabs, component icons and lollipop circles. Graphviz supplies positions only.

### Font-metrics table

New `src/layout/font_metrics.rs`, generated by `tools/gen_font_metrics.py` from the three bundled Liberation Sans TTFs (`hmtx` advances, `hhea`/`OS/2` vertical metrics) and committed as Rust source. No runtime codegen, no new dependency, deterministic.

The table stores per-codepoint advances and per-face ascent, descent and line gap in font units (Liberation Sans upem 2048). Measurement code reproduces the pinned bounder's arithmetic exactly: width = advance_units × size / upem, no intermediate rounding, no kerning, no ligatures. In parity mode every label is measured with the anchor face's metrics regardless of requested style; how the pinned bounder handles bold and italic is probed and recorded (the rejected byte-table bounder measures styled text as regular).

The generator's output is cross-checked against the pinned bounder's measurements during slice 0, not against `UnicodeFontWidthSansSerif` — that table is GPL-derived and rejected as a source. Scaling does not use the reference-size-16 convention; it uses the font-unit formula above.

### Reference generation

A development driver — Java, using the jar as a library, orchestrated by `tools/dot_engine_reference.py` — produces pinned fixtures:

- **Jar.** Repo-root `plantuml.jar`, the official v1.2026.10 asset, hash as recorded above. Version banner verified.
- **Bounder.** The driver forces `StringBounderEmbeddedFont` through the jar's library API. `FileFormat` only selects it for TeaVM C builds, so this requires a driver seam; slice 0 confirms the seam exists. Fallback if infeasible: a containerized JVM configured so AWT resolves the logical font to Liberation Sans. Record which mechanism produced each fixture batch.
- **Graphviz.** The `dot` binary is pinned through `GRAPHVIZ_DOT` (system property or env var; both honored by `GraphvizRuntimeEnvironment`). Record `dot -V` output and the binary hash. Local baseline: 16.1.2 (20261121.0218) via Homebrew.
- **Flags.** Pass the output format explicitly: this jar's CLI defaults to PNG. `-debugsvek` writes the svek DOT next to the input (`<basename>_svek.dot`, or `svek.dot` when no basefile is set); the driver may also capture the DOT string directly.
- **Fixtures.** Committed under `tests/reference/dot-engine/`. The committed `examples/comparison/plantuml/` SVGs are historical comparison artifacts made with machine-dependent AWT metrics — they are not parity references.

### Verification

Three tiers, all committed under `tests/reference/dot-engine/`:

1. **DOT equality (required).** Our emitted DOT equals Java's `svek.dot` for the pinned corpus. Target byte equality for the full text. A small recorded allowlist covers non-geometry header fields observed to be environment- or state-dependent (the `digraph` name — probe observed `unix` — and the incrementing color-index counter); every geometry-relevant attribute is compared exactly. `WIDTH`/`HEIGHT` attributes target byte equality at `%6.6f` precision; any mismatch confined to the last decimal is investigated at the rounding boundary before the assertion is relaxed, never silently. This is the primary oracle: equal DOT plus `graphviz-pure`'s C-identical output implies equal geometry.
2. **Geometry equality (required).** Node boxes, cluster boxes, spline control points and label anchors extracted from the reference SVG equal ours exactly or within 0.01 units. `textLength` is ignored.
3. **Visual check (required per slice).** `rsvg-convert` rasterization inspected side by side with the PlantUML reference, findings recorded in the family document.

A construct whose DOT cannot be reproduced is out of scope for that slice and must produce an explicit `UnsupportedFeature`, never a silently different layout. Where Java's own rounding prevents equality, record the diff and the reason.

### Performance

Record dot-engine timings per family slice against the orthogonal baseline in the same table format as `docs/graph-families.md`. No dot-engine regression gate is added; it is opt-in and slower by nature. The default path must stay byte-identical and within the existing 20% regression tolerance.

## Slices

Each slice ships with failing-first regressions and ends with the full gate from `AGENTS.md` (library tests run under `--all-features` so dot-engine tests execute; `--no-default-features` and `cargo tree` prove the feature's absence).

### 0. Toolchain and refactor gate

- The output-preserving geometry interface refactor; `tools/svg_snapshot.sh` shows zero changed SVGs.
- `graphviz-pure` behind the new feature; corpus check against the local `dot` 16.1.2. Any fixture mismatch stops the work and is reported, not worked around.
- Font-metrics table generator plus cross-check against the pinned bounder.
- Reference driver (bounder seam confirmed or fallback chosen) and the first fixture pair.

### 1. Class

Geometry interface refactor plus the first dot-engine family. Node boxes for class, interface, abstract, enum and annotation with stereotype captions; relation routes with cardinality and label anchors; `package` and `namespace` as clusters; `rankdir=LR` for `left to right direction`.

The first family slice must also settle, by probing the jar with `-debugsvek`: the exact `arrowhead`, `tailport`, `headport` and `constraint` attributes PlantUML emits per node shape and edge kind, because they change spline clip points, and whether `plain-ext` carries every needed value.

Acceptance: `examples/diagrams/classes`, `class-packages`, `class-routing` and `cyclic-classes` produce exact DOT and geometry matches against pinned references — recorded as-is, including any edges the default ranking drops, since the pinned jar does not retry. Orthogonal SVGs byte-identical.

### 2. CLI flag

The `--layout` flag, help text and `tests/cli.rs` coverage, per [CLI flag](#cli-flag).

### 3. State

Composite states as nested clusters to the existing 16-level limit; choice, fork, join and end pseudostates; initial and final `[*]`; transition routes and labels. Region syntax, history and entry/exit stereotypes stay `UnsupportedFeature`.

Acceptance: `examples/diagrams/state` and `tests/reference/graph-families/state-*` fixtures match.

### 4. Component

Component boxes with the icon reserved in the header; lollipop interfaces as circles with the label anchor below; `package` clusters; link routes and labels. Interface bodies, ports and sockets stay `UnsupportedFeature`.

Acceptance: `examples/diagrams/components`, `component-packages` and `tests/reference/graph-families/component-*` match.

### 5. Object

Object boxes with field compartments; `map` tables; link routes with cardinality anchors. No diamonds, inheritance or packages, matching current syntax.

Acceptance: `examples/diagrams/objects` and `tests/reference/structural-expansion/object-*` match.

### 6. Use case

Ellipse nodes; actor figures; `rectangle` boundaries as clusters; link routes and labels. `include`/`extend` semantics, business variants and nested boundaries stay `UnsupportedFeature`.

Acceptance: `examples/diagrams/usecases`, `usecase-boundary` and `tests/reference/structural-expansion/usecase-*` match.

### 7. C4

Person, system, container and component shapes; `Enterprise_Boundary`, `System_Boundary`, `Container_Boundary` and `Boundary` as nested clusters; `Rel`, `Rel_Back` and `BiRel` routes with open arrowheads; legend placement. Deployment and dynamic libraries stay `UnsupportedFeature`.

Acceptance: `examples/diagrams/c4-context`, `c4-container`, `c4-component` and `tests/reference/c4/*` match.

### 8. Graph notes

Move note placement from the D8 gap row to same-row side placement using DOT ranks, for the existing `note left|right|top|bottom of Id` syntax and its block form. Floating notes, `note "x" as N`, notes on links and colors stay `UnsupportedFeature`. This slice changes all five note-bearing families at once, so it lands last.

Acceptance: note boxes sit on the same rank as their target on the requested side, proven by DOT/geometry equality against pinned references plus visual inspection; no `UnsupportedFeature` regressions in any example. The polyline crossing/overlap/spacing metrics remain the gate for default-mode output; curve-aware equivalents are follow-up work. The D8 deviation in `docs/compatibility.md` is removed for these forms.

## Order and completion boundary

Slice 0 (toolchain and refactor gate) first, then class, the CLI flag, state, component, object, use case, C4, graph notes. Stop when all slices pass their acceptance criteria and the full gate is green.

Do not extend syntax to chase an upstream example. Do not remove a limit to make a fixture pass. Do not claim complete PlantUML compatibility or image equivalence from DOT acceptance alone.

## Left to the builder

- The exact DOT attribute set PlantUML emits per node shape and edge kind, determined by probing the jar rather than assumed (simple-rect nodes are observed; shielded, ported and HTML-table variants are not).
- The driver seam for forcing `StringBounderEmbeddedFont` on a plain JVM, including how the bounder measures bold and italic; the containerized-AWT fallback trigger if the seam is infeasible.
- Exact agreement between our measurement arithmetic and the bounder's at `%6.6f` inch precision, verified against reference `WIDTH`/`HEIGHT` attributes.
- Whether `plain-ext` carries cluster boxes and label anchors, or `svg` parsing is required.
- The tangent-aware arrowhead helper's exact geometry for hollow inheritance heads and composition diamonds on curves.
- How `graphviz_pure::Limits` maps onto `Options::limits` for graph-size and input-byte caps, and whether a work cap is worth adding later.
- The DOT-equality allowlist: whether the `digraph` name and color-index counter are environment-dependent on the reference machine, and the final rounding/normalization rule if `pixelToInches` resists byte-for-byte reproduction.

## Verification limits

This spec claims exact graph geometry, not exact SVG. Text positions, `textLength`, fonts, colors, arrowhead shapes and the SVG document structure remain our own. Parity holds for the anchor font, the pinned jar (1.2026.10, hash above) and the pinned `dot` build verified in slice 0; a different font environment, a different Graphviz build, or a future PlantUML layout engine — upstream added a pure-Java graph-support backend after 1.2026.10 — invalidates it. `graphviz-pure` matches stock C on macOS on 2,474 of 2,594 inputs, the rest differing only through Apple's `libm`; the slice-0 corpus check against the local build, not the nominal 16.1.0 version, is what governs. Probe observation: legacy activity diagrams did not reach the svek/dot path in 1.2026.10 (no trace file written); that family stays deferred and orthogonal regardless.