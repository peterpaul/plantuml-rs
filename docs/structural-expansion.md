# Structural layout improvements, objects and use cases

This records the slice specified in `docs/superpowers/specs/2026-10-20-structural-expansion-design.md` and its plan `docs/superpowers/plans/2026-10-20-structural-expansion.md`, implemented on baseline `cd3653c`. Object and use-case support are bounded native subsets, not complete PlantUML object or use-case support. No pixel, coordinate or Graphviz parity is claimed.

Implementation revisions: product code `57a1ba8..2f685ed`, a development-tool timeout option in `c3e7cdf`, and independent-review fixes in `0ce6354`. Paired native timings and the first native table were measured on `2f685ed`; Java comparisons ran on `f4dcbc9` and `c3e7cdf` (same product code as `2f685ed`); the new-fixture native table was rerun on `0ce6354`. The spec and plan documents were committed together with the object slice in `3c5c2df` because they were staged in the worktree at that time.

## Class packages and namespaces

`package Name {`, `package "Display" as Alias {` and `namespace Name {` open a frame closed by `}`; frames nest and every class belongs to its innermost frame (`ClassNode::package`, `ClassDiagram::packages`). Frames use the shared compound engine `layout::graph_groups::layout_grouped` (decision D18), so frames are padded around their members and sibling frames are disjoint. A diagram without packages keeps the existing graph path and byte-identical output. Package-level relations, notes inside packages, `left to right direction` combined with packages, and every other package modifier are `UnsupportedFeature`; an unclosed package is `Syntax`. Example: `examples/diagrams/class-packages.puml`.

## Use-case boundaries and component packages

`rectangle Name {` and `rectangle "Display" as Alias {` in use-case blocks open a system boundary; `package Name {` and `package "Display" as Alias {` in component blocks open a package. Both are closed by `}` and are flat: a boundary or package cannot nest in another. Each use case or component declared inside a frame belongs to it (`UseCaseNode::boundary`, `UseCaseDiagram::boundaries`; `ComponentNode::package`, `ComponentDiagram::packages`). Frames use `layout::graph_groups::layout_grouped` (decision D18), so frames are padded around their members and sibling frames are disjoint. Relations may cross frames. Actors, notes, nested frames and `left to right direction` inside a frame are `UnsupportedFeature`; an unclosed frame is `Syntax`; a duplicate alias is `DuplicateAlias`. A diagram without frames keeps the existing graph path and byte-identical output. Examples: `examples/diagrams/usecase-boundary.puml` and `examples/diagrams/component-packages.puml`.

## Cyclic ranks

`src/layout/graph_rank.rs` replaces one-row strongly connected components. An iterative DFS visits roots and outgoing edges in source order. Its reverse finishing order is a total node order. Each non-self edge is oriented from the earlier to the later node in a temporary ranking copy only; longest-path ranks and the four bounded barycenter sweeps run on that copy. Original edges, endpoint indexes, decorations and cardinalities are untouched, so feedback edges simply become upward routes. Self edges do not affect ranks.

A simple N-cycle now uses N rows (tests cover 10 and 100 nodes, and a 40,000-node cycle ranks iteratively). Feedback edges exercise the upward adjacent and upward skip route shapes that were unreachable before; tests check them at fonts 4, 14, 48 and 256 with parallel feedback edges, multiline labels and pseudostates. This is a heuristic, not minimal feedback-arc selection or an aspect-ratio target.

## Exterior lane reuse

`src/layout/graph_lanes.rs` assigns blocked rank-skipping routes to exterior lanes per side. Closed gap-index intervals are taken in `(start, end, edge)` order and get the lowest free lane, using heaps and linear state. Intervals that share a gap never share a lane. Lane counts are known before the left shift and port assembly. In the fixed comparison fixture (a ten-class chain with four disjoint blocked detours on one side), lanes drop from four to one and SVG width from 233 to 191 units. This does not reduce crossings or route length in general.

## Preserved label guarantees

The reviewed endpoint-label stacking is unchanged. Tests after ranking and lane changes assert, for class, state, object and use-case routes, that all label rectangles are pairwise disjoint, at least 4 units from every node envelope and outside every arrowhead or diamond. Routes still cross label text, and dense endpoint labels make tall gaps; route-label avoidance remains future work.

## Object diagrams

| Form | Meaning |
| --- | --- |
| `object Id`, `object "Display name" as Id` | Declared object; other alias forms are `UnsupportedFeature` |
| Declaration followed by `{}` | Empty body |
| Declaration ending with `{`, field lines, then a line `}` | Literal fields; blank lines kept |
| `Id : field text` | One more field line (blank allowed) |
| `A -- B`, `A --> B`, `A <-- B`, `A .. B`, `A ..> B`, `A <.. B` | Plain, directed or dashed links |
| `A *-- B`, `A --* B`, `A o-- B`, `A --o B` | Composition/aggregation, owner normalized to `from` |
| `map Id {`, `map "Name" as Id {`, `map Id {}` | Map with `key => value` rows; split on the first `=>`, both sides trimmed, blank lines kept as empty rows |

Links take an optional `: label` and quoted cardinalities on either endpoint with the class convention; reversed forms swap cardinalities. Endpoints are bare declared aliases; there are no implicit objects. Fields and links may precede the declarations they use and resolve afterwards; unknown aliases are `UnknownIdentifier`, repeated declarations `DuplicateAlias`. Field order follows source order across bodies and external lines. Budget: nodes + field lines + links, each charged when recorded.

Object bodies are literal scopes for block extraction, family selection and presentation extraction: `usecase Hidden`, `actor Hidden`, `skinparam defaultFontSize 80`, quotes and braces in a body are field text. Maps are objects whose body rows are `key => value` text; a body row without `=>`, a `*` header row, a map stereotype, a map color, or a field line `Id : text` addressed to a map is `UnsupportedFeature`. Map bodies are literal scopes like object bodies, so their text never selects a family. A map draws as a rectangle with a header underline, a separator, a key column at the left padding and a value column after it, with one vertical divider between the columns. Nonempty inline bodies, inheritance/realization, diamonds, packages, floating or link notes, colors, stereotypes and quoted link endpoints are `UnsupportedFeature`; notes on named objects follow the graph notes section of [graph families](graph-families.md#graph-notes); an unclosed body is `Syntax`. Objects draw as rectangles with each measured header line underlined and a separator only when fields exist. The class adapter's diamond drawing moved to a shared helper with byte-identical class output.

[Source](../examples/diagrams/objects.puml) · [SVG](../examples/diagrams/objects.svg)

## Use-case diagrams

| Form | Meaning |
| --- | --- |
| `usecase Id`, `usecase "Display name" as Id` | Declared use case |
| `(Display name)`, `(Display name) as Id` | Use case keyed by decoded name or alias |
| `actor Id`, `actor "Display name" as Id` | Actor, in a use-case-selected block |
| `:Name:` | Colon actor, in a use-case-selected block; without a use-case marker it stays activity |
| `--`, `->`, `-->`, `<-`, `<--`, `..>`, `<..` | Plain, directed or dashed links |
| `A .. B`, `A .. B : label` | Dashed undirected link between plain names |
| `A <\|-- B`, `A --\|> B` | Generalization, child at `from`, parent at `to` |

Links take an optional plain `: label`; `include`/`extend` carry no behavior. Bare endpoints must resolve to declared keys, including forward ones. A parenthesized endpoint creates an implicit use case; one explicit use-case declaration may upgrade it without another charge. A second explicit declaration, or an actor reusing that key, is `DuplicateAlias`. Generalization must join two actors or two use cases (`Syntax` otherwise). Parenthesized names are nonempty single physical lines, decode `\n` once, and are scanned with quote-aware parenthesis scopes; nested parentheses are `UnsupportedFeature`, unmatched ones `Syntax`. Parenthesized aliases, business variants, `..` with a parenthesized endpoint, direction arrows, packages, floating or link notes, colors and stereotypes are excluded. Notes on named use cases follow the [graph notes](graph-families.md#graph-notes) section. Budget: nodes + links.

Use cases are real ellipses sized from the padded text rectangle times sqrt(2), minimum 80 by 40, with centered lines. A new internal `AttachmentPolicy::Cardinal` makes every route meet a use case at its top, bottom or right midpoint, so terminal points lie on the ellipse. Approaches keep separate columns and jog to the midpoint on a 14-unit final stub, so parallel and opposite routes differ; they share only that stub. Actors are stick figures with the label below, in a conservative envelope of width max(label, 26) + 8 and height 56 + label height, using the existing side-port attachment.

[Source](../examples/diagrams/usecases.puml) · [SVG](../examples/diagrams/usecases.svg)

## Family selection

New strong markers: `object` and `usecase` declarations and parenthesized endpoints or declarations, outside labels, quotes, literal bodies, notes and multiline actions. `()` remains component lollipop notation and `(*)`-style legacy activity endpoints select the activity family, which rejects them with `UnsupportedFeature`. `actor` is contextual: with a use-case marker anywhere in the block it is a use-case actor, otherwise a sequence actor. `participant`, objects, classes, states, components and activity statements conflict with use cases; an actor in an object block conflicts as a sequence marker. Conflicts report `AmbiguousFamily` at the first statement of the second family. Object bodies open after `object` followed by any whitespace, matching the parser. Statements without `[` or `(`, titles, fragment headers and notes skip the scoped scans. Colon actor shorthand `:Name:` (a line starting and ending with `:`, no `;`) is a use-case actor when the block has a use-case marker, and keeps its activity meaning otherwise; `:text;` in a use-case block stays `AmbiguousFamily`.

## API impact

`Diagram` gained `Object(ObjectDiagram)` and `UseCase(UseCaseDiagram)`; external exhaustive matches need two more arms. New public types: `ObjectDiagram`, `ObjectNode`, `ObjectField`, `ObjectLink`, `ObjectLinkKind`, `UseCaseDiagram`, `UseCaseNode`, `UseCaseNodeKind`, `UseCaseLink`, `UseCaseLinkKind`. New scene role: `object`. Typestate transitions, adapter signatures and runtime dependencies are unchanged. `tools/bench_java_compare.py` gained `--java-timeout` (default 900 s, as before).

## Examples and visual inspection

New: [cyclic classes](../examples/diagrams/cyclic-classes.svg), [endpoint labels](../examples/diagrams/endpoint-labels.svg), [objects](../examples/diagrams/objects.svg), [use cases](../examples/diagrams/usecases.svg). Regenerated: class routing and state. Native resvg 0.45.1 rasterizations (bundled font) were inspected. Cycles now read top to bottom with feedback edges going up; diamonds and cardinalities stay with their owners; object header underlines and use-case ellipse text look right. Remaining issues: routes cross labels (for example the state `submit` label), dense cardinality stacks are tall, and routes into one use-case midpoint share their 14-unit final stub.

## Verification

Before edits: 126 tests and 4 Python harness tests passed at `cd3653c`. Failing-first observations:

- Cyclic ranks: the 10/100-cycle, semantic-direction and upward-route class tests failed against one-row ranking. The state upward-route test and the internal 40,000-node test were added after implementation and passed.
- Lane reuse: the one-lane fixture failed against one-lane-per-route allocation. The overlap and parallel/opposite tests passed before and after (preservation).
- Objects and use cases: suites first failed to compile on the missing types. Behavior failures were then seen for the use-case paren fallback and a test arithmetic error; object tests passed once the parser and renderer compiled.
- Integration (eight-family document, custom measurer, buffered budgets, 1,000-node sparse graphs, consumer) passed on first run because the family tasks already wired them.

Final gate results are in the review section below.

## Official Java reference checks

PlantUML 1.2026.8 GPLv2 JAR, SHA-256 `b9cb75509d9048c9832e48b678cef7b4fec3367151c42043f21d1769128886ff`, OpenJDK 27, Graphviz 16.1.0; the 1.2026.9 language target was not executed. Twelve fixtures in `tests/reference/structural-expansion/` (six per family: declarations/aliases, fields or curved labels, escapes/XML, direction/ownership, self/parallel links, disconnected/cyclic topology) were fed as identical bytes to both engines. All twelve were accepted by both, produced well-formed SVG and contained every selected label ([records](benchmark-data/structural-reference-checks.jsonl), recorded at `c3e7cdf`; its `git_dirty: true` flag, recorded without paths, reflects only the untracked `structural-java-comparison-graphs.jsonl` written just before). No deviation needed a retained failing probe. This is acceptance and label presence only.

## Performance

Fresh pre-change baseline at `cd3653c` ([raw](benchmark-data/structural-baseline.jsonl)). Native runs used five warmups and 30 samples, Intel i7-10750H, Rust 1.98.1, release with thin LTO, shared host without pinning. The table below is the rerun at review-fix revision `0ce6354` ([raw](benchmark-data/structural-native-reviewed.jsonl)); the earlier run at `2f685ed` is kept ([raw](benchmark-data/structural-native.jsonl)) and differs mainly because use-case routes gained final stubs (usecase-100 SVG 74044 to 83446 bytes). New fixtures are in `benches/fixtures/structural-expansion/` (counts in `fixture-stats.json`):

| Fixture | Nodes | Links | Fields | Source bytes | SVG bytes | Parse | Layout | Full render | Full p95 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| object-100 | 100 | 108 | 200 | 4957 | 96090 | 0.182 ms | 0.359 ms | 1.292 ms | 1.431 ms |
| object-1000 | 1000 | 1098 | 2000 | 55944 | 984401 | 2.034 ms | 4.052 ms | 13.760 ms | 14.463 ms |
| usecase-100 | 102 | 208 | 0 | 4230 | 83446 | 0.150 ms | 0.226 ms | 1.196 ms | 1.396 ms |
| usecase-1000 | 1002 | 2098 | 0 | 47517 | 880969 | 1.735 ms | 2.685 ms | 13.207 ms | 13.757 ms |

Use-case names give the number of use cases; each fixture also declares two actors.

Unchanged fixtures were compared with three alternating paired batches of the preserved baseline and new release benchmark executables (order baseline/new, new/baseline, baseline/new; compilation excluded; [raw with order, binary and source-archive hashes](benchmark-data/structural-paired.jsonl)). End-to-end ratios new/baseline per pair:

| Fixture | Baseline (pair 1) | New (pair 1) | Ratios |
| --- | ---: | ---: | --- |
| sequence-10 | 0.070 ms | 0.058 ms | 0.83 / 1.13 / 1.12 |
| sequence-100 | 0.531 ms | 0.489 ms | 0.92 / 1.10 / 1.00 |
| sequence-1000 | 5.002 ms | 4.991 ms | 1.00 / 1.10 / 1.00 |
| cycle-100 | 0.813 ms | 0.730 ms | 0.90 / 1.04 / 1.17 |
| mindmap-wide-1000 | 4.188 ms | 3.864 ms | 0.92 / 1.00 / 1.01 |
| mindmap-deep-1000 | 6.800 ms | 6.016 ms | 0.88 / 1.14 / 1.02 |
| state-100 | 0.776 ms | 0.687 ms | 0.89 / 0.99 / 1.01 |
| state-1000 | 7.901 ms | 7.143 ms | 0.90 / 0.99 / 1.03 |
| component-100 | 0.965 ms | 0.945 ms | 0.98 / 0.97 / 0.84 |
| component-1000 | 11.419 ms | 11.145 ms | 0.98 / 0.96 / 1.13 |

Across all stages the single-pair ratios range from 0.74 to 1.32 (the extremes are sub-microsecond validate and short SVG stages); no stage exceeded 1.20 in two or more pairs. The review fixes after these batches touch only use-case geometry, use-case/activity parsing and object literal-scope detection; the unchanged fixtures were not re-paired. The second pair, where the new binary ran first, is consistently slower for the new binary, so run order matters on this host and the results are inconclusive below roughly ±15%. Cycle-100, state and component layouts changed (cyclic ranks), so their timings compare different geometry.

### Java comparison

Two runs of `tools/bench_java_compare.py` with 50 Java warmups, 30 warm samples and 30 alternating cold CLI pairs on identical bytes: the four default cases at `f4dcbc9` ([raw](benchmark-data/structural-java-comparison-default.jsonl), clean tree), and the manifest `benches/fixtures/structural-expansion/manifest.json` at `c3e7cdf` ([raw](benchmark-data/structural-java-comparison-graphs.jsonl), clean tree, `--java-timeout 5400`). Native binary SHA-256 `ff15ffb0f8e3f57a1d396a354dfe63eee5dd77915401de01b026fc77e23238e0`. The manifest's state/component inputs are byte copies of the graph-families fixtures (hash-checked by a harness test). Every output was validated for SVG structure and all expected labels before timing.

| Case | Rust warm | Java warm | Rust cold CLI | Java cold CLI | Rust SVG bytes | Java SVG bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| sequence-10 | 0.060 ms | 3.147 ms | 0.936 ms | 430.6 ms | 3681 | 5322 |
| sequence-100 | 0.515 ms | 8.248 ms | 1.433 ms | 511.6 ms | 29645 | 38859 |
| sequence-1000 | 4.929 ms | 46.893 ms | 6.309 ms | 806.1 ms | 295406 | 381183 |
| cycle-100 | 0.856 ms | 40.430 ms | 1.932 ms | 864.7 ms | 52262 | 195822 |
| state-100 | 0.690 ms | 39.707 ms | 1.604 ms | 640.9 ms | 55714 | 98559 |
| component-100 | 0.950 ms | 34.762 ms | 1.891 ms | 628.1 ms | 85364 | 126796 |
| object-100 | 1.276 ms | 41.262 ms | 2.302 ms | 677.4 ms | 96090 | 123183 |
| usecase-100 | 1.055 ms | 12633.1 ms | 2.039 ms | 13286.4 ms | 74044 | 154104 |

Medians; p95 and samples are in the raw files. The usecase-100 native figures predate the review's final-stub fix (native SVG then 74044 bytes). Java needed about 12.6 s per warm usecase-100 render (Graphviz layout of 102 nodes and 208 edges), which exceeded the tool's previous fixed 900 s warm timeout; the first attempt failed with `TimeoutExpired`, and the option was added rather than shrinking the fixture. The engines produce different layouts and feature sets, so these are fixture-specific observations, not a general speedup or parity claim. Earlier comparison files are unchanged and historical.

## Remaining gaps

- Objects: nested maps, `*` map headers, map colors and stereotypes, independent diamonds, inheritance, packages, floating notes, colors, stereotypes, per-field formatting, implicit objects.
- Use cases: actors inside system boundaries, nested boundaries, business variants, floating notes, colors, stereotypes, `..` with parenthesized endpoints, direction arrows, `:Name` without the closing colon, include/extend semantics.
- Layout: route-label crossings, edge-edge crossings, occasional collinear overlap of different routes' vertical segments (present at the baseline too), long lane detours, tall endpoint-label stacks, shared final stubs at use-case midpoints, no direction syntax or containers.
- All other gaps in [compatibility](compatibility.md) remain.

## Independent review and hardening

A fresh-context reviewer that did not implement the slice reviewed `cd3653c..a1811b9` read-only. It reproduced the evidence binary hash, ran 300,000 random token programs without panics, and ran a numeric geometry checker over class, object and use-case graphs at fonts 4-256. Findings, each fixed in `0ce6354` with a regression that failed first:

| Severity | Finding | Fix |
| --- | --- | --- |
| High | Parallel and opposite links between vertically stacked use cases produced identical polylines | Spread approach columns with a 14-unit final stub to the midpoint |
| Medium | Legacy activity `(*) --> (*)` became a use case labelled `*`; `(*) --> First` reported an unknown use case | `(*` endpoints select activity, which returns `UnsupportedFeature`; action text stays literal |
| Medium | `object<TAB>O {` bodies were not literal scopes (skinparam applied, `usecase` caused `AmbiguousFamily`) | Shared keyword-plus-whitespace rule |
| Low | Unbalanced parentheses gave `UnsupportedFeature`; `(A) .. (B)` and `(a) <<s>>` gave `Syntax` | Balance check first; excluded tails are `UnsupportedFeature` |
| Low | `A --> B::x` accepted with label `:x`; `object A { }` rejected; `A -->` gave `UnsupportedFeature` | Ports rejected, whitespace empty body accepted, missing endpoint is `Syntax` |
| Low | Evidence: report range and dirty-path disclosure | Corrected above |

Documented, not changed: different routes can share a collinear vertical segment where spread ports align (also at the baseline). The reviewer also confirmed Java binds `(Foo)` to an earlier `actor Foo`, as the native parser does.

Final verification at `0ce6354` plus documentation, with `RUSTC_WRAPPER=` and `--offline`: `cargo fmt --check`, `cargo test --all-features` (165 pass: 147 integration, 14 unit, 4 doctests), `cargo test --no-default-features` (158 pass; CLI tests need the `cli` feature), the external consumer check, clippy with warnings denied, the release CLI build, `git diff --check` and `python3 tools/test_bench_java_compare.py` (5 pass).

