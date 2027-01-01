# Graph layout hardening, flat states and components

This records the slice specified in [the graph-families design](superpowers/specs/2026-10-20-graph-families-design.md) and its [plan](superpowers/plans/2026-10-20-graph-families.md). These are bounded native subsets. They are not complete PlantUML state or component support, and no pixel or coordinate parity with Java PlantUML is claimed.

Implementation revision for all measurements: `22f61f5` (source). Evidence commits after it change documentation and data only.

## Shared graph geometry

`src/layout/graph_core.rs` holds family-independent geometry. Inputs are measured rectangular node envelopes, directed endpoint indexes and optional measured label sizes. The core knows no class, state or component semantics. Family adapters (`layout/graph.rs`, `layout/state.rs`, `layout/component.rs`) own node sizing, glyphs, line styles, endpoint decorations and text emission. Invalid endpoint indexes return `UnknownIdentifier`; non-finite or negative sizes return `InvalidMetrics`.

Rank direction: `layout_geometry_directed` lays out `LeftToRight` in the transposed space (node, label and origin coordinates swapped) and maps nodes, routes and label rectangles back, so measured text keeps its final orientation. Routes and clearances are preserved by the swap. Only the five graph families carry a direction; C4 uses the top-to-bottom path.

Ranking is unchanged: the iterative strongly connected component decomposition places each component in one row, and four bounded barycenter sweeps order rows with source-order tie breaks. Cyclic groups therefore still form one wide row.

Routing reserves all space before node placement:

- Each route segment gets its own track in a row gap. Labeled tracks get a band of measured label height plus clearance.
- Gap margins hold measured endpoint labels (cardinalities) and a 24-unit terminal corridor, which fits 14-unit diamonds and 9-unit arrowheads.
- Each node with self loops reserves a column to its right for nested loops and their endpoint labels.
- Ports are spread along the top or bottom side, ordered by the direction of the first segment. Nodes narrower than 36 units, such as pseudostates, attach at the side midpoint. The gap is `width / (count + 1)` and does not yet grow for endpoint labels: a label wider than the gap stays unclear (see the endpoint port spacing note in layout-quality.md).

Routes are orthogonal. Adjacent-row and same-row edges use one track. Rank-skipping edges run straight down when the target column is clear of intermediate rows. Otherwise they use a dedicated exterior lane on the nearer side and approach the target through its own gap. Self loops leave the right side and return through the bottom gap; their gap track takes part in the same track order as skip routes (see Slice F). Main labels sit below their first track. Endpoint labels get their own stacked rows in the gap margin, starting 16 units from the row, beyond the diamond and arrowhead depth. Every label rectangle is at least 4 units from every node envelope, and label rectangles do not overlap decorations or each other. Routes may still cross labels. Layouts beyond `Limits::dimension` return `ResourceLimit`.

Geometry is checked directly, not by painting nodes over routes. Tests cover distinct node envelopes, terminal points on the correct boundaries, orthogonal segments, no segment entering a node interior, no nonterminal segment touching a node, loop area, distinct parallel/opposite routes, label clearance, and a pseudo-random 40-node/90-edge internal stress graph. Edge-edge crossings, route length and label-route crossings are not optimized. Ranking points every cross-row edge downward, so the upward adjacent/skip route shapes are currently unreachable and untested.

Class syntax and semantics are unchanged; class SVG coordinates changed. Task 1 kept output byte-identical for all examples before task 2 changed routing.

## Flat state diagrams

| Statement | Meaning |
| --- | --- |
| `state Id` | Simple state |
| `state "Display name" as Id` | Named state |
| `Id : description` | One plain description line (blank allowed) |
| `Id --> Id : label`, `Id -> Id` | Directed transition, optional label |
| `[*] --> Id` | Transition from the block's initial pseudostate |
| `Id --> [*]` | Transition to the block's final pseudostate |
| `state Id <<choice>>` | Decision diamond (no label) |
| `state Id <<fork>>`, `state Id <<join>>` | Horizontal bar, 80 x 8 |
| `state Id <<end>>` | Named end point drawn with the final ring |
| `state Id {` ... `}` | Composite state, nested to 16 levels: its body holds simple states, transitions, nested composites and its own `[*]` initial and final; each frame is sized from its children |

Declarations are exactly `state Id` or `state "Display name" as Id`; reversed (`state Id as "Name"`), unquoted-display and doubly quoted forms are `UnsupportedFeature` because upstream gives them a different meaning. Compact arrows work. `->` and `-->` both mean a solid transition; upstream length hints are ignored. Labels such as `event [guard] / action` stay plain text. References create implicit states; one later declaration may replace the display label without changing the node index or charging again. A second declaration is `DuplicateAlias`. Cycles, self and repeated transitions, disconnected states and missing initial/final pseudostates are valid; no activity reachability rules apply. At most one initial and one final node exist per block.

Pseudostate stereotypes are exactly `choice`, `fork`, `join` and `end`; the declaration takes an identifier alias only, an implicit state referenced earlier is converted in place, and a pseudostate takes no description or second declaration. Transitions attach to a choice diamond on its outline, not at the bounding box corner. Fork and join degrees are not validated: any number of incoming and outgoing transitions is accepted, and the bar is drawn as is. `end` is a state, not a second `[*]` final, so it does not count toward the one-final limit; it has no outgoing transitions.

A composite state takes an identifier or `"Display name" as Id` (no stereotype, color, description or `:` text). Its body holds simple states, transitions, nested composites and `[*]` (one initial and one final per composite). Choice, fork, join and end pseudostate declarations inside it, a composite used as a transition or note target, a state referenced from a composite that is neither its own nor enclosing one, and `[H]`/`[H*]` are `UnsupportedFeature`; a deeper nesting than 16 levels is `ResourceLimit`. A stray `}` is `Syntax`; a composite left open at the end of the block is `Syntax`. Transitions may cross the frame border. Composites are laid out with the shared compound engine and need the default top-to-bottom direction (`left to right direction` with composites is `UnsupportedFeature`). Regions (`--`), history `[H]`/`[H*]`, the `entry`, `exit`, `sdlreceive`, `sdlsend` and `history` stereotypes, colors, floating notes, other arrow forms and `[*] --> [*]` return `UnsupportedFeature`. Notes on named states are described in the graph notes section below. Validation rejects out-of-range indexes, transitions into an initial or out of a final or end node, and duplicate pseudostates.

States draw as rounded rectangles, with a separator only when descriptions exist. The initial node is a filled circle; the final node is an outer ring with a filled center. Element budget: nodes + description lines + transitions, charged before each insertion.

[Source](../examples/diagrams/state.puml) · [SVG](../examples/diagrams/state.svg)

## Component diagrams

| Statement | Meaning |
| --- | --- |
| `component Id`, `component "Name" as Id` | Declared component |
| `[Name]`, `component [Name]` | Unaliased component; key is the decoded name |
| `[Name] as Id`, `component [Name] as Id` | Aliased component; key is `Id` |
| `interface Id`, `interface "Name" as Id`, `() Id`, `() "Name" as Id` | Lollipop interface (circle, diameter 24) |
| `A --> B`, `A <-- B` | Solid directed link |
| `A ..> B`, `A <.. B` | Dashed directed dependency |
| `A -- B`, `A .. B` | Solid or dashed undirected link |

Links take an optional `: label`. Endpoints are bare keys or bracket expressions. Bracket endpoints create implicit components; bare unknown keys are `UnknownIdentifier`. Keys may be declared after the links that use them. One explicit declaration may upgrade an implicit bracket component; a bare bracket declaration counts as explicit. Reversed arrows are normalized so the arrowhead is at `to`. Quote and bracket scopes are tokenized: arrows and colons inside them stay text. Bracket names decode `\n` once while parsing; quoted names use string escapes. Empty, unterminated or nested bracket names are diagnosed.

Declarations without brackets are exactly `component Id` or `component "Name" as Id`; other alias forms are `UnsupportedFeature`. A bracket label may end with an escaped backslash (`[A\\]`) but not an escaped bracket. Compact `--o`/`..o` is an upstream decoration and is `UnsupportedFeature`, not a link to an `o...` component. Interface bodies, interface stereotypes, lollipops inside links (`--()`), socket notation, ports, packages, nodes, nesting, stereotypes, colors, floating or link notes, `->` and direction arrows return `UnsupportedFeature`. Notes on named components are described in the graph notes section below. Components draw as rectangles with the standard component symbol in a reserved header corner. Element budget: nodes + links. Interfaces draw as circles whose bounding square is the layout box, so Cardinal routes meet the circle boundary; the label is drawn beside the circle outside that box, so layout does not reserve its space and a route entering the right side may cross it.

[Source](../examples/diagrams/components.puml) · [SVG](../examples/diagrams/components.svg) · [Class routing source](../examples/diagrams/class-routing.puml) · [SVG](../examples/diagrams/class-routing.svg)

## Graph notes

`note left|right|top|bottom of Id : text` and the block form closed by `end note` attach to a node declared earlier in the block. An unknown target is `UnknownIdentifier`. Note bodies are literal and are not scanned for family markers. Each note is an extra measured node in the shared geometry with a dashed connector to its target (decision D8). Top and left notes rank before their target and bottom and right notes rank after it, so a note sits in a gap row next to the target, and the shared geometry keeps it clear of nodes and routes. One model unit is charged per note. The side is not a same-row constraint; PlantUML's exact note placement is not reproduced.

## Scene owners

Every family wraps its draw blocks in `Scene::with_owner`, so each primitive records what it belongs to (`Scene::owners`, `Scene::owner`; analysis metadata, never written to SVG). Indexes are positions in the family's model list in source order: `Title`; `Node(i)` for classes, states, components, objects, use cases, C4 elements, activity nodes (notes excluded), mind-map nodes and sequence participants; `Group(k)` for packages, boundaries, composite states, swimlanes and sequence fragments, where a sequence fragment and its dividers, refs and delays use the event index; `Note(k)` for graph notes, activity notes (activity note index) and sequence notes (event index); `Edge(i)` and `EdgeLabel(i)` for relations, transitions, links, flows and messages, a mind-map connector uses the child node index; `EndpointLabel` for class and object cardinalities; `Legend` for the C4 legend. Every text is owned. Node-owned polylines are decorations (cylinder and queue arcs, actor figures), not edges.

## Family selection

Family selection uses the first structural marker of each family across all statements, outside literal class bodies, multiline notes and actions. Markers: `class`, `interface`, `participant`/`actor`, activity statements, `state` declarations or `[*]`/`[H]`/`[H*]` endpoints, and `component` declarations or other bracket endpoints and declarations. Text after a label colon, in quotes or inside brackets, and the text of `title`, fragment (`alt`, `else`, `loop`, `opt`, `par`, `ref`, `break`, `critical`, `group`, `end`) and `note` statements is not rescanned. `A[H]` endpoints select states. Two families give `AmbiguousFamily` at the first statement of the second family, counting an earlier `interface` as the class marker. `interface` counts as a class marker except in a component block, where it declares a lollipop; `()` lines are component markers. Message-only `A -> B` remains a sequence.

## API impact

`Diagram` gained `State(StateDiagram)` and `Component(ComponentDiagram)`. External exhaustive matches over `Diagram` must add these arms. New public types: `StateDiagram`, `StateNode`, `StateNodeKind`, `StateDescription`, `StateTransition`, `ComponentDiagram`, `ComponentNode`, `ComponentLink` and `ComponentLinkKind`. New scene roles: `state`, `component` and `component-icon`. Typestate transitions and adapter signatures are unchanged. No runtime dependency was added.

## Verification

Commands, run with `RUSTC_WRAPPER=` on this host:

| Check | Result |
| --- | --- |
| `cargo fmt --check` | pass |
| `cargo test --offline --all-features` | 126 pass after review hardening: 117 integration, 5 unit, 4 doctests (118 at `c7a9525`) |
| `cargo test --offline --no-default-features` | 119 pass (CLI tests need the `cli` feature) |
| `CARGO_TARGET_DIR=target/consumer cargo check --offline --manifest-path tests/consumer/Cargo.toml` | pass; the consumer also renders both new families |
| `cargo clippy --offline --all-targets --all-features -- -D warnings` | pass |
| `cargo build --offline --release --features cli` | pass |
| `git diff --check` | pass |
| `python3 tools/test_bench_java_compare.py` | 4 pass |

Failing-first evidence: class route tests failed against extracted routing (rank skip entering a node, uneven rows entering a node, overlapping parallel labels). State and component suites failed to compile before their models existed; component geometry tests then failed against a stub renderer. Integration, 1,000-node stress and cumulative-limit tests passed when first added because the earlier slices already covered that behavior. Internal geometry unit tests were written with the core extraction, so their failing-first state is a missing-module compile failure only.

Native resvg 0.45.1 rasterizations (temporary development project, bundled font) of the class, class-routing, state and component examples were inspected. Findings: routes and labels avoid nodes; cyclic class groups collapse into one wide row; dense rank-skipping produces long lane detours and edge-edge crossings. No visual regression needing a fix was found.

## Official Java reference checks

PlantUML 1.2026.8 GPLv2 JAR, SHA-256 `b9cb75509d9048c9832e48b678cef7b4fec3367151c42043f21d1769128886ff`, OpenJDK 27, Graphviz 16.1.0. The language target remains 1.2026.9, which was not executed.

`tools/java_reference_check.py` feeds identical bytes from [twelve fixtures](../tests/reference/graph-families/) (six per family: aliases, labels and escaping, self/parallel edges, reverse links or implicit states, disconnected/cyclic topology, pseudostates or bracket endpoints) to both engines. All twelve are accepted by Java and native, both produce well-formed SVG, and all selected labels are present. [Records](benchmark-data/graph-families-reference-checks.jsonl).

One deviation was found and the fixture adjusted: Java renders the link label `enqueue "job"` as text runs `enqueue` and `job`, so it interprets quotes in labels. The native renderer keeps the quotes literally. Rich label markup is a known gap.

This is acceptance and label presence only. It does not prove semantic or visual equivalence.

## Performance

Native warm library stage timings use five warmups and 30 samples ([raw](benchmark-data/graph-families-native.jsonl); the environment record notes that only an untracked evidence file was dirty). Medians on Intel i7-10750H, Rust 1.98.1, release with thin LTO, shared machine without pinning:

| Fixture | Source bytes | SVG bytes | Parse | Layout | Full render | Full p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| state-100 | 2922 | 56920 | 0.124 ms | 0.204 ms | 0.991 ms | 1.021 ms |
| state-1000 | 33609 | 586189 | 1.674 ms | 2.027 ms | 10.851 ms | 11.331 ms |
| component-100 | 3322 | 86375 | 0.148 ms | 0.221 ms | 1.344 ms | 1.357 ms |
| component-1000 | 37609 | 883683 | 1.668 ms | 2.226 ms | 14.317 ms | 14.941 ms |

Fixtures are committed in `benches/fixtures/graph-families/`: a chain plus a back edge from every tenth node to five nodes earlier, with short ASCII labels.

A fresh pre-change baseline at `f2c3765` ([raw](benchmark-data/graph-families-baseline.jsonl)) was compared with unchanged fixtures. The first post-change run showed sequence parse medians 22-27% slower, because family selection scanned every statement for arrows. `22f61f5` skips that scan for statements without `[`. In the final run no unchanged fixture stage is more than 20% slower than baseline. Example: sequence-100 parse 0.059 ms vs 0.054 ms baseline (+9%), full render 0.801 ms vs 0.770 ms (+4%). Cycle-100 full render went from 1.202 ms to 0.968 ms; its layout is now a different routing algorithm.

### Java comparison at the implementation revision

`tools/bench_java_compare.py` ran twice on source `22f61f5` (recorded HEAD `4064ba4`, evidence-only): the four default cases, then the two committed 100-node cases with `--fixture-dir benches/fixtures/graph-families`. Java uses 50 warmups and 30 warm library samples. Cold CLI uses 30 alternating pairs with identical stdin bytes. Native warm values come from the harness rerun of the native benchmark during each run. The second run's `git_dirty` flag is set only by the first run's untracked output file. Native binary SHA-256 `9badd42fbef6218ef3e7aa1dfe42acc53cf5cb6527fb281af1232fd4343e9aa8`. Raw data: [default cases](benchmark-data/graph-families-java-comparison-default.jsonl), [graph cases](benchmark-data/graph-families-java-comparison-graphs.jsonl).

| Case | Rust warm | Java warm | Rust cold CLI | Java cold CLI | Rust SVG bytes | Java SVG bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| sequence-10 | 0.178 ms | 4.491 ms | 1.208 ms | 582.0 ms | 3681 | 5322 |
| sequence-100 | 0.718 ms | 11.529 ms | 1.954 ms | 694.8 ms | 29645 | 38859 |
| sequence-1000 | 7.101 ms | 64.815 ms | 8.844 ms | 1141.5 ms | 295406 | 381183 |
| cycle-100 | 1.036 ms | 54.774 ms | 2.537 ms | 1198.3 ms | 55019 | 195822 |
| state-100 | 1.105 ms | 55.351 ms | 2.426 ms | 975.2 ms | 56920 | 98559 |
| component-100 | 1.346 ms | 47.261 ms | 2.913 ms | 960.6 ms | 86375 | 126796 |

Medians shown; p95 and all samples are in the raw files. Outputs of both engines were validated for SVG structure and every expected node and edge label before timing. The engines produce different layouts and feature sets: Java is the full implementation with Graphviz, the native renderer is a subset. These numbers are fixture-specific observations, not a general speedup or parity claim. Earlier comparison files remain historical and are not replaced.

### Dot-engine class timings

Class-family timings for the opt-in `dot-engine` backend against the orthogonal baseline, measured 2026-12-31 at source revision `3debc58` (documentation and test fixes only since the product code measured). Host: Apple M5 Pro, macOS (Darwin 27.2.0, arm64), Rust 1.100.1, release profile with thin LTO and one codegen unit, bundled Liberation Sans. The five acceptance fixtures (`examples/diagrams/{classes,class-packages,class-routing,cyclic-classes}.puml` and `tests/reference/dot-engine/class-accents.puml`) were rendered through both backends; SVG byte counts matched the warm-library runs exactly, and every cold run exited 0.

Warm library: `render_svg` end-to-end (preprocess, parse, validate, layout, generate) in a single release test process, 5 warmups then 30 samples per backend per fixture; median is sorted sample 16 and p95 sorted sample 29, following the convention in [benchmarks.md](benchmarks.md#warm-library-rendering). Cold CLI: 11 fresh processes per backend per fixture, timed with Python `subprocess` + `perf_counter` around process launch, file read, render and stdout capture, no warmup; the median is reported. The first cold `classes` run of each backend was a page-in outlier (42.6 ms orthogonal, 58.1 ms dot); medians are unaffected.

| Fixture | Backend | Source bytes | SVG bytes | Warm median | Warm p95 | Cold median |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| classes | orthogonal | 242 | 2727 | 0.085 ms | 0.107 ms | 2.358 ms |
| classes | dot | 242 | 2584 | 0.255 ms | 0.323 ms | 2.669 ms |
| class-packages | orthogonal | 234 | 3243 | 0.051 ms | 0.053 ms | 2.294 ms |
| class-packages | dot | 234 | 3587 | 0.529 ms | 0.704 ms | 2.978 ms |
| class-routing | orthogonal | 479 | 6361 | 0.153 ms | 0.173 ms | 2.364 ms |
| class-routing | dot | 479 | 6683 | 0.518 ms | 0.641 ms | 3.181 ms |
| cyclic-classes | orthogonal | 305 | 3935 | 0.066 ms | 0.069 ms | 2.275 ms |
| cyclic-classes | dot | 305 | 4697 | 0.339 ms | 0.362 ms | 3.019 ms |
| class-accents | orthogonal | 156 | 1682 | 0.011 ms | 0.012 ms | 2.228 ms |
| class-accents | dot | 156 | 1748 | 0.067 ms | 0.067 ms | 2.525 ms |

The dot backend is slower than the orthogonal baseline in the warm library on every fixture (it parses and lays out through `graphviz-pure` and extracts JSON geometry); cold CLI medians are dominated by process startup and differ by less than a millisecond. These are single-machine observations on small fixtures and not a general performance claim; do not present them as a ratio or a guarantee. Parity for these fixtures is recorded separately in [dot-engine evidence](../tests/reference/dot-engine/EVIDENCE.md).

Raw samples (all runs, ms; warm arrays are in collection order, 30 each; cold arrays are sorted, 11 each):

```text
WARM classes orthogonal: 0.110, 0.107, 0.087, 0.096, 0.085, 0.103, 0.084, 0.093, 0.093, 0.085, 0.083, 0.088, 0.082, 0.082, 0.095, 0.086, 0.084, 0.089, 0.086, 0.082, 0.082, 0.083, 0.083, 0.082, 0.081, 0.082, 0.082, 0.084, 0.082, 0.091
WARM classes dot: 0.341, 0.323, 0.265, 0.311, 0.282, 0.310, 0.282, 0.272, 0.266, 0.262, 0.259, 0.256, 0.256, 0.255, 0.255, 0.254, 0.254, 0.254, 0.256, 0.242, 0.219, 0.219, 0.218, 0.243, 0.249, 0.234, 0.223, 0.218, 0.218, 0.215
WARM class-packages orthogonal: 0.052, 0.052, 0.053, 0.052, 0.052, 0.052, 0.051, 0.051, 0.056, 0.051, 0.051, 0.050, 0.050, 0.050, 0.050, 0.050, 0.051, 0.050, 0.051, 0.050, 0.051, 0.051, 0.050, 0.051, 0.051, 0.051, 0.052, 0.051, 0.047, 0.044
WARM class-packages dot: 0.515, 0.512, 0.644, 0.994, 0.704, 0.619, 0.577, 0.558, 0.555, 0.544, 0.614, 0.578, 0.549, 0.543, 0.532, 0.533, 0.529, 0.517, 0.493, 0.478, 0.462, 0.456, 0.455, 0.449, 0.449, 0.449, 0.448, 0.448, 0.450, 0.448
WARM class-routing orthogonal: 0.170, 0.173, 0.173, 0.167, 0.168, 0.167, 0.167, 0.167, 0.166, 0.167, 0.168, 0.168, 0.166, 0.167, 0.150, 0.147, 0.148, 0.148, 0.147, 0.148, 0.148, 0.147, 0.146, 0.147, 0.147, 0.148, 0.153, 0.147, 0.146, 0.146
WARM class-routing dot: 0.642, 0.641, 0.639, 0.638, 0.614, 0.572, 0.572, 0.573, 0.571, 0.577, 0.571, 0.570, 0.557, 0.517, 0.516, 0.515, 0.517, 0.516, 0.518, 0.516, 0.515, 0.517, 0.514, 0.517, 0.513, 0.512, 0.511, 0.511, 0.518, 0.511
WARM cyclic-classes orthogonal: 0.067, 0.068, 0.067, 0.069, 0.068, 0.067, 0.067, 0.067, 0.068, 0.067, 0.069, 0.066, 0.065, 0.065, 0.065, 0.065, 0.065, 0.066, 0.066, 0.065, 0.065, 0.065, 0.065, 0.065, 0.066, 0.066, 0.065, 0.065, 0.065, 0.066
WARM cyclic-classes dot: 0.364, 0.362, 0.343, 0.340, 0.340, 0.340, 0.339, 0.339, 0.339, 0.339, 0.339, 0.338, 0.339, 0.339, 0.345, 0.339, 0.323, 0.323, 0.323, 0.323, 0.323, 0.323, 0.323, 0.323, 0.322, 0.324, 0.323, 0.323, 0.325, 0.322
WARM class-accents orthogonal: 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.012, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011
WARM class-accents dot: 0.067, 0.068, 0.067, 0.066, 0.067, 0.067, 0.067, 0.067, 0.066, 0.066, 0.067, 0.066, 0.067, 0.067, 0.066, 0.067, 0.066, 0.067, 0.066, 0.067, 0.067, 0.066, 0.067, 0.066, 0.066, 0.066, 0.067, 0.066, 0.066, 0.066
COLD classes orthogonal: 2.103, 2.201, 2.204, 2.258, 2.268, 2.358, 2.439, 2.481, 2.513, 2.524, 42.581
COLD classes dot: 2.410, 2.486, 2.602, 2.645, 2.667, 2.669, 2.825, 2.949, 3.005, 3.050, 58.067
COLD class-packages orthogonal: 2.036, 2.103, 2.121, 2.136, 2.157, 2.294, 2.315, 2.341, 2.412, 2.418, 2.498
COLD class-packages dot: 2.774, 2.836, 2.912, 2.912, 2.913, 2.978, 2.982, 2.993, 3.002, 3.117, 3.150
COLD class-routing orthogonal: 2.219, 2.250, 2.262, 2.315, 2.330, 2.364, 2.382, 2.388, 2.389, 2.442, 2.475
COLD class-routing dot: 2.993, 3.026, 3.034, 3.069, 3.070, 3.181, 3.211, 3.260, 3.263, 3.291, 3.459
COLD cyclic-classes orthogonal: 2.188, 2.228, 2.242, 2.261, 2.270, 2.275, 2.338, 2.358, 2.366, 2.376, 2.443
COLD cyclic-classes dot: 2.924, 2.941, 2.951, 2.954, 3.013, 3.019, 3.051, 3.107, 3.137, 3.181, 3.226
COLD class-accents orthogonal: 2.092, 2.136, 2.153, 2.161, 2.207, 2.228, 2.257, 2.270, 2.274, 2.283, 2.312
COLD class-accents dot: 2.431, 2.432, 2.444, 2.456, 2.492, 2.525, 2.578, 2.596, 2.601, 2.646, 2.768
```

Regeneration: the warm numbers came from a temporary integration test (`tests/dot_engine_timing_tmp.rs`, deleted after the run) calling `render_svg` 5 warmups + 30 samples per backend/fixture, run as `cargo test --release --offline --features dot-engine --test dot_engine_timing_tmp -- --nocapture`; the cold numbers came from release binaries built with `cargo build --release --offline --features cli` and `cargo build --release --offline --features cli,dot-engine` (copied to distinct names), timed 11 times each by a Python `subprocess`/`perf_counter` script over the five fixtures (orthogonal binary on the five files, dot binary with `--layout dot`). The raw arrays above are the complete output of those runs; no separate raw sample files were retained, and the temporary harness and script lived outside the committed tree.

### Dot-engine timings for the remaining families

Timings for the five families added after the class slice, measured 2027-01-01 at source revision `a0e8d9d` (documentation-only changes since). Host: Apple M5 Pro, macOS (Darwin 27.2.0, arm64), Rust 1.100.1, release profile with thin LTO and one codegen unit, bundled Liberation Sans. The fixtures are the 40 non-note acceptance fixtures in `tests/reference/dot-engine/` (the five `-notes` chains and five single-note fixtures are excluded; the class fixtures are recorded in the class section above). SVG byte counts matched between the warm-library and cold-CLI runs exactly for all 80 backend/fixture combinations, and every cold run exited 0.

Warm library: `render_svg` end-to-end (preprocess, parse, validate, layout, generate) in a single release test process, 5 warmups then 30 samples per backend per fixture; median is the 16th smallest sample and p95 the 29th smallest, following the convention in [benchmarks.md](benchmarks.md#warm-library-rendering). Cold CLI: 11 fresh processes per backend per fixture, timed with Python `subprocess` + `perf_counter` around process launch, file read, render and stdout capture, no warmup; the median (6th smallest) is reported.

#### State fixtures

| Fixture | Backend | Source bytes | SVG bytes | Warm median | Warm p95 | Cold median |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| state-basic | orthogonal | 349 | 4013 | 0.052 ms | 0.064 ms | 2.484 ms |
| state-basic | dot | 349 | 4260 | 0.321 ms | 0.349 ms | 2.908 ms |
| state-topology | orthogonal | 150 | 2533 | 0.023 ms | 0.023 ms | 2.436 ms |
| state-topology | dot | 150 | 2933 | 0.221 ms | 0.225 ms | 2.900 ms |
| state-self-parallel | orthogonal | 132 | 1953 | 0.014 ms | 0.014 ms | 2.255 ms |
| state-self-parallel | dot | 132 | 2257 | 0.153 ms | 0.166 ms | 2.731 ms |
| state-labels | orthogonal | 164 | 2008 | 0.013 ms | 0.014 ms | 2.217 ms |
| state-labels | dot | 164 | 2178 | 0.102 ms | 0.103 ms | 2.678 ms |
| state-pseudostates | orthogonal | 104 | 2198 | 0.018 ms | 0.018 ms | 2.219 ms |
| state-pseudostates | dot | 104 | 2361 | 0.162 ms | 0.165 ms | 2.819 ms |
| state-composites | orthogonal | 3360 | 24148 | 0.161 ms | 0.164 ms | 2.499 ms |
| state-composites | dot | 3360 | 30661 | 2.524 ms | 2.773 ms | 6.246 ms |
| state-declaration-order | orthogonal | 110 | 2398 | 0.014 ms | 0.014 ms | 2.170 ms |
| state-declaration-order | dot | 110 | 2566 | 0.107 ms | 0.108 ms | 2.653 ms |

#### Component fixtures

| Fixture | Backend | Source bytes | SVG bytes | Warm median | Warm p95 | Cold median |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| component-basic | orthogonal | 269 | 4822 | 0.041 ms | 0.045 ms | 2.289 ms |
| component-basic | dot | 269 | 5025 | 0.244 ms | 0.288 ms | 2.961 ms |
| component-packages | orthogonal | 251 | 4678 | 0.024 ms | 0.026 ms | 2.196 ms |
| component-packages | dot | 251 | 4702 | 0.272 ms | 0.322 ms | 2.985 ms |
| component-topology | orthogonal | 166 | 3946 | 0.023 ms | 0.024 ms | 2.240 ms |
| component-topology | dot | 166 | 4031 | 0.172 ms | 0.219 ms | 2.835 ms |
| component-aliases | orthogonal | 167 | 3449 | 0.016 ms | 0.016 ms | 2.119 ms |
| component-aliases | dot | 167 | 3415 | 0.111 ms | 0.112 ms | 2.663 ms |
| component-labels | orthogonal | 139 | 2821 | 0.012 ms | 0.013 ms | 2.126 ms |
| component-labels | dot | 139 | 2866 | 0.093 ms | 0.109 ms | 2.644 ms |
| component-reverse | orthogonal | 142 | 2807 | 0.014 ms | 0.014 ms | 2.294 ms |
| component-reverse | dot | 142 | 2840 | 0.110 ms | 0.112 ms | 2.629 ms |
| component-self-parallel | orthogonal | 121 | 2654 | 0.017 ms | 0.018 ms | 2.132 ms |
| component-self-parallel | dot | 121 | 2813 | 0.135 ms | 0.149 ms | 2.720 ms |

#### Object fixtures

| Fixture | Backend | Source bytes | SVG bytes | Warm median | Warm p95 | Cold median |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| object-basic | orthogonal | 338 | 4192 | 0.029 ms | 0.031 ms | 2.256 ms |
| object-basic | dot | 338 | 3981 | 0.205 ms | 0.238 ms | 2.831 ms |
| object-fields | orthogonal | 152 | 1835 | 0.012 ms | 0.012 ms | 2.207 ms |
| object-fields | dot | 152 | 1738 | 0.061 ms | 0.062 ms | 2.582 ms |
| object-ownership | orthogonal | 181 | 3285 | 0.020 ms | 0.020 ms | 2.210 ms |
| object-ownership | dot | 181 | 3276 | 0.205 ms | 0.206 ms | 2.879 ms |
| object-self-parallel | orthogonal | 130 | 2057 | 0.018 ms | 0.018 ms | 2.243 ms |
| object-self-parallel | dot | 130 | 2215 | 0.133 ms | 0.141 ms | 2.707 ms |
| object-topology | orthogonal | 153 | 2681 | 0.021 ms | 0.021 ms | 2.174 ms |
| object-topology | dot | 153 | 2817 | 0.173 ms | 0.192 ms | 2.765 ms |
| object-aliases | orthogonal | 142 | 1599 | 0.010 ms | 0.010 ms | 2.155 ms |
| object-aliases | dot | 142 | 1644 | 0.076 ms | 0.077 ms | 2.590 ms |
| object-escapes | orthogonal | 88 | 1356 | 0.008 ms | 0.008 ms | 2.080 ms |
| object-escapes | dot | 88 | 1322 | 0.057 ms | 0.058 ms | 2.614 ms |

#### Use case fixtures

| Fixture | Backend | Source bytes | SVG bytes | Warm median | Warm p95 | Cold median |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| usecase-basic | orthogonal | 317 | 3998 | 0.029 ms | 0.048 ms | 2.204 ms |
| usecase-basic | dot | 317 | 4003 | 0.183 ms | 0.188 ms | 2.832 ms |
| usecase-boundary | orthogonal | 277 | 3177 | 0.021 ms | 0.022 ms | 2.181 ms |
| usecase-boundary | dot | 277 | 3330 | 0.172 ms | 0.198 ms | 2.868 ms |
| usecase-direction | orthogonal | 169 | 2438 | 0.016 ms | 0.016 ms | 2.136 ms |
| usecase-direction | dot | 169 | 2549 | 0.133 ms | 0.141 ms | 2.675 ms |
| usecase-escapes | orthogonal | 111 | 1159 | 0.008 ms | 0.008 ms | 2.117 ms |
| usecase-escapes | dot | 111 | 1224 | 0.057 ms | 0.062 ms | 2.566 ms |
| usecase-aliases | orthogonal | 135 | 1809 | 0.012 ms | 0.013 ms | 2.137 ms |
| usecase-aliases | dot | 135 | 1897 | 0.066 ms | 0.068 ms | 2.524 ms |
| usecase-labels | orthogonal | 151 | 1831 | 0.013 ms | 0.013 ms | 2.133 ms |
| usecase-labels | dot | 151 | 1883 | 0.091 ms | 0.093 ms | 2.554 ms |
| usecase-self-parallel | orthogonal | 120 | 1810 | 0.011 ms | 0.012 ms | 2.157 ms |
| usecase-self-parallel | dot | 120 | 1876 | 0.104 ms | 0.105 ms | 2.607 ms |
| usecase-topology | orthogonal | 133 | 2298 | 0.014 ms | 0.015 ms | 2.257 ms |
| usecase-topology | dot | 133 | 2242 | 0.125 ms | 0.134 ms | 2.749 ms |

#### C4 fixtures

| Fixture | Backend | Source bytes | SVG bytes | Warm median | Warm p95 | Cold median |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| c4-back-birel | orthogonal | 232 | 2972 | 0.018 ms | 0.018 ms | 2.231 ms |
| c4-back-birel | dot | 232 | 2899 | 0.124 ms | 0.130 ms | 2.744 ms |
| c4-component | orthogonal | 459 | 7587 | 0.049 ms | 0.052 ms | 2.247 ms |
| c4-component | dot | 459 | 8825 | 0.229 ms | 0.252 ms | 2.859 ms |
| c4-component-example | orthogonal | 1111 | 13360 | 0.105 ms | 0.112 ms | 2.438 ms |
| c4-component-example | dot | 1111 | 24804 | 0.497 ms | 0.565 ms | 3.425 ms |
| c4-container | orthogonal | 458 | 7897 | 0.048 ms | 0.049 ms | 2.267 ms |
| c4-container | dot | 458 | 9525 | 0.234 ms | 0.251 ms | 2.837 ms |
| c4-container-example | orthogonal | 1186 | 14671 | 0.111 ms | 0.138 ms | 2.424 ms |
| c4-container-example | dot | 1186 | 26642 | 0.775 ms | 0.952 ms | 3.810 ms |
| c4-context | orthogonal | 940 | 9977 | 0.074 ms | 0.076 ms | 2.292 ms |
| c4-context | dot | 940 | 24427 | 0.431 ms | 0.439 ms | 3.300 ms |
| c4-edge-wrap | orthogonal | 368 | 3524 | 0.025 ms | 0.026 ms | 2.192 ms |
| c4-edge-wrap | dot | 368 | 6995 | 0.165 ms | 0.174 ms | 2.812 ms |
| c4-legend | orthogonal | 303 | 5639 | 0.032 ms | 0.032 ms | 2.192 ms |
| c4-legend | dot | 303 | 7145 | 0.194 ms | 0.226 ms | 2.871 ms |
| c4-nested-boundaries | orthogonal | 466 | 5966 | 0.036 ms | 0.036 ms | 2.201 ms |
| c4-nested-boundaries | dot | 466 | 6590 | 0.319 ms | 0.324 ms | 3.092 ms |
| c4-person | orthogonal | 168 | 2248 | 0.011 ms | 0.011 ms | 2.220 ms |
| c4-person | dot | 168 | 2526 | 0.066 ms | 0.082 ms | 2.535 ms |
| c4-system | orthogonal | 420 | 8057 | 0.048 ms | 0.049 ms | 2.251 ms |
| c4-system | dot | 420 | 8802 | 0.228 ms | 0.264 ms | 2.993 ms |

The dot backend is slower than the orthogonal baseline in the warm library on every fixture (it parses and lays out through `graphviz-pure` and extracts JSON geometry); cold CLI medians are dominated by process startup and differ by less than a millisecond on the small fixtures, more on `state-composites`. These are single-machine observations on small fixtures and not a general performance claim; do not present them as a ratio or a guarantee. Parity for these fixtures is recorded separately in [dot-engine evidence](../tests/reference/dot-engine/EVIDENCE.md).

Raw samples (all runs, ms; warm arrays are in collection order, 30 each; cold arrays are sorted, 11 each):

```text
WARM state-basic orthogonal: 0.067, 0.057, 0.058, 0.062, 0.064, 0.058, 0.054, 0.052, 0.053, 0.051, 0.051, 0.052, 0.051, 0.051, 0.056, 0.056, 0.052, 0.051, 0.051, 0.052, 0.051, 0.051, 0.052, 0.051, 0.051, 0.052, 0.052, 0.051, 0.051, 0.051
WARM state-basic dot: 0.336, 0.336, 0.334, 0.342, 0.349, 0.342, 0.351, 0.327, 0.336, 0.333, 0.321, 0.324, 0.315, 0.321, 0.321, 0.325, 0.316, 0.321, 0.314, 0.312, 0.309, 0.309, 0.306, 0.290, 0.291, 0.291, 0.299, 0.291, 0.290, 0.291
WARM state-topology orthogonal: 0.024, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023
WARM state-topology dot: 0.225, 0.222, 0.222, 0.222, 0.222, 0.223, 0.222, 0.223, 0.222, 0.222, 0.222, 0.221, 0.221, 0.226, 0.221, 0.221, 0.221, 0.221, 0.220, 0.214, 0.212, 0.213, 0.212, 0.212, 0.212, 0.217, 0.213, 0.213, 0.212, 0.213
WARM state-self-parallel orthogonal: 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.015, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014
WARM state-self-parallel dot: 0.166, 0.162, 0.160, 0.155, 0.153, 0.153, 0.153, 0.155, 0.153, 0.153, 0.153, 0.152, 0.152, 0.153, 0.156, 0.170, 0.154, 0.153, 0.153, 0.152, 0.159, 0.152, 0.163, 0.153, 0.152, 0.152, 0.153, 0.152, 0.152, 0.152
WARM state-labels orthogonal: 0.014, 0.014, 0.014, 0.013, 0.019, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.014
WARM state-labels dot: 0.103, 0.102, 0.103, 0.102, 0.102, 0.103, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102, 0.101, 0.102, 0.102, 0.102, 0.102, 0.102, 0.102
WARM state-pseudostates orthogonal: 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018
WARM state-pseudostates dot: 0.163, 0.162, 0.164, 0.162, 0.162, 0.162, 0.162, 0.162, 0.162, 0.163, 0.162, 0.165, 0.163, 0.163, 0.162, 0.162, 0.162, 0.162, 0.162, 0.161, 0.162, 0.162, 0.162, 0.162, 0.162, 0.168, 0.162, 0.162, 0.162, 0.162
WARM state-composites orthogonal: 0.164, 0.164, 0.163, 0.163, 0.163, 0.162, 0.161, 0.161, 0.164, 0.162, 0.162, 0.161, 0.160, 0.161, 0.161, 0.160, 0.161, 0.161, 0.161, 0.161, 0.161, 0.161, 0.161, 0.165, 0.161, 0.164, 0.162, 0.161, 0.162, 0.162
WARM state-composites dot: 2.478, 2.475, 2.470, 2.868, 2.637, 2.562, 2.575, 2.773, 2.599, 2.546, 2.636, 2.718, 2.567, 2.513, 2.666, 2.713, 2.583, 2.547, 2.515, 2.512, 2.491, 2.483, 2.524, 2.497, 2.486, 2.492, 2.514, 2.495, 2.470, 2.466
WARM state-declaration-order orthogonal: 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.013, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.013, 0.014, 0.014, 0.014
WARM state-declaration-order dot: 0.108, 0.108, 0.108, 0.107, 0.107, 0.107, 0.107, 0.114, 0.108, 0.107, 0.108, 0.107, 0.107, 0.106, 0.107, 0.106, 0.107, 0.106, 0.107, 0.107, 0.107, 0.107, 0.107, 0.106, 0.107, 0.106, 0.107, 0.107, 0.107, 0.107
WARM component-basic orthogonal: 0.042, 0.041, 0.041, 0.041, 0.041, 0.041, 0.041, 0.040, 0.041, 0.041, 0.041, 0.041, 0.041, 0.041, 0.040, 0.041, 0.040, 0.041, 0.041, 0.045, 0.041, 0.041, 0.041, 0.041, 0.048, 0.041, 0.041, 0.041, 0.041, 0.041
WARM component-basic dot: 0.245, 0.244, 0.244, 0.244, 0.245, 0.247, 0.243, 0.248, 0.244, 0.244, 0.243, 0.242, 0.327, 0.288, 0.262, 0.249, 0.245, 0.243, 0.241, 0.246, 0.241, 0.240, 0.239, 0.240, 0.240, 0.239, 0.244, 0.239, 0.240, 0.240
WARM component-packages orthogonal: 0.024, 0.024, 0.024, 0.024, 0.024, 0.024, 0.029, 0.024, 0.024, 0.024, 0.024, 0.024, 0.024, 0.024, 0.024, 0.024, 0.026, 0.024, 0.024, 0.024, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.024, 0.023
WARM component-packages dot: 0.271, 0.270, 0.269, 0.270, 0.270, 0.269, 0.270, 0.270, 0.269, 0.269, 0.322, 0.353, 0.306, 0.292, 0.280, 0.276, 0.274, 0.276, 0.273, 0.272, 0.271, 0.271, 0.271, 0.272, 0.272, 0.271, 0.272, 0.273, 0.271, 0.272
WARM component-topology orthogonal: 0.026, 0.024, 0.024, 0.024, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023, 0.023
WARM component-topology dot: 0.172, 0.172, 0.172, 0.171, 0.171, 0.171, 0.171, 0.171, 0.171, 0.171, 0.171, 0.171, 0.171, 0.171, 0.219, 0.230, 0.199, 0.182, 0.182, 0.175, 0.172, 0.172, 0.172, 0.172, 0.172, 0.172, 0.171, 0.171, 0.171, 0.172
WARM component-aliases orthogonal: 0.017, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016
WARM component-aliases dot: 0.110, 0.110, 0.110, 0.110, 0.110, 0.110, 0.109, 0.110, 0.110, 0.110, 0.110, 0.112, 0.111, 0.111, 0.112, 0.111, 0.111, 0.111, 0.112, 0.111, 0.112, 0.111, 0.111, 0.111, 0.111, 0.111, 0.111, 0.111, 0.111, 0.111
WARM component-labels orthogonal: 0.012, 0.012, 0.013, 0.012, 0.012, 0.012, 0.012, 0.012, 0.013, 0.012, 0.013, 0.012, 0.012, 0.013, 0.012, 0.012, 0.012, 0.012, 0.013, 0.012, 0.012, 0.013, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012
WARM component-labels dot: 0.093, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.092, 0.109, 0.135, 0.106, 0.099, 0.096, 0.095, 0.094, 0.094, 0.094, 0.094, 0.093, 0.093, 0.093, 0.093, 0.093
WARM component-reverse orthogonal: 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.013, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014
WARM component-reverse dot: 0.111, 0.111, 0.111, 0.111, 0.111, 0.110, 0.111, 0.111, 0.110, 0.110, 0.112, 0.110, 0.110, 0.110, 0.110, 0.110, 0.110, 0.115, 0.110, 0.111, 0.111, 0.110, 0.110, 0.111, 0.110, 0.110, 0.110, 0.110, 0.110, 0.110
WARM component-self-parallel orthogonal: 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.025, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.017, 0.018, 0.018
WARM component-self-parallel dot: 0.143, 0.137, 0.135, 0.143, 0.135, 0.135, 0.135, 0.135, 0.135, 0.143, 0.136, 0.135, 0.135, 0.135, 0.135, 0.135, 0.135, 0.135, 0.175, 0.149, 0.140, 0.137, 0.136, 0.135, 0.135, 0.134, 0.134, 0.134, 0.134, 0.134
WARM object-basic orthogonal: 0.029, 0.030, 0.032, 0.030, 0.031, 0.029, 0.029, 0.029, 0.029, 0.028, 0.029, 0.029, 0.029, 0.029, 0.030, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029
WARM object-basic dot: 0.213, 0.207, 0.206, 0.206, 0.205, 0.205, 0.212, 0.206, 0.205, 0.205, 0.204, 0.205, 0.207, 0.205, 0.206, 0.205, 0.205, 0.206, 0.206, 0.205, 0.205, 0.205, 0.206, 0.205, 0.205, 0.204, 0.207, 0.205, 0.238, 0.247
WARM object-fields orthogonal: 0.012, 0.011, 0.012, 0.012, 0.012, 0.012, 0.011, 0.012, 0.012, 0.012, 0.011, 0.012, 0.011, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.024, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012
WARM object-fields dot: 0.061, 0.061, 0.061, 0.061, 0.061, 0.061, 0.061, 0.061, 0.061, 0.062, 0.062, 0.062, 0.061, 0.062, 0.061, 0.061, 0.061, 0.061, 0.062, 0.061, 0.061, 0.061, 0.061, 0.061, 0.061, 0.061, 0.061, 0.062, 0.062, 0.061
WARM object-ownership orthogonal: 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.020, 0.019, 0.020, 0.020, 0.020, 0.020, 0.019, 0.020, 0.020, 0.019, 0.020, 0.020, 0.020, 0.020, 0.020
WARM object-ownership dot: 0.205, 0.205, 0.205, 0.205, 0.205, 0.204, 0.205, 0.205, 0.205, 0.204, 0.206, 0.205, 0.205, 0.204, 0.204, 0.205, 0.204, 0.205, 0.204, 0.205, 0.204, 0.205, 0.204, 0.216, 0.205, 0.205, 0.204, 0.204, 0.205, 0.204
WARM object-self-parallel orthogonal: 0.018, 0.018, 0.018, 0.018, 0.018, 0.017, 0.018, 0.018, 0.018, 0.017, 0.018, 0.017, 0.018, 0.018, 0.018, 0.018, 0.017, 0.018, 0.017, 0.018, 0.018, 0.018, 0.017, 0.018, 0.018, 0.017, 0.018, 0.017, 0.018, 0.018
WARM object-self-parallel dot: 0.135, 0.133, 0.133, 0.133, 0.133, 0.133, 0.132, 0.132, 0.141, 0.133, 0.132, 0.132, 0.132, 0.132, 0.132, 0.133, 0.141, 0.134, 0.134, 0.133, 0.133, 0.133, 0.133, 0.133, 0.133, 0.137, 0.134, 0.133, 0.133, 0.133
WARM object-topology orthogonal: 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021
WARM object-topology dot: 0.173, 0.172, 0.172, 0.172, 0.172, 0.172, 0.172, 0.207, 0.192, 0.181, 0.176, 0.174, 0.174, 0.173, 0.173, 0.172, 0.173, 0.177, 0.173, 0.173, 0.173, 0.172, 0.172, 0.173, 0.173, 0.173, 0.173, 0.173, 0.173, 0.173
WARM object-aliases orthogonal: 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.010, 0.011, 0.010, 0.010, 0.010, 0.010, 0.010
WARM object-aliases dot: 0.077, 0.076, 0.076, 0.077, 0.077, 0.076, 0.077, 0.076, 0.076, 0.076, 0.076, 0.076, 0.076, 0.076, 0.076, 0.076, 0.077, 0.077, 0.076, 0.076, 0.077, 0.077, 0.076, 0.077, 0.076, 0.076, 0.077, 0.076, 0.076, 0.076
WARM object-escapes orthogonal: 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008
WARM object-escapes dot: 0.058, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.058, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057
WARM usecase-basic orthogonal: 0.029, 0.029, 0.029, 0.029, 0.029, 0.030, 0.029, 0.029, 0.052, 0.048, 0.035, 0.031, 0.031, 0.030, 0.029, 0.029, 0.030, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.029, 0.030, 0.029
WARM usecase-basic dot: 0.184, 0.184, 0.183, 0.183, 0.183, 0.183, 0.183, 0.184, 0.183, 0.183, 0.187, 0.184, 0.182, 0.183, 0.183, 0.184, 0.186, 0.184, 0.182, 0.183, 0.183, 0.183, 0.182, 0.193, 0.184, 0.183, 0.184, 0.183, 0.188, 0.183
WARM usecase-boundary orthogonal: 0.021, 0.022, 0.021, 0.021, 0.022, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.022, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.021, 0.022, 0.022, 0.021, 0.021, 0.022, 0.022, 0.021, 0.021, 0.021
WARM usecase-boundary dot: 0.172, 0.176, 0.173, 0.197, 0.233, 0.198, 0.182, 0.177, 0.174, 0.173, 0.172, 0.172, 0.171, 0.172, 0.172, 0.171, 0.171, 0.176, 0.171, 0.171, 0.170, 0.172, 0.170, 0.170, 0.170, 0.170, 0.170, 0.170, 0.170, 0.170
WARM usecase-direction orthogonal: 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.016, 0.015, 0.016, 0.016, 0.016, 0.015, 0.015, 0.016, 0.016, 0.016, 0.015, 0.016, 0.016, 0.015, 0.016, 0.016, 0.016
WARM usecase-direction dot: 0.133, 0.132, 0.133, 0.133, 0.133, 0.133, 0.133, 0.133, 0.133, 0.133, 0.133, 0.133, 0.133, 0.132, 0.133, 0.132, 0.141, 0.132, 0.132, 0.133, 0.132, 0.132, 0.132, 0.132, 0.132, 0.141, 0.133, 0.133, 0.133, 0.167
WARM usecase-escapes orthogonal: 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008, 0.008
WARM usecase-escapes dot: 0.058, 0.062, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.066, 0.057, 0.057, 0.057, 0.057, 0.058, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057, 0.057
WARM usecase-aliases orthogonal: 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.020, 0.012, 0.013, 0.012, 0.012, 0.013, 0.013, 0.012, 0.013, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012, 0.012
WARM usecase-aliases dot: 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.074, 0.066, 0.066, 0.065, 0.065, 0.066, 0.065, 0.068, 0.068, 0.066, 0.065, 0.065, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.065, 0.065, 0.065
WARM usecase-labels orthogonal: 0.013, 0.013, 0.013, 0.013, 0.012, 0.013, 0.013, 0.013, 0.012, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.013, 0.012, 0.013, 0.012, 0.013, 0.013, 0.013, 0.013, 0.013, 0.012, 0.012
WARM usecase-labels dot: 0.091, 0.091, 0.091, 0.107, 0.091, 0.093, 0.092, 0.092, 0.092, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091, 0.091
WARM usecase-self-parallel orthogonal: 0.012, 0.011, 0.012, 0.011, 0.011, 0.012, 0.012, 0.012, 0.011, 0.012, 0.011, 0.012, 0.012, 0.012, 0.011, 0.011, 0.011, 0.011, 0.011, 0.012, 0.011, 0.011, 0.012, 0.011, 0.011, 0.011, 0.012, 0.011, 0.011, 0.011
WARM usecase-self-parallel dot: 0.105, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.114, 0.105, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104, 0.104
WARM usecase-topology orthogonal: 0.014, 0.014, 0.015, 0.014, 0.015, 0.014, 0.015, 0.014, 0.023, 0.014, 0.014, 0.014, 0.014, 0.015, 0.014, 0.015, 0.014, 0.015, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.014, 0.015, 0.015
WARM usecase-topology dot: 0.125, 0.134, 0.126, 0.125, 0.150, 0.125, 0.125, 0.125, 0.125, 0.125, 0.127, 0.125, 0.125, 0.124, 0.125, 0.125, 0.125, 0.125, 0.125, 0.125, 0.125, 0.125, 0.125, 0.125, 0.125, 0.124, 0.125, 0.125, 0.125, 0.125
WARM c4-back-birel orthogonal: 0.019, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018, 0.018
WARM c4-back-birel dot: 0.137, 0.130, 0.128, 0.126, 0.125, 0.124, 0.124, 0.125, 0.125, 0.124, 0.124, 0.123, 0.124, 0.125, 0.123, 0.124, 0.124, 0.123, 0.123, 0.123, 0.124, 0.124, 0.123, 0.123, 0.123, 0.123, 0.123, 0.123, 0.123, 0.124
WARM c4-component orthogonal: 0.049, 0.049, 0.049, 0.052, 0.051, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.049, 0.059, 0.049, 0.049, 0.049, 0.049, 0.050, 0.049, 0.049
WARM c4-component dot: 0.229, 0.229, 0.229, 0.228, 0.238, 0.229, 0.229, 0.228, 0.228, 0.234, 0.228, 0.227, 0.287, 0.252, 0.241, 0.233, 0.231, 0.231, 0.230, 0.231, 0.227, 0.229, 0.230, 0.230, 0.228, 0.229, 0.228, 0.228, 0.229, 0.229
WARM c4-component-example orthogonal: 0.105, 0.106, 0.105, 0.105, 0.106, 0.105, 0.106, 0.105, 0.105, 0.105, 0.105, 0.105, 0.113, 0.105, 0.112, 0.104, 0.105, 0.105, 0.104, 0.104, 0.105, 0.105, 0.104, 0.105, 0.110, 0.104, 0.104, 0.103, 0.104, 0.104
WARM c4-component-example dot: 0.519, 0.511, 0.508, 0.501, 0.498, 0.497, 0.497, 0.496, 0.495, 0.495, 0.496, 0.507, 0.496, 0.496, 0.496, 0.498, 0.496, 0.603, 0.565, 0.523, 0.510, 0.501, 0.498, 0.495, 0.493, 0.490, 0.490, 0.490, 0.489, 0.490
WARM c4-container orthogonal: 0.048, 0.048, 0.048, 0.048, 0.056, 0.048, 0.048, 0.048, 0.048, 0.048, 0.049, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.047, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048
WARM c4-container dot: 0.251, 0.253, 0.241, 0.238, 0.236, 0.235, 0.233, 0.233, 0.234, 0.234, 0.233, 0.233, 0.233, 0.233, 0.233, 0.234, 0.234, 0.235, 0.233, 0.236, 0.233, 0.233, 0.242, 0.233, 0.234, 0.233, 0.233, 0.242, 0.233, 0.234
WARM c4-container-example orthogonal: 0.110, 0.110, 0.113, 0.112, 0.110, 0.110, 0.110, 0.109, 0.110, 0.116, 0.112, 0.110, 0.111, 0.110, 0.110, 0.110, 0.110, 0.111, 0.111, 0.111, 0.111, 0.152, 0.138, 0.124, 0.117, 0.114, 0.113, 0.115, 0.113, 0.112
WARM c4-container-example dot: 0.776, 0.762, 0.757, 0.756, 0.781, 0.963, 0.853, 0.809, 0.789, 0.782, 0.770, 0.771, 0.766, 0.765, 0.763, 0.763, 0.773, 0.899, 0.952, 0.884, 0.852, 0.806, 0.790, 0.775, 0.765, 0.757, 0.752, 0.751, 0.746, 0.790
WARM c4-context orthogonal: 0.074, 0.073, 0.074, 0.073, 0.075, 0.074, 0.074, 0.074, 0.075, 0.075, 0.075, 0.074, 0.073, 0.076, 0.074, 0.074, 0.074, 0.074, 0.074, 0.074, 0.074, 0.074, 0.075, 0.074, 0.074, 0.074, 0.074, 0.073, 0.076, 0.074
WARM c4-context dot: 0.425, 0.430, 0.425, 0.436, 0.429, 0.438, 0.430, 0.431, 0.434, 0.427, 0.437, 0.431, 0.427, 0.426, 0.438, 0.429, 0.433, 0.427, 0.427, 0.436, 0.439, 0.428, 0.428, 0.436, 0.431, 0.437, 0.430, 0.428, 0.436, 0.439
WARM c4-edge-wrap orthogonal: 0.026, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.026, 0.025, 0.025, 0.026, 0.026, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.025, 0.026, 0.025, 0.025, 0.025, 0.026, 0.025
WARM c4-edge-wrap dot: 0.177, 0.168, 0.166, 0.166, 0.166, 0.166, 0.167, 0.166, 0.166, 0.165, 0.166, 0.174, 0.166, 0.165, 0.165, 0.165, 0.165, 0.165, 0.165, 0.164, 0.164, 0.164, 0.164, 0.163, 0.164, 0.164, 0.164, 0.164, 0.164, 0.164
WARM c4-legend orthogonal: 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032, 0.032
WARM c4-legend dot: 0.193, 0.193, 0.192, 0.204, 0.192, 0.192, 0.192, 0.192, 0.226, 0.239, 0.213, 0.202, 0.197, 0.195, 0.195, 0.204, 0.194, 0.195, 0.194, 0.194, 0.202, 0.195, 0.194, 0.193, 0.193, 0.193, 0.201, 0.194, 0.193, 0.193
WARM c4-nested-boundaries orthogonal: 0.036, 0.036, 0.036, 0.036, 0.036, 0.035, 0.036, 0.036, 0.036, 0.035, 0.036, 0.036, 0.036, 0.036, 0.036, 0.036, 0.036, 0.035, 0.036, 0.036, 0.036, 0.036, 0.036, 0.036, 0.036, 0.036, 0.036, 0.037, 0.036, 0.036
WARM c4-nested-boundaries dot: 0.326, 0.321, 0.320, 0.321, 0.319, 0.321, 0.320, 0.320, 0.318, 0.319, 0.323, 0.318, 0.317, 0.318, 0.318, 0.317, 0.317, 0.317, 0.317, 0.320, 0.319, 0.318, 0.319, 0.324, 0.319, 0.318, 0.318, 0.319, 0.317, 0.317
WARM c4-person orthogonal: 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.020, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011, 0.011
WARM c4-person dot: 0.066, 0.066, 0.066, 0.065, 0.066, 0.066, 0.066, 0.073, 0.066, 0.067, 0.067, 0.066, 0.066, 0.066, 0.067, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.066, 0.075, 0.066, 0.089, 0.082, 0.073
WARM c4-system orthogonal: 0.049, 0.049, 0.049, 0.049, 0.049, 0.048, 0.049, 0.049, 0.049, 0.049, 0.049, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.049, 0.049, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.048, 0.049
WARM c4-system dot: 0.228, 0.229, 0.228, 0.227, 0.227, 0.228, 0.228, 0.231, 0.226, 0.227, 0.227, 0.227, 0.228, 0.233, 0.229, 0.229, 0.228, 0.228, 0.229, 0.228, 0.229, 0.227, 0.227, 0.229, 0.228, 0.227, 0.227, 0.241, 0.264, 0.267
COLD state-basic orthogonal: 2.211, 2.350, 2.461, 2.465, 2.478, 2.484, 2.495, 2.517, 2.566, 2.769, 3.324
COLD state-basic dot: 2.826, 2.863, 2.863, 2.874, 2.903, 2.908, 2.908, 2.920, 2.951, 3.061, 3.170
COLD state-topology orthogonal: 2.132, 2.213, 2.233, 2.300, 2.365, 2.436, 2.452, 2.463, 2.510, 2.611, 2.702
COLD state-topology dot: 2.641, 2.688, 2.772, 2.815, 2.886, 2.900, 2.936, 2.986, 3.072, 3.138, 3.253
COLD state-self-parallel orthogonal: 2.032, 2.124, 2.133, 2.210, 2.215, 2.255, 2.278, 2.417, 2.446, 2.452, 2.638
COLD state-self-parallel dot: 2.500, 2.627, 2.660, 2.687, 2.710, 2.731, 2.747, 2.795, 2.798, 2.851, 2.860
COLD state-labels orthogonal: 2.089, 2.102, 2.124, 2.154, 2.214, 2.217, 2.227, 2.256, 2.340, 2.376, 2.383
COLD state-labels dot: 2.559, 2.576, 2.579, 2.627, 2.673, 2.678, 2.707, 2.743, 2.747, 2.762, 2.849
COLD state-pseudostates orthogonal: 2.080, 2.106, 2.128, 2.153, 2.167, 2.219, 2.228, 2.251, 2.251, 2.315, 2.331
COLD state-pseudostates dot: 2.663, 2.715, 2.742, 2.763, 2.777, 2.819, 2.828, 2.830, 2.833, 2.840, 2.900
COLD state-composites orthogonal: 2.268, 2.373, 2.390, 2.439, 2.470, 2.499, 2.508, 2.529, 2.562, 2.572, 2.587
COLD state-composites dot: 5.959, 6.006, 6.077, 6.150, 6.152, 6.246, 6.265, 6.286, 6.296, 6.532, 6.542
COLD state-declaration-order orthogonal: 2.071, 2.106, 2.141, 2.159, 2.162, 2.170, 2.190, 2.208, 2.231, 2.232, 2.270
COLD state-declaration-order dot: 2.405, 2.471, 2.506, 2.567, 2.633, 2.653, 2.777, 2.813, 2.990, 3.000, 3.099
COLD component-basic orthogonal: 2.093, 2.163, 2.212, 2.214, 2.231, 2.289, 2.347, 2.357, 2.374, 2.408, 2.411
COLD component-basic dot: 2.860, 2.895, 2.901, 2.904, 2.949, 2.961, 3.010, 3.012, 3.044, 3.086, 3.093
COLD component-packages orthogonal: 2.108, 2.133, 2.151, 2.179, 2.194, 2.196, 2.205, 2.226, 2.309, 2.323, 2.350
COLD component-packages dot: 2.927, 2.961, 2.966, 2.968, 2.978, 2.985, 2.997, 3.005, 3.113, 3.118, 3.209
COLD component-topology orthogonal: 2.127, 2.146, 2.171, 2.220, 2.229, 2.240, 2.303, 2.323, 2.372, 2.415, 2.440
COLD component-topology dot: 2.703, 2.712, 2.723, 2.778, 2.797, 2.835, 2.860, 2.888, 2.890, 2.971, 2.975
COLD component-aliases orthogonal: 2.013, 2.056, 2.062, 2.087, 2.093, 2.119, 2.156, 2.210, 2.228, 2.303, 2.306
COLD component-aliases dot: 2.385, 2.466, 2.594, 2.623, 2.658, 2.663, 2.666, 2.679, 2.688, 2.741, 2.831
COLD component-labels orthogonal: 1.909, 2.046, 2.051, 2.094, 2.105, 2.126, 2.142, 2.142, 2.173, 2.175, 2.212
COLD component-labels dot: 2.515, 2.568, 2.619, 2.621, 2.641, 2.644, 2.651, 2.658, 2.771, 2.783, 2.887
COLD component-reverse orthogonal: 2.146, 2.160, 2.201, 2.221, 2.278, 2.294, 2.305, 2.324, 2.340, 2.438, 2.611
COLD component-reverse dot: 2.563, 2.576, 2.601, 2.609, 2.617, 2.629, 2.640, 2.666, 2.684, 2.741, 2.830
COLD component-self-parallel orthogonal: 2.076, 2.104, 2.114, 2.116, 2.125, 2.132, 2.158, 2.184, 2.215, 2.279, 2.474
COLD component-self-parallel dot: 2.458, 2.696, 2.701, 2.703, 2.719, 2.720, 2.720, 2.740, 2.801, 2.817, 3.053
COLD object-basic orthogonal: 2.154, 2.164, 2.184, 2.253, 2.254, 2.256, 2.260, 2.261, 2.285, 2.316, 2.342
COLD object-basic dot: 2.695, 2.778, 2.796, 2.802, 2.803, 2.831, 2.856, 2.954, 2.959, 2.966, 3.092
COLD object-fields orthogonal: 2.142, 2.148, 2.162, 2.185, 2.190, 2.207, 2.215, 2.248, 2.249, 2.287, 2.305
COLD object-fields dot: 2.459, 2.547, 2.555, 2.558, 2.559, 2.582, 2.661, 2.668, 2.685, 2.696, 2.793
COLD object-ownership orthogonal: 2.055, 2.122, 2.179, 2.184, 2.196, 2.210, 2.240, 2.253, 2.263, 2.281, 2.318
COLD object-ownership dot: 2.752, 2.757, 2.782, 2.783, 2.786, 2.879, 2.919, 2.928, 2.947, 2.984, 3.079
COLD object-self-parallel orthogonal: 2.078, 2.205, 2.217, 2.227, 2.234, 2.243, 2.262, 2.270, 2.312, 2.330, 2.333
COLD object-self-parallel dot: 2.622, 2.622, 2.662, 2.663, 2.692, 2.707, 2.717, 2.813, 2.862, 2.864, 2.896
COLD object-topology orthogonal: 1.983, 2.145, 2.146, 2.156, 2.166, 2.174, 2.180, 2.208, 2.255, 2.331, 2.348
COLD object-topology dot: 2.586, 2.699, 2.743, 2.748, 2.755, 2.765, 2.772, 2.780, 2.803, 2.842, 2.933
COLD object-aliases orthogonal: 2.074, 2.097, 2.133, 2.138, 2.148, 2.155, 2.171, 2.173, 2.179, 2.179, 2.234
COLD object-aliases dot: 2.508, 2.513, 2.541, 2.547, 2.566, 2.590, 2.605, 2.634, 2.689, 2.749, 2.863
COLD object-escapes orthogonal: 2.030, 2.034, 2.036, 2.058, 2.071, 2.080, 2.126, 2.127, 2.170, 2.180, 2.229
COLD object-escapes dot: 2.359, 2.459, 2.501, 2.512, 2.605, 2.614, 2.652, 2.675, 2.689, 2.708, 2.788
COLD usecase-basic orthogonal: 2.089, 2.111, 2.146, 2.149, 2.155, 2.204, 2.234, 2.250, 2.252, 2.343, 2.370
COLD usecase-basic dot: 2.577, 2.733, 2.760, 2.780, 2.800, 2.832, 2.863, 2.898, 2.942, 2.946, 2.994
COLD usecase-boundary orthogonal: 1.973, 2.087, 2.130, 2.138, 2.166, 2.181, 2.226, 2.245, 2.284, 2.336, 2.365
COLD usecase-boundary dot: 2.767, 2.777, 2.836, 2.851, 2.854, 2.868, 2.885, 2.890, 2.904, 2.992, 3.069
COLD usecase-direction orthogonal: 1.930, 1.953, 2.067, 2.102, 2.106, 2.136, 2.159, 2.224, 2.224, 2.233, 2.261
COLD usecase-direction dot: 2.638, 2.645, 2.647, 2.653, 2.659, 2.675, 2.710, 2.766, 2.776, 2.870, 2.960
COLD usecase-escapes orthogonal: 2.038, 2.045, 2.050, 2.052, 2.061, 2.117, 2.120, 2.145, 2.160, 2.192, 2.211
COLD usecase-escapes dot: 2.427, 2.448, 2.508, 2.540, 2.564, 2.566, 2.582, 2.607, 2.632, 2.660, 2.715
COLD usecase-aliases orthogonal: 1.970, 2.061, 2.097, 2.112, 2.123, 2.137, 2.161, 2.178, 2.192, 2.229, 2.287
COLD usecase-aliases dot: 2.351, 2.480, 2.499, 2.503, 2.513, 2.524, 2.527, 2.545, 2.548, 2.574, 2.647
COLD usecase-labels orthogonal: 1.923, 2.038, 2.096, 2.096, 2.098, 2.133, 2.143, 2.159, 2.159, 2.165, 2.180
COLD usecase-labels dot: 2.360, 2.484, 2.511, 2.534, 2.538, 2.554, 2.568, 2.601, 2.622, 2.663, 2.682
COLD usecase-self-parallel orthogonal: 2.025, 2.064, 2.075, 2.111, 2.137, 2.157, 2.160, 2.201, 2.206, 2.225, 2.281
COLD usecase-self-parallel dot: 2.417, 2.552, 2.583, 2.584, 2.606, 2.607, 2.612, 2.648, 2.692, 2.751, 2.768
COLD usecase-topology orthogonal: 1.951, 2.062, 2.135, 2.144, 2.170, 2.257, 2.267, 2.272, 2.273, 2.279, 2.369
COLD usecase-topology dot: 2.578, 2.671, 2.679, 2.716, 2.727, 2.749, 2.776, 2.777, 2.820, 2.834, 2.894
COLD c4-back-birel orthogonal: 2.098, 2.119, 2.127, 2.148, 2.187, 2.231, 2.232, 2.256, 2.304, 2.355, 2.379
COLD c4-back-birel dot: 2.582, 2.593, 2.598, 2.664, 2.718, 2.744, 2.784, 2.802, 2.832, 2.844, 2.862
COLD c4-component orthogonal: 2.133, 2.192, 2.215, 2.218, 2.223, 2.247, 2.249, 2.257, 2.266, 2.301, 2.309
COLD c4-component dot: 2.769, 2.791, 2.818, 2.842, 2.855, 2.859, 2.868, 2.896, 2.938, 2.944, 3.111
COLD c4-component-example orthogonal: 2.316, 2.345, 2.364, 2.370, 2.405, 2.438, 2.451, 2.489, 2.504, 2.534, 2.550
COLD c4-component-example dot: 3.217, 3.284, 3.340, 3.383, 3.424, 3.425, 3.455, 3.460, 3.506, 3.545, 3.549
COLD c4-container orthogonal: 2.154, 2.158, 2.196, 2.231, 2.249, 2.267, 2.280, 2.285, 2.347, 2.348, 2.470
COLD c4-container dot: 2.690, 2.802, 2.808, 2.827, 2.834, 2.837, 2.869, 2.876, 2.898, 2.922, 2.988
COLD c4-container-example orthogonal: 2.147, 2.285, 2.299, 2.335, 2.345, 2.424, 2.433, 2.444, 2.463, 2.465, 2.465
COLD c4-container-example dot: 3.698, 3.770, 3.796, 3.803, 3.808, 3.810, 3.814, 3.874, 3.882, 3.912, 4.017
COLD c4-context orthogonal: 2.178, 2.243, 2.255, 2.270, 2.272, 2.292, 2.307, 2.311, 2.405, 2.429, 2.544
COLD c4-context dot: 3.129, 3.221, 3.225, 3.267, 3.278, 3.300, 3.336, 3.371, 3.414, 3.425, 3.515
COLD c4-edge-wrap orthogonal: 2.091, 2.136, 2.153, 2.167, 2.192, 2.192, 2.202, 2.227, 2.231, 2.259, 2.306
COLD c4-edge-wrap dot: 2.692, 2.723, 2.750, 2.760, 2.805, 2.812, 2.853, 2.858, 2.863, 2.878, 2.896
COLD c4-legend orthogonal: 2.114, 2.127, 2.149, 2.162, 2.181, 2.192, 2.209, 2.252, 2.320, 2.363, 2.400
COLD c4-legend dot: 2.615, 2.687, 2.784, 2.819, 2.850, 2.871, 2.911, 2.933, 2.935, 2.984, 3.030
COLD c4-nested-boundaries orthogonal: 2.046, 2.145, 2.162, 2.183, 2.188, 2.201, 2.201, 2.257, 2.278, 2.354, 2.492
COLD c4-nested-boundaries dot: 2.818, 2.867, 2.950, 3.008, 3.083, 3.092, 3.139, 3.155, 3.157, 3.158, 3.190
COLD c4-person orthogonal: 2.092, 2.099, 2.151, 2.164, 2.195, 2.220, 2.235, 2.236, 2.273, 2.291, 2.432
COLD c4-person dot: 2.366, 2.400, 2.448, 2.481, 2.517, 2.535, 2.547, 2.646, 2.692, 2.783, 2.810
COLD c4-system orthogonal: 2.184, 2.206, 2.223, 2.228, 2.235, 2.251, 2.251, 2.295, 2.322, 2.437, 2.442
COLD c4-system dot: 2.799, 2.803, 2.804, 2.826, 2.882, 2.993, 3.006, 3.043, 3.060, 3.070, 3.072
```

Regeneration: the warm numbers came from a temporary integration test (`tests/dot_engine_timing_tmp.rs`, deleted after the run) calling `render_svg` 5 warmups + 30 samples per backend/fixture, run as `cargo test --release --offline --features dot-engine --test dot_engine_timing_tmp -- --nocapture`; the cold numbers came from release binaries built with `cargo build --release --offline --features cli` and `cargo build --release --offline --features cli,dot-engine` (copied to distinct names), timed 11 times each by a Python `subprocess`/`perf_counter` script over the 40 fixtures (orthogonal binary on the fixture files, dot binary with `--layout dot`). The raw arrays above are the complete output of those runs; no separate raw sample files were retained, and the temporary harness and script lived outside the committed tree.

## Edge crossing metric and ratchet

`tests/common/crossings.rs` measures edge crossings from scene geometry through the native pipeline. An edge route is a `Primitive::Polyline` of at least three points, or a two-point line whose endpoint is the tip of the following arrowhead polygon; closed frames, chevron arrowheads, node boxes, labels, lifelines and separators are excluded. The count is the number of proper interior crossings between straight segments of different routes; shared endpoints, collinear overlaps, T-touches and self-crossings are not counted. Because a crossing can be traded for two edges drawn on top of each other, a second measure, `overlap_length`, sums the positive-length collinear overlap of segments of different routes, ignoring segments that both end in one terminal point shared by both routes (routes converging on one port). `tests/crossing_budget.rs` requires zero overlap in every example except `activity-fork` (16.35 units: fork-bar stubs, not graph-routed). `tests/crossing_budget.rs` ratchets each example in `examples/diagrams`: a measured count may not exceed its recorded value, and zero-crossing examples must stay at zero. `tests/crossings.rs` checks the metric on hand-built segments and on the class-routing, components and endpoint-labels examples.

Scene-geometry baseline at the time of measurement (the earlier SVG-text heuristic gave 50 crossings in 10 files; the two counts differ only where noted):

| Example | Scene count | Heuristic |
| --- | --- | --- |
| class-routing | 2 | 12 |
| c4-container | 5 | 8 |
| endpoint-labels | 8 | 8 |
| c4-component | 2 | 5 |
| components | 1 | 5 |
| usecase-boundary | 4 | 4 |
| c4-context | 0 | 2 |
| cyclic-classes | 2 | 2 |
| objects | 2 | 2 |
| state | 0 | 2 |

class-routing was lowered from 12 to 9 in slice D and the scene counts of class-routing, c4-container, c4-component, components, c4-context and state were lowered in slice E (see below); c4-context and state moved to the zero list. The heuristic column is the historical value.

All other examples measure 0. The c4-container difference is one arrowless straight relationship (`Delivers`) that the metric excludes by definition, because a two-point line without an arrowhead cannot be told apart from a separator or lifeline. Database-cylinder outlines are also counted as routes; none of them crosses an edge in these examples. The ratchet is a regression guard only and is not a layout quality target.

Slice B (rank node ordering): `src/layout/graph_rank.rs` refines the barycenter order by alternating top-down and bottom-up sweeps and strict adjacent transpositions, keeping the best order seen and only when it has fewer adjacent-rank crossings than the original four-sweep order. The refinement is skipped above 2000 adjacent-rank edges. Measured result: no example changed scene crossings, so every SVG stays byte-identical and the ratchet values are unchanged. The fixture `avoidable_crossing_is_removed` (rank unit test) fails on the old order and passes now. Remaining crossings in the examples are not visible to rank ordering: `rank_rows` has no virtual nodes, so edges spanning several ranks (for example `bypass`, `warm` and `log` in class-routing) are routed through gaps after ordering. Reducing them needs dummy-node ordering in the layout core.

## Label clearance placement pass

After every route and label is placed, `src/layout/graph_label_clear.rs` moves labels that touch another edge's route, or cross their own, and changes nothing else. Edge labels slide along their own labelled run within the same band (x only). An edge label that is still unclear moves beside a vertical of its own route, 6 units off it (y only). An endpoint label is mirrored across its port in the same row; if that is not clear, it moves just above its own terminal, within 24 units of the terminal and 6 units of its node, without raising its distance to the node. Routes, tracks, ports and gap heights are unchanged, so the crossing, overlap, bend, spacing and length metrics cannot change. Candidates stay inside the pre-pass extents, keep 2 units from other routes and labels and `CLEAR` from nodes, and are bounded by `LABEL_CLEARANCE_BUDGET`. The rules, measurements and remaining labels are in [Label clearance](layout-quality.md#label-clearance).

## Remaining gaps

- States: hierarchy, regions, history, choice/fork/join/entry/exit, colors, `right to left`/`bottom to top` direction, per-edge direction hints, dashed arrows, concurrent states.
- Components: interfaces, ports, packages and other containers, deployment shapes, stereotypes, `->` and direction hints, C4/macros.
- Layout: cycles collapse into one row; no crossing minimization beyond four sweeps, no route-length optimization. Rank direction supports `left to right direction` and `top to bottom direction` only. Routes can cross labels, and dense endpoint labels stack into tall gap margins.
- Text: plain labels only; Java interprets some markup (for example quotes in link labels).
- All other gaps in [compatibility](compatibility.md) remain.

## Post-implementation review and hardening

A fresh-context reviewer that did not implement the slice reviewed `f2c3765..c7a9525` read-only. It ran a numeric geometry checker over about 1,350 random class/state/component graphs (fonts 4-100) and found no route entering a node, no misplaced endpoint, no identical parallel routes and no label within 4 units of a node. Decoration ownership, budgets, provenance, unsupported-form rejection and deep/wide inputs were also sound. Reported defects, each fixed with a regression that failed first:

| Severity | Finding | Fix |
| --- | --- | --- |
| Medium | Bracket text in `title`, `alt`/`loop`/`else` headers and notes selected component/state, breaking previously valid sequences and classes | Those statements are literal for family selection |
| Medium | `state Idle as "Waiting"`, `component Api as "Worker"`, `state Foo as Bar` and doubly quoted forms were accepted with alias and label swapped relative to upstream | Strict `Id` / `"Name" as Id` declarations |
| Medium | Cardinalities overlapped neighboring diamonds/arrowheads and each other (all fonts) | Stacked endpoint-label rows beyond decoration depth |
| Low | `A[H] --> B` reported a sequence error instead of the history diagnostic | Embedded history endpoints select states |
| Low | `interface I` / `state S` / `class C` reported the conflict at line 4, not line 3 | An earlier interface counts as the class marker |
| Low | `[A\\]` (escaped backslash) was rejected | Trailing backslash parity check |
| Low | `Foo--oBar` was read as an undirected link to `oBar` | Compact `--o`/`..o` is `UnsupportedFeature` |
| Low | Python bytecode cache was committed | Untracked and ignored |

Not changed: upward route branches remain unreachable dead code under current ranking; label-route crossings and one-row cycles remain documented quality limits. The reviewer noted that untouched stages ran 10-27% faster in the final benchmark than the baseline, so this shared host's noise makes the 20% regression gate weakly discriminating. The fixes leave every benchmark fixture's SVG size unchanged, so the recorded measurements were not rerun. `examples/diagrams/sequence.svg` was already stale relative to its source at `f2c3765` and is outside this slice.

Slice D (exterior lanes): `src/layout/graph_lanes.rs` still colours intervals greedily, then permutes whole lanes per side so that lanes whose longest route spans the most gaps are outermost. A permutation of conflict-free lanes stays conflict-free, so nothing is re-routed and lane counts are unchanged. A route whose vertical span is nested in another's now keeps its horizontal leg inside the enclosing route's lane. Measured: class-routing 12 to 9; every other example unchanged; the SVG snapshot changed only `examples/diagrams/class-routing/class-routing.svg`. The failing-first guard is the class-routing ratchet and exact count, which were set to 9 before the change and failed at 12 on HEAD. The parallel-edge guard `tests/crossing_routes.rs` passes on HEAD: the components `submit`/`retry` pair does not cross itself in the metric, so the jog-inversion cause is not a counted crossing in the examples. Remaining class-routing crossings are between rank-skipping routes (`bypass`, `load`, `log`) that share lane bands and need dummy-node routing.

Slice E (skip-route tracks and sides): skip tracks in a gap are reordered by an exhaustive search over at most six tracks (`src/layout/graph_skip_cost.rs`, identity wins ties, permutations in lexicographic order). The S3 version counted only crossings between skip routes and made the fixture `skip_routes_sharing_a_lane_do_not_cross` pass by drawing B->D's first column and A->C's final drop on the same x for 12 units; the overlap assertion added to that fixture failed on `6f30135` with overlap length 12. Changes: (1) the search cost is `(overlapping segment pairs, crossings)` compared lexicographically, so no overlap is accepted to save a crossing; (2) a gap that holds a skip track permutes all of its plain tracks (skip, adjacent and same-row routes without group borders or corridors) when there are at most five (120 orders), otherwise only its skip tracks as before (at most six); the cost is evaluated only for segments with an end on a track of that gap, against fixed segments whose boxes they can reach, with a branch-and-bound cut and a per-layout budget of 4,000,000 segment pairs after which remaining gaps keep their order; (3) a lane route whose gap interval interleaves with an earlier lane route on its preferred side takes the other side when that side holds no interleaving route. Two lane routes on one side whose intervals interleave (each starts strictly before the other ends, neither contains the other) always cross or overlap at least once, because the later route leaves a row enclosed between the earlier route's lane and its end; on opposite sides the track search separates them. Measured scene crossings (overlap 0 before and after in every changed file): class-routing 9 to 2, c4-container 7 to 5, c4-component 5 to 3, components 5 to 1, c4-context 2 to 0, state 2 to 0, reference c4-direction-hints 2 to 0, state-pseudostates 1 to 0. The fixture went from 0 crossings with overlap 12 to 0 crossings with overlap 0. Without change (3), class-routing measures 5 and state-pseudostates 1. A joint bound of six instead of five gives the same SVGs but made the debug stress test `ungrouped_layout_is_unchanged` take 28 s instead of 20 s (17 s before this slice), so five was kept. `tools/svg_snapshot.sh` changed exactly these eight SVGs; every other output is byte-identical and two runs give identical manifests. The lane-distinctness test for interleaving chain detours now counts exterior lanes on both sides, since such detours take opposite sides. Native rsvg-convert rasterizations were inspected: the fixture no longer merges two edges, and the changed examples keep routes clear of nodes with labels on their own tracks. Remaining: class-routing's two crossings are the right-side `warm` lane crossing the `self check` loop (self loops are not modelled in the cost), and `warm` now passes through the `self check` and `second` labels (label-route crossings remain a documented limit); the reference `c4-boundary-endpoints` keeps a 24-unit pre-existing overlap where a group-border route leaves the `Edge` boundary at the same x where another route enters it (border routes are not modelled).
Slice F (self-loop tracks): a self loop's gap track now enters the track-order cost of slice E. Its `TrackPath` keeps the loop's exit on the right side as a fixed leading segment, the column and the track as varying segments, and the drop into the bottom side as fixed; the cost, identity tie rule, bounded search and budget are unchanged, and the loop counts as a plain track (it has no second track, so it is never a skip track). The metric already counted loops as routes (five-point polylines), so no metric change was needed beyond stating it in `tests/common/crossings.rs`. Failing-first: `skip_routes_do_not_cross_self_loops` (`tests/crossing_routes.rs`, fixture `A --> C : skip`, `B --> B : self`, `A --> B`, `B --> C`) measured 2 crossings and 0 overlap on `6e4e162`; it measures 0 and 0 now. Measured scene crossings (overlap 0 before and after in all of them): class-routing 2 to 0, cyclic-classes 2 to 0, objects 2 to 0. Every other example is unchanged, and `tools/svg_snapshot.sh` changed exactly `class-routing`, `cyclic-classes` and `objects` SVGs. The three examples moved from the crossing ratchet to the zero list; `class_routing_matches_heuristic_baseline` now expects 0. Remaining crossings in `c4-container`, `endpoint-labels`, `c4-component`, `components` and `usecase-boundary` involve no self loop and stay at their recorded values.
