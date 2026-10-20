# Native Rust PlantUML renderer

Status: initial design approved on 2026-10-20; updated to incorporate the user's CLI, embedding, and typestate guidance. The first sequence/class rendering milestone is implemented; the all-diagram target remains incomplete.

## Intent and constraints

The user requests a new Rust project that renders all PlantUML diagrams very fast, takes inspiration from Ondine where useful, and ends with an overview of deviations from current PlantUML and what would close them. The user explicitly requires entirely native Rust rendering.

Create `plantuml-rs` in `/home/peterpaul/Work/plantuml-rs`. Provide a reusable Rust library and a command-line executable. Parsing, preprocessing, layout, text measurement, and SVG generation run in process. Do not invoke Java, Graphviz, Node, a browser, a remote service, or a foreign rendering engine. Rust dependencies are allowed; audit default features and native dependencies before choosing them.

Agreed initial assumptions: SVG is the first output format; semantic compatibility matters more than matching exact upstream coordinates; command-line and library use come before editor or web integrations. These assumptions do not remove other output formats from the compatibility report.

## Compatibility baseline and meaning of completion

The PlantUML download page reports v1.2026.9 when inspected on 2026-10-20. Pin that version as the initial language baseline and record the upstream source revision and documentation retrieval date in the compatibility inventory. Do not describe a moving website as an immutable specification. Cover capabilities across upstream distributions; record distribution-specific capabilities separately.

Distinguish four claims:

1. Family coverage: at least representative documented constructs in every diagram family work.
2. Syntax coverage: particular constructs, combinations, and preprocessing features pass fixtures.
3. Semantic compatibility: participants, relations, nesting, ordering, labels, styles, and constraints survive rendering correctly.
4. Visual parity: fonts, geometry, routing, pagination, and output agree with the reference under controlled conditions.

Passing family examples does not establish full syntax compatibility. A generic graph or source-text panel is not an implementation of a diagram family. Unsupported syntax produces a diagnostic rather than silently dropping constructs or selecting an unrelated renderer.

The requested end state is all diagram families with documented compatibility. The first development milestone establishes the architecture and implements sequence and structural diagram paths with explicit syntax limits. This milestone is not task completion. Remaining families continue through the same parser/layout/test pipeline. Report any unfinished portion as unfinished rather than claiming all diagrams render.

## Architecture

Use one Cargo package initially, with a library and CLI binary. Keep modules separated by responsibility; split into workspace crates only if build isolation or reuse warrants it.

### Hexagonal boundaries and embedding

The domain contains diagram models, semantic rules, geometry, scenes, styles, and diagnostics. Application code orchestrates stages and defines the ports it needs. Adapters depend on these inner interfaces; the domain and application do not depend on CLI declarations, filesystem paths, terminal output, or SVG-specific implementation types.

Define small ports at actual substitution points: source loading, include resolution, text measurement, artifact generation, and artifact delivery. Ship in-memory input/output and SVG generation, with filesystem and standard-stream adapters for CLI use. Embedders can provide sources, include resources, font metrics, and output generators without invoking the executable. Expose a read-only scene representation to output adapters, retaining ownership of mutable layout invariants inside the core. Use `std::io::Write` where it already expresses an output sink; do not invent a second general-purpose byte-stream abstraction.

Keep CLI parsing behind an optional `cli` feature and mark the binary as requiring it. `default-features = false` builds the library without argument-parser dependencies. Provide a convenient `render_svg` entry point over the same pipeline used by the advanced API. Neither API prints, reads process arguments, accesses environment variables implicitly, nor terminates the process. File access occurs only through supplied adapters. A caller can render entirely in memory.

Prefer static dispatch at hot substitution points. Use trait objects only where runtime selection is needed; do not introduce a dependency-injection container, generic repository layer, async runtime, or a trait for each internal function.

### Typestate pipeline

Expose an ownership-based `Pipeline<State>` with private construction of completed states. A source reader returns owned source documents, which enter `Pipeline<Loaded>`. Consuming transitions are `preprocess` to `Pipeline<Expanded>`, `parse` to `Pipeline<Parsed>`, `validate` to `Pipeline<Validated>`, and `layout` to `Pipeline<LaidOut>`. Only `Pipeline<LaidOut>` can `generate` an artifact through an output generator. The output adapter then delivers that artifact. The compiler is the application service composing these transitions, not a redundant pass named after the service itself.

State structs own the data appropriate to that phase; do not store every intermediate as `Option` beside a phantom marker. Moves transfer buffers and models without copying the full document at each boundary. Preserve the source map and source provenance needed by later diagnostics. Fallible transitions return structured errors, and no invalid next state is constructed on failure. A failed consuming transition may require reconstructing the pipeline; retry support must not force unconditional cloning on successful renders.

Options that change interpretation are fixed before their relevant stage, and validated models are not publicly mutable afterward. Expose read-only stage inspection for embedding, profiling, and adapter use. Multi-diagram family selection remains a runtime enum within stages; typestate describes processing progress, not a combinatorial generic type for every diagram family. Add compile-fail examples proving that loaded input cannot generate output and unvalidated models cannot enter layout.

Pipeline: source documents, source spans, preprocessing, family dispatch, family-specific AST, semantic validation, layout, shared scene, SVG writer. Preserve source locations through macro expansion and includes. Support multiple diagram blocks in one input; return one result per block with deterministic output names. Library entry points accept source text plus options and return rendered diagrams or structured diagnostics. The library does not print or exit.

Represent errors with a code, message, source identity, line/column span, and relevant include/expansion context. Separate unsupported features from invalid syntax, exhausted resource limits, and I/O errors. No partial success artifact is presented as complete output.

### Front end

Tokenize with UTF-8-safe byte spans and borrowed source slices where practical. Parse strings, escapes, comments, multiline constructs, aliases, identifiers, arrows, and nested blocks explicitly. Avoid treating arbitrary input as a sequence of regular-expression replacements. Diagram selection must consider declarations and constructs, not just `@startuml`, which is shared by several languages.

The preprocessor is a separate interpreter with variable environments, expressions, functions/procedures, conditionals, loops, macros, and includes implemented incrementally against fixtures. Expose an include resolver rather than making parser code open arbitrary paths. Initially support explicitly supplied local include roots; reject unresolved standard-library and remote includes with actionable diagnostics. Record these gaps until compatible implementations and packaged resources exist. Bound recursion, expansion size, loop steps, input size, and output dimensions.

### Semantic models and layout

Use dedicated semantic models for sequence interactions, general compound graphs, activity control flow, trees, schedules/time series, grammar railroads, tabular wireframes, network topology, and ASCII geometry. Share shape primitives and layout helpers, not family semantics.

Sequence layout preserves participant order, message direction, self-messages, activations, lifelines, notes, and nested interaction fragments as features are implemented. Compute text sizes before spacing participants and events.

Structural layout uses strongly connected components, rank assignment, crossing reduction, coordinate assignment, and edge routing. Handle cycles and disconnected components explicitly. Containers, ports, labels, directions, multiplicities, and shape outlines participate in geometry. Use bounded layout passes so expensive crossing reduction cannot run indefinitely.

Activity layout models branching, merging, loops, forks, joins, and swimlanes. Tree layout handles mind maps, WBS, structured data, and file trees with family-specific presentation. Schedule layout computes dates, dependencies, calendars, and time axes. Grammar layout renders repetition and alternation as railroads. Wireframe, network, and ASCII diagrams need their own constraints and drawing rules.

Use deterministic iteration and stable identifiers. Ordinary sequence and tree workloads should scale close to their input/output size; graph layout has a separate, measured complexity budget. Do not claim every layout algorithm is linear.

### Scene, text, styling, and SVG

A common scene contains paths, rectangles, ellipses, polygons, text runs, links, groups, and bounds. Family renderers produce geometry; the SVG serializer does not infer diagram semantics. Escape XML text and attributes separately and test hostile labels. Permit only intended link schemes. Compute bounds including labels, arrowheads, notes, and stroke widths.

Use a redistributable bundled font with its license and pure Rust metrics/shaping where available. Record font identity in benchmarks and snapshots. Plain SVG text remains selectable; document viewer font substitution and shaping differences. Complex scripts, fallback fonts, sprites, rich text, math, and image embedding require explicit fixtures before support is claimed.

Resolve style defaults, `skinparam`, modern style rules, stereotypes, and themes through one style model. Unsupported style directives are diagnostics until implemented. Modernized appearance can be an explicit option, not an unreported compatibility change.

### CLI

Provide file input, standard input, SVG output, multiple diagrams per document, output-directory selection, structured diagnostics, and a version/help command. Fail with nonzero status on invalid or unsupported input. Do not overwrite an input file. Write completed outputs atomically where practical. Keep library operations independent of filesystem policy.

Evaluate `usage-rs` first for argument parsing, as requested by the user. Treat the final crate and version as implementation decisions documented in a short dependency note. Verify required flags, help/version behavior, OS-native paths, diagnostics, feature isolation, and dependency footprint. Use release measurements of this project's representative parse operations and cold invocations; separate argument parsing from rendering and compilation cost. Upstream large-command-tree benchmarks are motivation, not evidence of a speedup for this small CLI. Do not add clap as a production dependency merely to run a comparison. If `usage-rs` meets these needs, prefer it; otherwise explain the concrete blocker before choosing another parser.

Batch work may use a bounded worker pool after single-diagram correctness and profiling. Keep output ordering deterministic. Do not add a server, browser UI, watch service, package-manager integration, or persistent cache to the first milestone.

## Coverage inventory

Each row below requires its own fixtures, support status, known deviations, and gap-closing work. Shared implementation is allowed only where semantics agree.

| Group | Families / capabilities | Main native work |
| --- | --- | --- |
| Interactions | Sequence | Arrows, fragments, activations, notes, timing, Puma/Teoz-specific behavior |
| Structural UML | Class, object, component, deployment, use case | Compound graph layout, members, relationships, ports, notation, packages |
| Behavior | State; activity, both current and legacy syntax | Hierarchical state regions, control-flow constraints, concurrency, swimlanes |
| Time | Timing, Gantt, chronology | Events, scales, dates, calendars, dependencies, constraints |
| Trees and data | Mind map, WBS, JSON, YAML, files | Tree parsing, orientation, rich node content, structured-data parsing |
| Architecture and data models | ArchiMate, Information Engineering, Chen ER | Element taxonomy, specialized endpoints, attributes, constraints |
| Networks and UI | nwdiag, Salt | Networks, addresses, groups, grid constraints, widget rendering |
| Formal languages | Regex, EBNF | Parsing and railroad geometry |
| Other diagram engines | Ditaa, embedded DOT, SDL, charts | ASCII topology, DOT language and layout, SDL notation, chart scales and legends |
| Shared language | Preprocessor, includes, standard library, C4 macros | Interpreter, include resolution, packaged libraries, expansion provenance |
| Shared presentation | Styles, themes, Creole, sprites, icons, Unicode, math, links, subdiagrams | Rich text, resources, shaping, math layout, nested rendering |
| Special commands | Upstream auxiliary diagram generators and version/help images | Inventory against pinned upstream dispatcher; implement or identify individually |
| Export and tooling | PNG, PDF, EPS, LaTeX, text, XMI, metadata, source encoding | Separate native export/tooling work; initial SVG support is a deviation |

This inventory is a starting taxonomy, not proof of completeness. Inspect the pinned upstream dispatcher and documented start directives to discover omitted families or special generators before claiming comprehensive inventory. Mathematical and engine-specific extensions may require substantial independent implementations.

## Performance and verification

Build release benchmarks that measure preprocessing, parsing, semantic validation, layout, SVG serialization, end-to-end library calls, and cold CLI runs separately. Include small, medium, and large sequences; dense/cyclic/disconnected graphs; deep trees; rich labels; and multi-diagram batches. Consume SVG results so optimization cannot discard work. Report samples, input sizes, output sizes, hardware, compiler, profile, median, tail latency, and variability. Track memory where measurement tools permit.

Initial performance targets, subject to measurement: ordinary small diagrams below 1 ms per warm library render and useful scaling for diagrams with thousands of elements. These are engineering goals, not acceptance claims or guaranteed speedups. Establish native measurements before setting family-specific budgets. Never use a cache hit as an uncached rendering benchmark.

Compare against upstream only if an upstream executable and a controlled reference environment are available for development validation; never make it a runtime dependency. The user explicitly authorized official Java implementation benchmarks on 2026-10-20; the native-only requirement continues to apply to this project's rendering pipeline, not that development reference harness. If Java must remain absent even from development, use attributed, versioned reference fixtures and state that fresh upstream comparisons were not run. Report cold and warm comparisons separately with identical inputs, formats, and fonts where possible. No speedup claim without comparable measurements.

Tests cover valid fixtures and meaningful negative cases, Unicode and escaping, nested syntax, feature interactions, malformed/truncated input, unsupported constructs, deterministic output, resource limits, geometry bounds, and regressions. Use SVG parsing to verify well-formed output; inspect rendered images for representative families. Add differential semantic and visual fixtures with provenance. Normalize only irrelevant serialization differences; do not normalize away missing content or changed relationships.

Architecture acceptance also requires an external-consumer integration test that renders from memory with CLI features disabled, a custom include resolver and output generator exercised without filesystem access, compile-fail checks for forbidden typestate transitions, and propagation of writer errors from output adapters. Benchmark the convenience API and staged API against the same input so abstraction overhead is visible.

## Delivery and gap report

Deliver source, locked dependencies, CLI/library usage, example sources and SVGs, regression tests, benchmark tooling and recorded results, and `docs/compatibility.md`. The compatibility report records baseline/version, exact supported constructs, fixture references, unavailable capabilities, semantic differences, appearance differences, output differences, and test limits.

For each deviation, identify the responsible module, required algorithm/resource work, likely dependencies, and verification needed to close it. Classify feasibility as straightforward, substantial, or constrained by a conflicting requirement. Do not invent schedule estimates without implementation evidence.

Native implementation of documented diagram semantics is technically plausible but large. Exact parity with all historical layout-engine quirks, platform fonts, external resources, and future upstream behavior cannot be guaranteed. Full Graphviz/DOT, math typesetting, rich preprocessing, and standard-library compatibility are substantial projects of their own. Remote includes conflict with deterministic offline rendering unless resources are supplied explicitly. Pixel parity may require reproducing upstream algorithms and font metrics; it is distinct from preserving diagram meaning.

No gap is closed merely by listing it in the report. If work stops before the requested end state, list what remains and identify the delivered project as incomplete.

## Sources inspected

- https://github.com/wevm/ondine — ahead-of-time Rust-to-SVG approach and project structure.
- https://raw.githubusercontent.com/wevm/ondine/main/Cargo.toml — Rust workspace and compilation profile inspiration.
- https://plantuml.com/ — documented family taxonomy, layout engines, and exports.
- https://plantuml.com/sitemap — language and tooling inventory, including embedded DOT.
- https://plantuml.com/preprocessing — interpreter requirements.
- https://plantuml.com/download — current baseline and distribution-specific features.
- https://usage.jdx.dev/rust/ — compiled argument tables, optional features, parsing APIs, and upstream benchmark methodology.
- https://usage.jdx.dev/rust/quickstart — CLI integration and testing examples.

These sources were inspected on 2026-10-20. Do not copy source or bundled resources without preserving applicable licenses.

