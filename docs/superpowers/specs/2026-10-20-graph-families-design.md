# Graph layout hardening, flat states, and components

Status: proposed specification for implementation by Claude. This change contains documentation only; none of the behavior below is implemented by this specification.

Baseline: `fa91a05652e08898d220b0fbeb3c64cee262218b` on `native-renderer`. Read this together with [current coverage](../../family-expansion.md) and [compatibility gaps](../../compatibility.md).

## Purpose and choice

Advance the native renderer toward broader PlantUML coverage while improving an existing family. The next slice first makes class routing reusable and safer, then adds two distinct graph families: flat states and components. It must exercise the existing library and adapter boundaries rather than add family-specific input or output paths.

Alternatives considered: completing sequence/activity first would improve depth but leave graph reuse untested; adding many small tree/data families would increase family count without addressing the known class routing weakness. This slice balances depth and breadth. Hierarchical states, nested component containers, and a general graph optimization engine are separate future slices.

The requested deliverables are this specification, an executable implementation plan, and a Claude handoff prompt. Implementation must happen in a later session. The proposed scope is a recommendation, not a claim of previously approved feature details.

## Order and completion boundary

1. Extract shared graph geometry while preserving existing class semantics.
2. Improve class routes, parallel/self edges, and measured label placement using that geometry.
3. Add a flat state model, parser, validation, and renderer.
4. Add a component model, parser, validation, and renderer.
5. Verify library/CLI integration, inspect examples, and record native and official Java evidence.

Stop when the acceptance matrix and evidence requirements below pass. Do not extend the language beyond the listed forms to chase upstream examples. Preserve every previously supported family.

## Global constraints

- Runtime rendering is entirely native Rust. No Java, Graphviz, browser, remote service, or external rendering fallback.
- Retain Rust edition 2024, MSRV 1.91, `unsafe_code = "forbid"`, and the existing optional `cli` feature using usage-rs 7.0.0. Add no runtime dependencies for this slice.
- Preserve existing typestate transitions and input, include, measurement, generator, and output adapter signatures. New `Diagram` variants and exported family model types are intentional pre-1.0 API additions; document exhaustive-match impact.
- Keep the existing font, presentation rules, plain text behavior, and resource limits. Charge model elements before insertion; retain the 200,000 physical source-line default and cumulative document budgets.
- Keep source/include provenance on new nodes, transitions/links, and diagnostics. Do not introduce recursive graph traversal or an unbounded route search.
- Output must be finite, bounded, deterministic, selectable-text SVG through the existing scene and generator. Pixel or coordinate parity with Java is not required.
- Java PlantUML is permitted only for development reference checks and benchmarks. Pin the actual JAR version/hash in evidence; never silently substitute the documented language target.

## Shared graph geometry and class improvements

Separate graph measurement, placement/routing, and family drawing. Reuse the existing iterative strongly connected component decomposition and rank calculation. The geometry layer accepts measured rectangular node envelopes and directed endpoint indexes; it knows no class, state, or component semantics. Family renderers own glyphs, line styles, endpoint decorations, and text emission.

Preserve node and edge source order as stable tie breakers. Keep the existing bounded crossing-order sweeps; do not add force-directed layout or global crossing minimization. Reserve row gaps and outer lanes using measured edge labels, endpoint labels, and incident-edge counts before placing nodes. Text measurement and drawing must use the same effective presentation.

For class, state, and component routes:

- Distinct node envelopes do not intersect.
- Each polyline joins the correct node boundaries. Its nonterminal segments do not enter any node envelope. Rounded/circular glyphs may use their conservative rectangular envelopes for routing; attach circular pseudostates at north/south boundary points.
- Self edges have visible nonzero loops outside their node. Parallel edges have distinct routes and separately retained labels; opposite-direction edges remain distinguishable.
- Main labels and endpoint cardinalities have measured rectangles outside every node envelope, with at least 4 units of clearance. Decorations retain at least the current 14-unit diamond depth and 9-unit arrowhead depth in their terminal corridors.
- Do not rely on painting opaque nodes over intersecting routes. Emit edges first for presentation, but prove geometry separately.

Use bounded deterministic routing: prefer simple local orthogonal routes when clear; otherwise use row-gap corridors and dedicated exterior lanes. A safe fallback can leave a node vertically into a reserved gap, move horizontally to an exterior lane, travel vertically outside all nodes, then approach the target through its reserved gap. Allocate distinct per-edge tracks and label space before node placement, so correctness does not depend on retrying arbitrary candidates. This can produce long routes and large diagrams; existing dimension/primitive limits may reject them with `ResourceLimit`. Edge-edge crossings, route length, and all-pairs label overlap optimization are not acceptance guarantees. No new layout resource-limit field is required.

Class syntax and decoration ownership remain unchanged. Expected SVG coordinates may change. Preserve all semantic assertions, large-font cardinality regressions, identifier-ending `o` parsing, and determinism tests.

## Flat state diagrams

Use `@startuml` / `@enduml`. Accept the following bounded grammar; `Id` means the existing `syntax::identifier` rule, and quoted strings use existing escapes:

| Statement | Meaning |
| --- | --- |
| `state Id` | Declare a simple state |
| `state "Display name" as Id` | Declare a named state |
| `Id : description` | Append a plain text description line |
| `Id --> Id : label` or `Id -> Id : label` | Directed transition; label optional |
| `[*] --> Id` or `[*] -> Id` | Initial transition; label optional |
| `Id --> [*]` or `Id -> [*]` | Final transition; label optional |

Compact arrows without spaces work. `->` and `-->` both mean solid directed transitions; their upstream length hints are ignored and documented. Reverse, dashed, decorated, or direction-specific state arrows are excluded for this slice. Transition text such as `event [guard] / action` remains plain text; do not interpret or execute guards/actions.

Bare state references and description statements create implicit simple states. One later explicit declaration may replace the implicit display label without changing node index or charging another node. A second explicit declaration of that alias is `DuplicateAlias`. State aliases are unique within the block. Forward references, disconnected states, cycles, self edges, and repeated transitions are valid. A state diagram is not an activity: do not require reachability from the initial node or a completed terminal path.

Intern at most one initial and one final pseudostate per block, distinguished by source/target position of `[*]`. Charge each on first insertion. Reject `[*] --> [*]` as unsupported in this subset. Description lines require a simple-state identifier, not `[*]`. An empty description is retained as a blank description line. Descriptions are single physical lines; quoted/escaped multiline display and transition labels use the existing text conventions. A line `Idle : skinparam defaultFontSize 80` is literal description text.

Model states, pseudostates, descriptions, and transitions explicitly. Do not encode states as classes or activity actions. Draw simple states as rounded rectangles, with a header/body separator only when description lines exist. Initial nodes are filled circles; final nodes have an outer ring and inner filled circle. Transitions use shared graph routes and solid arrowheads. Use the common palette and text measurement; reuse existing scene primitives.

Reject composite braces, regions, history `[H]`/`[H*]`, choice/junction/fork/join stereotypes, entry/exit pseudostates, state notes, per-node colors, and other unsupported state commands. These require later semantic work, not silent flattening.

Example that implementation must accept and check against Java:

```plantuml
@startuml
state "Waiting for work" as Idle
state Running
Idle : Ready for input
[*] --> Idle
Idle --> Running : submit [valid] / begin
Running --> Running : progress
Running --> Idle : retry
Running --> [*] : finish
@enduml
```

## Component diagrams

Use `@startuml` / `@enduml`. Accept:

| Statement | Meaning |
| --- | --- |
| `component Id` | Declare a component |
| `component "Display name" as Id` | Declare a named component |
| `[Display name]` or `component [Display name]` | Declare an unaliased component |
| `[Display name] as Id` or `component [Display name] as Id` | Declare an aliased component |
| `A --> B`, `A <-- B` | Solid directed link |
| `A ..> B`, `A <.. B` | Dashed directed dependency |
| `A -- B`, `A .. B` | Solid/dashed undirected link |

Links accept optional `: label`. Each endpoint may be a bare declared alias or a bracket component expression. A bracket expression may create an implicit component; a bare unknown alias returns `UnknownIdentifier`, avoiding speculative inference of other element types. Unaliased bracket expressions use their decoded label as their symbol key; explicit aliases use the alias as key. For example, `[API]` and `component API` share key `API`; `component "API" as Public` has key `Public`. Reference aliased declarations through their alias. Distinct keys may have the same display label.

Allow forward alias references by resolving links after scanning declarations, while charging each recorded link before storage. Allow one explicit declaration to upgrade an implicitly created bracket component; reject repeated explicit declarations as `DuplicateAlias`. A bare bracket declaration counts as explicit. Preserve source order and original link direction after normalizing reverse arrows.

Bracket labels are nonempty single physical lines. Escaped newlines follow existing label decoding. Literal `[`/`]` inside bracket labels and escaped bracket delimiters are unsupported. Arrow and colon characters inside brackets or quotes are label text, not operators. Tokenization must understand both scopes. Compact arrows work, including names ending in `o`.

Draw components as measured rectangles with the standard small component symbol in the header area, reserving space so the symbol does not cover text. Component semantics remain a dedicated model, even though graph geometry is shared. This slice does not add interfaces/lollipops, ports, packages, nodes, databases, nested containers, stereotypes, notes, or deployment notation. In a component-selected block, `interface` is an explicit `UnsupportedFeature` diagnostic; do not accidentally produce a mixed class/component model.

```plantuml
@startuml
component "Public API" as API
[Worker] as W
component Store
API --> W : submit
W ..> Store : persist
API --> W : retry
W --> W : poll
@enduml
```

## Family selection and errors

Keep message-only `A -> B` as sequence syntax. Select state using an unquoted top-level `state` declaration or a transition endpoint exactly `[*]`. Select component using a top-level `component` declaration or bracket declaration/link endpoint other than state pseudostates. A bracket in a message label, class member, activity action, note, quoted name, or state description is not a marker. `[H]`/`[H*]` at a transition endpoint select state, then produce an unsupported-history diagnostic.

Class/interface declarations remain class markers unless a component marker selects a component block; interface in that block is unsupported as specified above. Contradictory strong markers (class + component, state + component, state + participant, activity + state, etc.) return `AmbiguousFamily` at the conflicting source statement. Resolve selection from all structural statements, not whichever marker appeared first. Keep mind maps under their existing block kind.

Preserve current literal-scope behavior. State description and link/transition label contents must not be re-scanned as declarations, presentation commands, or diagram markers. Do not broaden preprocessing semantics in this slice.

Use existing diagnostic codes: malformed accepted forms `Syntax`, excluded constructs `UnsupportedFeature`, repeated declarations `DuplicateAlias`, unresolved component aliases `UnknownIdentifier`, incompatible families `AmbiguousFamily`, and exhausted existing budgets `ResourceLimit`. Attach the actual source line and include context. Validation must also reject out-of-range model endpoints before layout; public models must not cause indexing panics.

## Acceptance and evidence

Each implementation task has focused behavioral regressions observed failing before its behavior is added. The following are mandatory:

1. Class routes: rank-skipping edges past intervening nodes; unequal-height rows; self loops; parallel and opposite-direction links; multiline relation labels/cardinalities at font sizes 4, 14, 48, and 256. Assert node/segment/label geometry, not only emitted strings.
2. States: declaration/implicit upgrade, description ordering, initial/final distinction, cycles/disconnected nodes, self/parallel transitions, long labels, rejected hierarchy/history, duplicate aliases, and include provenance. No activity completion rules leak into validation.
3. Components: every accepted declaration/link form, forward aliases, bracket/quoted punctuation, reversed dependency direction, implicit upgrade, unknown aliases, rejected ports/nesting/interfaces, and include provenance.
4. Cross-family: one six-family document, exact output count/order, custom input/include/measurement/generator paths, byte-identical repeated SVG, XML escaping, malformed quote/bracket diagnostics, and cumulative limits across blocks. No-default-feature consumer must still compile.
5. Limits: new node/edge/description accounting charges before insertion; implicit upgrades do not double-charge. State element count is nodes + description lines + transitions; component count is nodes + links. Layout handles 1,000-node sparse graphs iteratively or gives an existing dimension/primitive limit diagnostic, never stack overflow or panic.

Run existing all-feature and library-only suites, doctests, formatting, clippy with warnings denied, external consumer check, and release CLI build. Record actual commands/results and any environment limitation. The baseline has 76 integration tests and four doctests; do not present that historical count as current verification.

Create original `.puml` and `.svg` examples for states/components and a class-routing stress example; inspect native rasterizations. For each new family run at least six small positive fixtures against official Java: aliases, labels/escaping, self/parallel edges, reverse links where supported, disconnected/cyclic topology, and pseudostates or bracket endpoints as appropriate. Verify Java acceptance, parse SVG XML, and check expected labels. Do not infer semantic or image parity from Java acceptance alone. Reference rejection of locally excluded syntax is not required; many exclusions are valid upstream.

Add 100-node and 1,000-node sparse state/component benchmark fixtures (chain plus every tenth node back edge; short ASCII labels). Measure preprocessing, parsing, validation, layout, generation, and full native render with five warmups/30 samples. Refresh the existing four-case Java comparison at the final implementation revision and add 100-node state/component cases using byte-identical inputs for both engines. Keep Java's existing 50 warmups/30 samples and paired cold CLI methodology; record JAR hash, Graphviz/JVM/Rust versions, CPU, font, fixture/binary hashes, source revision and working-tree state. Timings must not substitute output correctness checks.

Take a fresh pre-change native baseline for unchanged fixtures on the same machine, retain samples, and investigate repeatable median regressions above 20%. This is a review threshold, not a universal speed SLA. Document accepted quality/performance tradeoffs. No unqualified speedup or full parity claims; never overwrite historical measurements with unlabeled new results. If Java/Graphviz is unavailable, record the precise missing comparison and leave that evidence item incomplete rather than inventing results or adding runtime fallbacks.

## Remaining gap and later work

After this slice, six families will have bounded native support. Flat states do not close hierarchical state semantics; components do not close deployment, containers, ports, interfaces, or C4/macros. General edge/label optimization, directions, rich text, shaping/fallback, preprocessing, themes, sprites, and all other missing families remain open. Completing them is feasible in stages but not implied by this slice; visual identity with Graphviz/Java would require much broader layout/font compatibility work.

## Sources

Official [state documentation](https://plantuml.com/state-diagram) and [component documentation](https://plantuml.com/component-diagram), inspected 2026-10-20. The pages establish the syntax families; the grammar tables above deliberately select narrower local subsets. The existing language target remains PlantUML 1.2026.9; the available reference JAR is 1.2026.8. No reference runs or performance tests were executed for this documentation-only change.
