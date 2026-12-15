# Ordered diagram expansion

Implemented the user's requested order: mind maps, shared presentation, deeper sequence/class notation, then activity diagrams. These remain explicit subsets of PlantUML. Later slices are recorded separately; see [graph families](graph-families.md) for node-avoiding class routing, flat states and components. The project still does not implement every diagram family or full visual parity.

## Mind maps

Use `@startmindmap` / `@endmindmap`, one `* root` and `**` / `***` descendants. Children retain source order. Labels must be nonempty; skipped depths and multiple roots fail with source diagnostics. Depth-1 nodes may instead use `+`/`++` (right side) or `-`/`--` (left side) markers, with the root still written as `*` (D12: `+` is right, `-` is left). A descendant inherits the side of its depth-1 ancestor. Mixing `*` depth markers with `+`/`-` in one tree, or changing side below depth 1, is a `Syntax` error. Layout is measured, iterative and based on subtree extents. No recursive tree walk is used. Unboxed nodes use a `_` marker after the depth markers (`** _ text`, no rectangle, text keeps its measured box). Filled nodes use `[#color] text` with one color checked by the presentation color grammar; `_` and `[#color]` together is a `Syntax` error and other style keys (for example `[#red,dashed]`) are `UnsupportedFeature`. Markdown markers, stereotypes, borders, icons and WBS remain unsupported.

[Source example](../examples/diagrams/mindmap.puml) · [SVG](../examples/diagrams/mindmap.svg).

## Shared presentation

`Options::presentation` carries common `font_size`, `text_color`, `node_fill`, `line_color`, and `background_color`. Every family measures and emits the same effective font style. Font size must be finite and between 4 and 256; colors accept #RGB, #RRGGBB and a small basic name set. Arbitrary CSS values and arbitrary fonts are rejected. Bundled font measurement still lacks shaping, kerning and fallback.

A compatibility subset recognizes single-line `skinparam defaultFontSize`, `skinparam defaultFontColor`, `skinparam backgroundColor`, `skinparam ArrowColor` (sets the one line color, so node outlines change too; D5) and `skinparam NodeBackgroundColor` (node fill; C4 keeps its fixed fills), independently per diagram. Other skinparams, including `BorderColor`, remain diagnostics. Upstream deprecates skinparam in favor of modern style; full cascade/theme support is not implemented here. Commands inside class members, multiline notes and action bodies remain literal content.

Label `\n` expands once into a newline, while `\\` preserves a literal backslash. Quoted labels retain their existing string-escape handling. Rich Creole is still plain text; no formatting parity is implied.

## Sequence and class coverage

Sequences add `autonumber`, optional start/increment, multiline `note over A` / `end note`, stick-figure actors and header glyphs for `database`, `entity`, `control`, `boundary`, `queue` and `collections` participants, offset nested activations and arrow endpoints against the active lane. Numbering stays separate from original message text. Activation intervals paint before messages; consecutive self-messages reserve space for the loop return. `->>` and `-->>` are accepted with the same meaning as `->` and `-->` (standard arrowhead). `return [label]` draws a dashed reply from the callee of the most recent unanswered message back to its caller, is numbered under `autonumber`, and is a syntax error when no message is pending. Notes sit beside one lifeline (`note left of`, `note right of`), over one participant, or span two named participants (`note over A, B`, covering both lifelines); side and span notes require already-declared participants. `create [kind] X` draws the header at the create row and starts the lifeline there (the header is one row tall, followed by a gap); `destroy X` ends the lifeline at its row with an X mark. Events that refer to a participant must follow its `create` and must not follow its `destroy`; these are `Syntax` errors. Participant groups, parallel semantics and richer arrow decorations remain missing.

[Source example](../examples/diagrams/sequence-extended.puml) · [SVG](../examples/diagrams/sequence-extended.svg).

Classes add empty `{}` bodies, quoted endpoint cardinalities, reversed inheritance/realization/dependency/association, undirected `--`, composition `*--` / `--*`, and aggregation `o--` / `--o`. Class kinds add `abstract class` (italic name), `enum` (members only, D7) and `annotation` (caption `«annotation»`), and dotted undirected `A .. B` draws a dashed line. Diamond ownership and endpoint cardinalities are preserved in the semantic model. Packages, ports, nested containers, many decorations, member formatting and global obstacle-aware label routing remain missing. Complete repeated SVG output and self-edge bounds now have regression assertions.

[Source example](../examples/diagrams/classes-extended.puml) · [SVG](../examples/diagrams/classes-extended.svg).

## Activity control flow

The current-syntax subset supports:

```plantuml
@startuml
start
if (Ready?) then (yes)
  :Work;
else (no)
  :Wait;
endif
while (More?) is (yes)
  :Read next;
endwhile (no)
stop
@enduml
```

Actions can span multiple source lines from `:` through terminal `;`. Blank lines in action and note bodies are retained. Source expansion additionally limits physical lines to 200,000 by default, counting includes and comments; adjust `Options::limits.source_lines` deliberately for unusually line-heavy documents. This subset requires explicit start and completed terminal paths. Conditionals support `if (c) then` with an empty branch label, optional else, `elseif (c) then [(label)]` chains (lowered to nested decisions in the else branch with one shared join; `elseif` after `else` is `Syntax`), nested branches and joins; `detach` ends a path without a stop node, and `kill` and `end` draw the same stop node as `stop` (documented deviation: upstream draws `end` differently); branches that both stop do not produce an unreachable merge. While loops retain explicit back edges and exit labels. Omitted exit labels stay empty rather than inventing a `no` label. Structured nesting is bounded at 128. Unclosed constructs, incomplete paths, unreachable statements, mixed families, `split`, lane colors, `end lane`, lane changes inside fork branches and legacy activity syntax fail explicitly. Swimlanes `|Name|` (no color) lay out one column per lane in order of first appearance, with a header per column; nodes are centred in their lane and notes stay beside their target. Edges between lanes leave their source row through the gap below it, so they do not cut through nodes of other lanes in that row. Back edges (`while`, `repeat`) run in a gutter inside their source lane's column, so loops stay in their lane. Lanes inside fork branches are unsupported. Branch-label conditions `or`/`and` are literal text inside the diamond.

Activity semantics are not represented as classes. The flat control-flow model is validated for reachability and completion; its dedicated layout ranks forward edges and routes loops through inter-row gaps and exterior lanes. Rank-skipping and parallel empty branches have separate bypass routes so they are not hidden by action nodes. Decisions size around text; actions use rounded rectangles; starts/stops and joins have their own shapes. Complex edge-edge crossings and optimal graph aesthetics remain possible gaps.

[Source example](../examples/diagrams/activity.puml) · [SVG](../examples/diagrams/activity.svg).

`repeat` ... `repeat while (c)` and `repeat while (c) is (label)` lower to an entry merge node, the body, and a decision whose back edge (labelled with the `is` label, empty when omitted) returns to the entry; the exit edge is unlabelled. `repeat while (c) not (label)` is `UnsupportedFeature`; a `repeat` without its closing `repeat while` is `Syntax`; `backward` is not supported. [Source example](../examples/diagrams/activity-repeat.puml) · [SVG](../examples/diagrams/activity-repeat.svg).

`fork`, `fork again` and `end fork` draw a fork bar, one edge per branch, and a join bar that every branch exit enters. A fork needs at least two branches (a single-branch fork is `Syntax`); an empty branch, or a branch that ends in `stop`, `kill`, `end` or `detach`, is `Syntax`. Forks nest inside `if` and `while` under the shared nesting limit. Both bars are sized after placement to span their branch columns. Known limitation: a sibling node on the same rank as a bar may sit under the bar's span. `split`, `split again`, `end split`, and `end merge` remain `UnsupportedFeature`. [Source example](../examples/diagrams/activity-fork.puml) · [SVG](../examples/diagrams/activity-fork.svg).

`note left: text` and `note right: text`, or the block form `note left` ... `end note`, attach to the most recent action or decision. The note is drawn as a box beside its target with a dashed connector and takes no part in control flow; the body is literal. One note per side per node is supported. A note before any action or decision is `Syntax`; `note top`/`bottom`, floating notes and notes on edges are `UnsupportedFeature`; a second note on the same side of one node is `UnsupportedFeature`. Note colors are not supported. [Source example](../examples/diagrams/activity-notes.puml) · [SVG](../examples/diagrams/activity-notes.svg).

## Architecture and evidence

All four families use the same input/include ports, runtime block dispatch within typed stages, measurement port, immutable scene, generator interface and output delivery. No runtime dependency or external rendering process was added. Public model/presentation fields are intentional pre-1.0 extensions; the existing typestate transition and adapter signatures remain unchanged. Literal scopes are shared by directive extraction and family selection. The common scene gained a genuine rounded-rectangle primitive for activities; it did not gain family-specific output adapters.

Tests cover mixed documents, custom generators, virtual input readers, source/include provenance, early cumulative model budgets, malformed syntax, font-dependent geometry, XML, deterministic class output, deep/wide trees and control-flow semantics. Native resvg rasterizations of the four examples were visually inspected. Two visual regressions were reproduced and fixed: loop routes crossing stop shapes and long text crossing decision diamonds.

Official Java PlantUML 1.2026.8 (OpenJDK 27) independently accepts all four added examples; SVG XML and selected expected labels pass checks. This is a small syntax/content reference check, not an official conformance percentage or image-equivalence test. [Recorded reference checks](benchmark-data/family-reference-checks.jsonl).

Tree release benchmarks use the existing five-warmup/30-sample harness. The deep input contains more source bytes because each node's depth marker grows; compare layout separately from end-to-end parsing. [Raw benchmark samples](benchmark-data/family-expansion.jsonl). Earlier Java/Rust comparison results remain historical, tied to their recorded source commit; this expansion does not retroactively update those ratios.

| Tree fixture | Source bytes | Layout median | Full render median | Full render p95 |
| --- | ---: | ---: | ---: | ---: |
| mindmap-wide-1000 | 11913 | 1.465 ms | 5.268 ms | 5.830 ms |
| mindmap-deep-1000 | 510414 | 1.364 ms | 8.524 ms | 8.875 ms |

Measured on the existing Intel i7-10750H host using Rust 1.98.1, release/thin LTO, bundled Liberation Sans. Shared machine; no affinity/frequency pinning or hard performance guarantee.

## Final verification and review

76 integration tests and four doctests pass. The no-default-feature suite, external consumer, clippy with warnings denied, formatting and release build pass. One independent read-only review found compact-arrow lexical ambiguity, hidden bypass/parallel activity branches, and cardinality spacing at larger fonts. It also identified deep-activation spacing and lost blank lines. All five were fixed with failing-then-passing regression tests; no review finding remains deferred. Fixes were validated by tests, without a second review round.

The line-count budget is a deliberate additional limit: preserving blank lines must not make whitespace-heavy inputs allocate millions of source-line records. Large valid documents may require increasing that option. Rich formatting, unsupported directions/styles/activity constructs, and general complex graph routing remain compatibility exclusions, not claimed implementations.
