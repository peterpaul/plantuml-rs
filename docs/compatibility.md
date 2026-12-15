# PlantUML compatibility and closure analysis

## Status and reference

This project is incomplete relative to the request to render all PlantUML diagrams. It currently implements real sequence, class/interface, mind-map, activity, flat state, flat component, object, flat use-case and C4 context/container/component subsets ([C4](c4.md)). See [the ordered expansion](family-expansion.md), [graph families](graph-families.md) and [structural expansion](structural-expansion.md) for the latest tested scope. It does not render unsupported families as generic graphs, screenshots, or panels of source code. No Java, external layout process, browser, or remote rendering fallback is used.

Reference target: PlantUML **v1.2026.9**, commit [`18d0aae311a4f1eb3723bb4b0ad939185e22f166`](https://github.com/plantuml/plantuml/commit/18d0aae311a4f1eb3723bb4b0ad939185e22f166), released October 17, 2026. The release page, home page, sitemap, and preprocessing documentation were inspected October 20, 2026. The exact commit was resolved through the release page. Fetching the tagged dispatcher source failed through the available network paths, so the documented taxonomy below is not an exhaustive audit of every upstream factory or special command.

A benchmark follow-up runs the locally available official Java PlantUML 1.2026.8 implementation; the 1.2026.9 target has not been executed. See the [reference benchmark comparison](java-benchmark-comparison.md). No official conformance percentage, differential reference-image suite, or visual parity is claimed. Current tests use original, hand-checked examples and semantic assertions. The example SVGs were rasterized with native Rust resvg and visually inspected.

## Implemented syntax

- Multiple `@startuml` / `@enduml` and `@startmindmap` / `@endmindmap` blocks, optional diagram-name metadata, blank lines, apostrophe line comments, `/' ... '/` comments, and one single-line `title` per block.
- Explicit local `!include` through an input resolver. Errors retain include provenance. Resolved include files are protected from output collisions. CLI resolution stays within supplied roots; cycles, include depth, cumulative bytes and physical lines, model size, scene size, and dimensions are limited. The advanced library API lets callers supply virtual includes.
- Sequences: `participant`, `actor`, quoted display names and aliases, implicit participants, `->`, `->>`, `-->`, `-->>`, `<-`, `<--`, message labels, self-messages, `return [label]` (a dashed reply to the caller of the most recent unanswered message; it does not deactivate), `activate`, `deactivate`, single-line and multiline `note over A`, `note left of A : text`, `note right of A : text` (boxes beside the lifeline) and `note over A, B : text` (a box spanning the two named lifelines; `note left of`/`note right of` also take a block closed by `end note`; side and span notes need declared participants; `note across`, top/bottom notes, colors and floating notes are `UnsupportedFeature`), autonumber with optional start/increment (replies are numbered), and nested `alt`, `opt`, `loop`, `break`, `critical`, `par` and `group` fragments closed by `end`, with `else [label]` in `alt`, `par`, `critical` and `group` (`else` in `opt`, `loop` or `break` is a `Syntax` error). A fragment keyword is not a fragment when an arrow directly follows it, so `loop -> B: x` stays a message from a participant named `loop`; arrows inside a label are label text. A fragment keyword needs a label after it (a bare `opt` is `UnsupportedFeature`). `ref` is not supported.
- Classes: `class`, `interface`, quoted labels/aliases, multiline member bodies, association `-->`, dependency `..>`, inheritance `<|--`, realization `<|..`, relationship labels, quoted endpoint cardinalities, reversed arrows, undirected associations, aggregation/composition, empty `{}` bodies, cycles, and disconnected nodes. Class/interface declarations identify this family; message-only sources select sequence mode.
- Mind maps: one root, `*` depth markers, plain nonempty labels, ordered children and iterative rightward tree layout.
- States: `state` declarations and display names, single-line descriptions, `->`/`-->` transitions with plain labels, one initial and one final `[*]` per block. No hierarchy, history, stereotypes, notes or other arrows.
- Components: `component` and bracket declarations with aliases, implicit bracket components, `-->`, `<--`, `..>`, `<..`, `--`, `..` links with labels and forward alias references. No interfaces, ports, containers, stereotypes or notes.
- Objects: `object` declarations with display names, literal field bodies and `Id : field` lines, plain/directed/dashed links and composition/aggregation with quoted cardinalities. No maps, diamonds, inheritance, packages, notes or stereotypes.
- C4 (native subset, not C4-PlantUML compatibility; see [C4](c4.md)): `!include <C4/C4_Context|C4_Container|C4_Component>` (or the allowlisted raw GitHub URL) selects the family and nothing is read. Person, system, container and component macros with `_Ext`, `Db` and `Queue` variants; `Enterprise_Boundary`, `System_Boundary`, `Container_Boundary` and `Boundary` with nesting; `Rel`, `Rel_Back`, `BiRel`, direction and neighbor hints (accepted, ignored by layout); `SHOW_LEGEND()`, `LAYOUT_WITH_LEGEND()`, `LAYOUT_TOP_DOWN()`, `HIDE_STEREOTYPE()`, `title`. Boundaries are relation endpoints. Deployment, dynamic and sequence libraries, sprites, links, tags and style procedures, `LAYOUT_LEFT_RIGHT`, `Lay_*` and the preprocessor interpreter are rejected with `UnsupportedFeature`.
- Use cases: `usecase`, `(Name)` and contextual `actor` declarations, `--`, `->`, `-->`, `<-`, `<--`, `..>`, `<..`, `<|--`, `--|>` links with plain labels, ellipse nodes. No boundaries, business variants, notes, colors, stereotypes or include/extend semantics.
- Activities: explicit start, single/multiline actions, stop, nested if/then/else/endif and while/is/endwhile with explicit joins/back edges. No forks, swimlanes or legacy syntax.
- Shared presentation: escaped label newlines/backslashes, common API font size and palette; single-line `skinparam defaultFontSize`, `defaultFontColor`, `backgroundColor`. Literal member/note/action contents are preserved.
- SVG with selectable plain text, XML escaping, deterministic ordering and bytes, finite checked bounds, and structured errors. Invalid XML control characters fail generation.

Fixtures: `tests/sequence.rs`, `tests/classes.rs`, `tests/state.rs`, `tests/components.rs`, `tests/reference/graph-families/`, `tests/objects.rs`, `tests/usecase.rs`, `tests/reference/structural-expansion/`, `tests/c4.rs`, `tests/reference/c4/`, `tests/fonts.rs`, `tests/preprocess.rs`, `tests/layout.rs`, `tests/svg.rs`, and `examples/diagrams/`. Architecture contracts are exercised in `tests/embedding.rs`, doctests, and `tests/consumer/`. CLI behavior is covered by `tests/cli.rs`.

## Deviations in implemented families

| Deviation | Where / closure work | Feasibility and proof needed |
| --- | --- | --- |
| Sequence grammar is a small subset: no creation/destruction, participant groups, delays, parallel messages, notes beyond `note over`, `note left of`, `note right of` and `note over A, B`, or decorated arrows (`->x`, `->o`, `<->`, `[->`, `&`). `->>` and `-->>` use the standard arrowhead, not PlantUML's open head (deliberate deviation); `return` never deactivates | `frontend/sequence.rs`, sequence model and layout; add event types, grammar, constraints | Substantial; upstream corpus and interaction fixtures, especially nesting and concurrency |
| Nested activations now offset and paint before messages; fragment labels/lines can still compete for space | `layout/sequence.rs`; broader event routing and constraint-based fragment headers | Substantial for broad parity; visual snapshots and geometry intersection tests |
| Class packages, nesting, ports, generic notation, many arrow decorations and member formatting are absent | `frontend/classes.rs`, model and graph layout; compound graph and label semantics | Substantial; negative cases become positive incrementally with semantic fixtures |
| Class/state/component routes and labels now avoid node envelopes, cycles now spread over ranks and disjoint detours share lanes, but edge-edge crossings, label-route crossings, long lane detours and occasional collinear route overlap remain; ordering and geometry differ from upstream | `layout/graph_core.rs`; crossing minimization, cycle-breaking ranks, cluster layout, label-label constraints | Substantial; dense/cyclic/compound graph corpus and visual comparison |
| Font measurement lacks shaping/kerning/fallback; missing font glyphs may display differently or not at all | `layout/text.rs`, text port and SVG adapter; Rust shaping, fallback font selection and consistent SVG font resources | Substantial for multilingual parity; script-specific references under pinned fonts |
| Plain text labels preserve formatting markup literally; escaped newlines are supported, but Creole/rich text is not | Frontend text handling and shared rich-text model; parse Creole, escapes and inline runs | Substantial for full rich text; markup/escaping combination fixtures |
| Repeated `!include` expands again; upstream duplicate suppression, selectors, `!include_once`, `!include_many`, and `!includesub` are not implemented | `frontend/preprocess.rs`; include modes, selection and dependency tracking | Substantial; versioned reference cases and correct expansion provenance |
| No preprocessing functions, expressions, variables, conditionals, loops, themes, sprites or bundled standard library | Separate preprocessor interpreter, style/resources model and licensed library assets | Substantial; interpreter limits and broad upstream macro/library suite, including C4 |
| Diagnostics and CLI differ from upstream, including explicit limits, required diagram delimiters, restricted roots and output naming | Application options and outer adapters | Straightforward where desired; maintain explicit policy options and CLI compatibility tests |

These are identified gaps, not a complete list of every accepted or rejected upstream construct. Invalid or unsupported statements normally produce a diagnostic; arbitrary member text and plain label text are intentionally retained, without interpreting rich markup.

## Missing families and shared capabilities

Entries below are unimplemented or partial as identified. Support for one family does not imply support for similar-looking syntax in another.

| Family / capability | Required native work | Feasibility |
| --- | --- | --- |
| C4 deployment, dynamic and sequence libraries; C4 tags, style procedures, sprites, links, layout directives and Creole rendering | Deployment nodes, `RelIndex` numbering, C4 sequence participants, style/tag model, sprite and link resources, and the preprocessor interpreter | Substantial; see [C4 remaining gaps](c4.md#remaining-gaps) |
| Deployment; object, use case and component beyond their flat subsets | Dedicated syntax and models; interfaces, ports, containers, specialized node shapes and compound graph constraints | Substantial; shared graph geometry can be reused |
| State beyond the flat subset | Hierarchical state model, regions, history/junction/choice/fork pseudostates, notes | Substantial; flat model and graph geometry exist, hierarchy needs compound layout |
| Activity, current and legacy | Current subset works for start/actions/stop, decisions and while loops; forks, repeats, swimlanes, richer labels and legacy grammar remain | Substantial for complete parity; dedicated control-flow model is now present |
| Timing | Signal/state events, time-axis constraints, durations and waveform geometry | Substantial; separate time model/layout |
| Gantt and chronology | Date arithmetic, calendars, resources, dependencies and axes | Substantial; calendar boundary and scheduling tests |
| Mind map and WBS | Basic rightward mind maps work; WBS, alternative markers/directions and advanced node styling remain | Substantial full styling/constraint coverage; iterative tree infrastructure is present |
| JSON, YAML, files | Data parsers, tree/table semantics and family-specific layouts | Straightforward basic trees; substantial anchors, scalar syntax and presentation parity |
| ArchiMate | Element taxonomy, shape set, relationship notation and macro/library compatibility | Substantial; some structural layout reuse |
| Information Engineering and Chen ER | Entity/attribute semantics, specialized endpoint/cardinality and relationship shapes | Substantial; distinct grammars and model fixtures |
| nwdiag | Network/address/group semantics and shared-bus topology layout | Substantial; dedicated topology engine |
| Salt | Widget grammar, grid sizing, spans and UI primitives | Substantial; native constraint/grid layout |
| Regex and EBNF | Full parsing, alternation/repetition and railroad diagrams | Substantial; grammar semantics and railroad geometry |
| Ditaa | ASCII connectivity, shape recognition, text regions and vectorization | Substantial; independent geometry engine |
| Embedded DOT | DOT grammar, attributes, subgraphs, ports and Graphviz-class layout | Very substantial; native Rust implementation possible, exact Graphviz parity difficult |
| SDL | SDL symbols and activity-like control flow with notation-specific rules | Substantial; a separate frontend and shapes |
| Charts | Chart grammar, scales, datasets, legends and chart-specific drawing | Substantial; inspect upstream variants before claiming taxonomy complete |
| Styles, themes, stereotypes | Common palette/font API and three skinparams work; shared cascade, modern styles, themes and stereotypes remain | Substantial; cross-family presentation tests |
| Creole, icons, sprites, math, images, links, subdiagrams | Rich text/resources, native math layout, nested rendering and safe URL/image adapters | Very substantial as a group; independent engines/resources needed |
| Special diagram generators / auxiliary commands | Audit pinned upstream dispatcher and implement each intentionally | Inventory incomplete; no universal completion estimate is justified |
| PNG, PDF, EPS, LaTeX, text, XMI and metadata/source encodings | Native output adapters and, for some exports, semantic model adapters | Feasible individually; equivalent metadata and text layouts need dedicated fixtures |
| Server, editor/build-tool integrations | Optional outer adapters on the library | Straightforward after core contracts settle; excluded from initial milestone |

## Is closing the gap possible?

A native Rust implementation of documented PlantUML semantics is technically plausible. Nothing about ordinary diagrams inherently requires Java. The cost is many language frontends, a preprocessing interpreter, several layout engines, resources and a large compatibility corpus. This milestone supplies reusable architecture, not a shortcut around that work.

Exact visual parity is a different target. It may require reproducing Graphviz/Smetana/Puma/Teoz behavior, font metrics, line breaking and undocumented historical quirks. Full DOT and math typesetting are substantial independent projects. Matching every upstream version and every platform font cannot be guaranteed by a fixed release.

Remote resources conflict with deterministic offline operation unless the caller supplies a resolver or packages the resources. Executing Java snippets or relying on foreign rendering engines would conflict with the native constraint; such behavior needs a Rust substitute or an explicit permanent incompatibility. Licensing and provenance of copied standard-library assets would also need review before packaging them.

Recommended continuation order: expand structural containers and relationships; build the interpreter and standard-library/resource layer; implement tree/data families; activity/state; timing/scheduling; grammar/network/wireframe; specialized engines and alternate exports. Each family needs positive, negative, semantic and visual fixtures before its status changes. Preserve diagnostics instead of claiming coverage through permissive parsing.

## Verification limits

The optional development comparison uses OpenJDK 27 and a version-recorded PlantUML 1.2026.8 JAR; Java remains absent from the renderer runtime and Rust test dependencies. Those benchmark SVGs are checked for expected labels, not full semantic or visual equivalence. The Rust test suite verifies the documented subset, API separation, errors, XML, ordinary bounds and deterministic serialization. It does not prove all PlantUML compatibility, complete collision-free routing, hostile concurrent filesystem safety, a tested minimum Rust toolchain, full script shaping, or universal resource bounds against every possible custom adapter. Custom adapters execute caller-supplied Rust and are trusted code.
