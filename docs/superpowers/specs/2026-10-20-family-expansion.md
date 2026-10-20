# Diagram expansion and shared presentation

The user approved this implementation order: mind maps, shared presentation improvements, deeper sequence/class support, then activity diagrams. This extends the existing native Rust pipeline and retains its library, typestate, adapter, provenance, resource-limit and deterministic-output contracts. The original all-PlantUML goal remains incomplete.

## Deliverables in order

1. Mind maps: `@startmindmap` / `@endmindmap`, one root, `*` depth markers, nonempty plain labels, sibling ordering and a rightward tree layout. Reject skipped depths, additional roots, unsupported direction/style directives and mismatched delimiters. Use flat parent-index models and iterative layout for deep inputs. Exercise existing custom generator and include ports without family-specific outer adapters.
2. Shared presentation: decode escaped newlines in label text while preserving literal escaped backslashes. A common presentation value controls finite font size, node fill, text/line/background colors. All family layouts measure and emit the same effective text style. Support a narrow set of single-line compatibility skinparams: defaultFontSize, defaultFontColor, backgroundColor. Modern style cascade, arbitrary fonts, rich Creole and themes remain unsupported. Do not interpret commands inside class members or multiline notes/actions as presentation directives.
3. Deeper existing families: sequence autonumber with optional start/increment, multiline notes over one participant, proper actor glyphs, nested activation offsets, and self-message spacing/endpoints. Classes gain reversed association/dependency/inheritance arrows, undirected associations, aggregation/composition diamonds, optional quoted endpoint cardinalities, and empty `{}` bodies. Preserve original labels separately from numbering and relationship cardinalities. Improve tests of repeated class output and self-edge bounds.
4. Activity subset: current PlantUML syntax using start, single/multiline `:action;`, stop, nested if/then/else/endif, while/is/endwhile. Preserve decision labels, both branches, joins and back edges in a dedicated control-flow model/layout. Require explicit start and completed exit paths in this subset. Bound structured nesting at 128 and model elements before allocation. Reject forks, repeats, swimlanes and unsupported legacy syntax rather than approximate them as classes.

## Architecture

Diagram block kind is runtime metadata within the existing Expanded stage. UML family inference examines only top-level statements; multiline text bodies cannot change family. Parsing produces family models; validation checks invariants; layout generates the shared scene. Generalize pipeline dispatch once in `frontend/dispatch.rs`, with family element accounting on Diagram. No new runtime dependencies or processes.

Mind-map tree layout computes subtree heights bottom-up and positions nodes top-down, both iteratively; sibling subtrees do not overlap. Activity layout ranks forward edges, positions decision branches in separate columns and routes loop back edges separately. Font metrics drive geometry; scene bounds and primitive checks remain mandatory. Output adapter changes are limited to shared presentation and any genuine new primitive.

## Acceptance

Each slice has failing-then-passing behavioral tests, preserves all existing tests, and includes meaningful negative cases with original include provenance. Verify mixed-family documents, standalone and included blocks, read-only custom output adapters, no-default-feature embedding, XML escaping, finite bounds, long/multiline labels, deterministic output, early cumulative budgets and deep/wide inputs. Render representative diagrams through native resvg for visual inspection. Benchmark wide/deep trees in release mode; retain earlier benchmark reports as historical measurements tied to their recorded commits.

Use official PlantUML Java 1.2026.8 for a small development-only syntax/content check where available; it remains absent from runtime dependencies. Compatibility target remains 1.2026.9 and no full visual parity is claimed. Document exact added constructs and unresolved syntax/layout/resource gaps.

Sources: https://plantuml.com/mindmap-diagram, https://plantuml.com/activity-diagram-beta, https://plantuml.com/skinparam. Inspected 2026-10-20. Skinparam is deprecated upstream, but its supported compatibility subset is useful; full modern styling is separate work.
