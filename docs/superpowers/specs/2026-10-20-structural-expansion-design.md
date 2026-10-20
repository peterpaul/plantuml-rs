# Structural layout improvements, objects, and use cases

Status: proposed specification. This document does not implement or authorize execution of the slice. The user requested specification and planning only.

Repository baseline: `cd3653cfe9920661f9888189c1379aba2449ac09` on `native-renderer`, including the independent review and hardening commits `7296832..cd3653c`. [Current graph-family evidence](../../graph-families.md) records the fresh-context read-only review, fixes, six supported family subsets and remaining layout issues. This brief was reconciled with those commits; recorded verification is historical, not a fresh test run by the specification author.

## Intent, alternatives, and order

Improve the shared layout used by existing classes, states, and components, then add object and use-case diagrams as distinct semantic families. Prioritize readability and truthful compatibility over family count. Preserve fast native embedding and the typed compiler stages.

Alternatives considered: compound containers would unlock packages, deployment, and hierarchical states but need a larger nesting/routing design; sequence/activity expansion would deepen those families but leave the known graph weaknesses unresolved. This bounded structural slice reuses the graph core, improves three existing families, and tests new literal-body and curved-node boundaries. Containers and hierarchy remain a later project.

Implement in this order:

1. Spread cyclic graphs across ranks without changing semantic directions, and test upward routes.
2. Reuse exterior lanes for edges with disjoint vertical spans.
3. Add plain object diagrams.
4. Add flat use-case diagrams and contextual actor dispatch.
5. Verify integration, examples, reference behavior, and performance.

Before product edits, read the recorded review and preserve its regressions: literal headers, strict state/component declarations, history markers, first-conflict locations, escaped backslashes, compact decorated arrows and endpoint-label stacking. Inspect only the boundaries this slice changes; do not repeat the completed review or reimplement its fixes. Bytecode caches must remain ignored.

## Global constraints

- Rendering remains entirely native Rust, with no external process/service fallback and no new runtime dependencies.
- Preserve the existing typestate transitions and adapter signatures. Add `Diagram::Object` and `Diagram::UseCase` as documented pre-1.0 public enum extensions; do not encode either family as classes, components, or sequences.
- Preserve edition 2024, MSRV 1.91, unsafe-code prohibition, optional CLI, default library-only dependency graph, font license, and current resource-limit defaults.
- Preserve source/include provenance, early cumulative budget charging, deterministic ordering, single-pass label decoding, XML escaping, and checked finite scene bounds.
- Use the existing presentation and measurement ports. No rich text, shaping/fallback, theme cascade, arbitrary CSS, or new output format is included.
- Java and Graphviz are development reference/benchmark tools only. Record the actual reference version/hash and distinguish it from the documented language target.
- Existing positive grammar and semantic regressions remain supported. Expected graph coordinates may change; correctness tests must not depend on historical SVG coordinates.

## Existing-family improvements

### Preserve the reviewed label guarantees

Endpoint-label stacking is already implemented and is a preservation requirement, not a new task. Retain disjoint label rectangles across all main/endpoint labels, at least 4 units from every node envelope, outside arrowhead/diamond envelopes. Keep the existing deterministic stacked rows starting 16 units beyond the node row, the current measured gap reservations and 24-unit terminal corridor. Verify these invariants after ranking and lane changes, including multiple self loops and font sizes 4, 14, 48, and 256.

Retain route/node avoidance and decoration ownership. Large reservations may return `ResourceLimit`; never silently drop labels or shrink fonts. Routes may still cross label text, and dense stacked rows can make gaps tall. Route-label avoidance and compact label packing are explicitly deferred to a separate routing design; this slice must report that limitation rather than claiming it fixed. The review already supplied label-spacing regressions, so no redundant spacing rewrite or mandatory new failing test for already-fixed behavior is required.

### Cyclic ranks

Replace one-row SCC placement with a deterministic acyclic orientation used only for ranking. An iterative DFS visits roots and outgoing edges in source order; use reverse finishing order as a total node order. For each non-self edge, orient the temporary ranking edge from the earlier to the later node in that order, reversing it only in the ranking copy when necessary. Longest-path ranks on this DAG spread cycles vertically. Keep the original node/edge arrays, endpoint indexes, semantic directions, cardinality ownership, and arrow decorations unchanged. Self edges do not affect ranks. Existing bounded ordering sweeps may operate on the ranking copy.

For a ten-node simple directed cycle without additional edges, all ten nodes occupy distinct ranks. A 100-node simple cycle must have maximum row population one, eliminating its previous 100-node-wide row; no general aspect-ratio target is implied. Test shuffled declaration/edge orders for determinism within each input, not identical geometry across reordered inputs. Disconnected nodes and DAGs remain valid. Exercise upward adjacent routes using a two-node cycle and upward skip routes using a cycle of at least three nodes. Both must retain all node/label/decorative geometry checks, including distinct parallel/opposite routes. A 1,000-node sparse cyclic graph must render iteratively with the committed short labels; a 40,000-node stress input must either render within configured limits or return `ResourceLimit`, never recurse or panic. This is a bounded heuristic, not optimal feedback-arc selection, aspect ratio, or Graphviz parity.

### Exterior lane reuse

Retain safe local routes and the existing fallback. For blocked rank-skipping routes, assign the existing preferred side, then reuse exterior lanes only when their closed vertical gap-index intervals are disjoint. Sort by interval start, end, then edge index; select the lowest free lane deterministically. Two intervals sharing a gap cannot share a lane. Preserve distinct tracks for overlapping, parallel, and opposite-direction routes. Reserve final lane width before emitting coordinates.

This reduces wasted width on nonoverlapping detours; it does not promise fewer crossings or shorter total routes on every graph. Interval allocation should use ordered sets/heaps and linear-sized state, not an all-pairs search. Acceptance includes a fixture where four nonoverlapping blocked detours on one side use one lane, and an overlapping fixture where all required lanes remain distinct.

## Object diagram subset

Use `@startuml` / `@enduml`. An `object` declaration is a strong object-family marker. Accepted forms:

| Form | Meaning |
| --- | --- |
| `object Id` | Explicit object |
| `object "Display name" as Id` | Display label separate from symbol key |
| Either declaration followed by `{}` | Empty body |
| Either declaration ending with `{`, then physical field lines, then `}` | Plain ordered fields |
| `Id : field text` | Append one field line to an object |
| `A -- B`, `A --> B`, `A <-- B`, `A .. B`, `A ..> B`, `A <.. B` | Plain, directed, or dashed links |
| `A *-- B`, `A --* B`, `A o-- B`, `A --o B` | Composition/aggregation with explicit owner |

All links support an optional `: label` and quoted cardinalities on either endpoint using the existing class endpoint convention. Bare identifiers follow `syntax::identifier`; link endpoints are bare aliases in this subset, with forward declarations allowed. Unknown aliases return `UnknownIdentifier`. Unlike classes, object link references do not invent implicit types. A field statement may precede the object's declaration and resolves afterward. Repeated explicit object declarations return `DuplicateAlias`.

Fields are plain text, not expressions, methods, or evaluated assignments. Preserve order across body and external field lines by source occurrence. A line consisting only of `}` closes a body; quotes/braces elsewhere in a field stay text. Blank body lines are retained and charged as field lines; a blank external field is also retained. Nonempty inline bodies, nested objects, maps, diamonds as independent association objects, inheritance/realization, packages, notes, colors, stereotypes, ports, and per-field formatting are excluded. For malformed supported syntax return `Syntax`; excluded constructs return `UnsupportedFeature`.

Object fields are literal scopes for block extraction, family selection, and presentation extraction. A body line `usecase Hidden`, `actor Hidden`, or `skinparam defaultFontSize 80` is field text. Preserve include provenance per node, field, and link. Charge nodes + field lines + links before storage, including buffered unresolved statements.

Draw objects as rectangles with underlined display labels and a separator only when fields exist. Underline each measured header line with existing scene line primitives; do not underline fields. Reuse graph geometry and existing endpoint decoration helpers, extracting small shared helpers only where both class and object adapters need them. Do not reuse `ClassDiagram` as the object model.

Example for implementation/reference verification:

```plantuml
@startuml
object "customer : Customer" as Customer {
  name = "Ada"
  active = true
}
object "order : Order" as Order
Order : total = 42
Customer "1" o-- "many" Order : places
Order --> Order : revises
@enduml
```

## Flat use-case subset

Use `@startuml` / `@enduml`. Accepted node declarations:

- `usecase Id`, `usecase "Display name" as Id`.
- `(Display name)` and `(Display name) as Id`.
- `actor Id`, `actor "Display name" as Id`, in a use-case-selected block.

Links accept `--`, `->`, `-->`, `<-`, `<--`, `..>`, `<..`, `<|--`, and `--|>`, with optional plain `: label`. Generalization normalizes child at `from`, parent at `to`, with a hollow head at the parent; both endpoints must be actors or both must be use cases. Other links may connect either node kind. Labels such as `include`, `extend`, or `<<include>>` remain plain text; no behavioral inclusion semantics or stereotype formatting is inferred. Arrow length hints are ignored as in the flat-state subset. Undirected dashed `..` and other arrow forms remain excluded.

Bare endpoints must resolve to declared aliases, including forward aliases. A parenthesized endpoint creates an implicit use case keyed by its decoded label. One explicit use-case declaration may upgrade that implicit node without an extra node charge; a second explicit declaration or an actor declaration attempting to reuse that key is `DuplicateAlias`. Explicit aliases use the alias as key; unaliased parentheses use the decoded label. Distinct keys may share display labels. Unknown bare endpoints return `UnknownIdentifier`; actor inference from undeclared names is intentionally excluded.

Parenthesized labels are nonempty single physical lines; existing escaped newlines work. Parentheses inside quoted display names are literal. Nested/unescaped parentheses inside parenthesized names are unsupported; an unmatched closing/opening delimiter is `Syntax`. Parenthesized aliases, colon actor shorthand, multiline quoted declarations, business actor/use-case variants, packages/system-boundary rectangles, notes, colors, directions and stereotypes on declarations are excluded. Colon actor shorthand retains existing activity classification and its syntax/mixed-family diagnostics; no new colon-scope disambiguation is included.

Use cases are real ellipses. Size a measured padded text rectangle `(w, h)` to fit inside the ellipse: outer width at least `sqrt(2) * w`, height at least `sqrt(2) * h`, with minimum width 80 and height 40. Center each line of plain text. Actors use a stick glyph with measured text underneath, contained in a conservative node envelope. Reuse a small actor-drawing helper with sequence rendering only if extraction preserves existing sequence glyph/label behavior; it is not a reason to redesign sequence layout.

Extend the internal geometry interface with a node attachment policy. Use-case ellipses request cardinal points: top, bottom, or right midpoint as appropriate, including self loops. Terminal points must lie on the drawn ellipse, not a bounding-box corner. Preserve the old graph-core wrapper's behavior for existing adapters. Actor routes attach at conservative envelope boundaries; all routes retain orthogonality and node avoidance. Parallel edges may share their final approach to a cardinal point, but their full routes must remain distinct.

```plantuml
@startuml
actor "Customer" as C
actor "Administrator" as Admin
usecase "Place order" as Place
(Validate payment) as Pay
C --> Place
Place ..> Pay : include
Admin --|> C
@enduml
```

## Dispatch and validation

Add strong markers for `object`, `usecase`, and structural parenthesized declarations/endpoints outside labels/quotes/literal bodies. `actor` is contextual: when a use-case marker exists, actors belong to use cases regardless of declaration order; without one, retain existing sequence behavior. `participant` remains a strong sequence marker and conflicts with use-case declarations. Actor-only inputs remain sequences. An explicit `actor` accompanying an object block still conflicts with the object family. Preserve existing component/interface and state-pseudostate rules.

Do not scan message labels, field text, notes/actions, descriptions, or quoted names for markers. Parentheses in `if (...)`/`while (...)` remain activity syntax. Preserve multiline-action literal scopes even when their contents resemble use-case declarations; an unclosed action remains a syntax error. A completed activity action and a structural use-case declaration outside it conflict. Strong markers from different families return `AmbiguousFamily` at the first conflicting structural statement, independent of declaration order. Avoid an unconditional full arrow scan on every sequence line; retain a cheap delimiter/keyword gate.

Validation rejects invalid public-model indexes before layout with original link provenance, duplicate aliases, and invalid generalization kinds. Keep existing diagnostic codes. New model element counts participate in the existing cross-block budget. Do not weaken include/root/output restrictions or introduce a parser-selected output adapter.

## Acceptance, evidence, and completion

- Preserve all existing semantic, geometry, deterministic-output and adapter tests. Add failing-then-passing behavior tests for each changed contract; record honestly when a preservation/integration test already passed.
- Exercise class/state/component routes after each shared change; verify endpoint directions and class diamond/cardinality ownership. Geometry assertions must cover node clearance, all-pairs label disjointness, decoration clearance and upward adjacent/skip routes, not only SVG strings. Cover self/parallel/opposite links, tiny pseudostates, long/multiline labels, and font extremes. Preserve all reviewed parser/dispatch regressions when adding new families.
- For each new family cover every accepted grammar form, aliases/forward resolution, malformed/excluded syntax, source/include context, early budgets, XML, repeated-byte determinism, and invalid model indexes. Add one eight-family document and library-only external consumer/custom adapter cases. Use existing presentation defaults and a custom measurer.
- Create native-rendered examples for cyclic classes, endpoint-label stress, objects, and use cases; rasterize and inspect them. Document crossings, detours, and any remaining label limitations instead of claiming a general optimization solution.
- Add six original Java reference fixtures per new family: declarations/aliases, field or curved-label layout, escapes/XML, endpoint direction/ownership, self/parallel links, and disconnected/cyclic topology. Check identical source bytes, acceptance, SVG XML and selected labels. Keep native semantic assertions separate. Do not remove a failing compatibility probe just to make a comparison green: retain it as a documented expected deviation, fixing the renderer or recording the exact unsupported behavior.
- Record a fresh pre-change native baseline, then stage/full timings for existing cases and new 100/1,000-node object/use-case fixtures, with five warmups and 30 samples. Objects: chain plus every tenth node back edge, two fields per node. Use cases: two declared actors plus N use cases, alternating actor links, use-case chain and every tenth node back edge. Case names specify N use cases; record total nodes too.
- Rerun the existing four-case Java comparison and a four-case manifest containing state-100, component-100, object-100, and usecase-100, using identical sources. Preserve 50 Java warmups/30 samples and paired cold methodology. Record revision/dirty state, input/binary/reference hashes, versions, CPU/font and raw samples in new files. For native unchanged fixtures compare baseline/new binaries in at least three alternating paired batches, each with five warmups/30 samples, excluding compilation. Investigate median regressions above 20% that repeat in at least two pairs; report the paired spread and noisy/inconclusive results. A single historical baseline or unchanged SVG byte size is not fresh timing evidence. Disclose accepted quality tradeoffs rather than treating noisy one-off samples as failures.
- Run all AGENTS.md implementation gates and existing Python harness tests. Obtain one independent read-only review if the execution environment supports it; otherwise explicitly record self-review and the absent independent review. Fix important findings with regressions. Missing reference tools leave the corresponding evidence items unverified; do not invent results or add a fallback.

Stop after this slice. Publish an implementation report with exact support, API enum additions, verification, performance, Java observations and remaining gaps. Update README/compatibility, not AGENTS.md feature inventories. No push, merge, release, or publication is authorized by this planning request.

## Remaining gaps and sources

This slice improves three existing structural families and brings the native subset inventory to eight families only after implementation. It does not close compound graphs, deployment, state hierarchy, component interfaces/ports, activity concurrency, preprocessing/themes, rich text, directions, or global crossing/label optimization. Those remain separate work with their own acceptance corpora.

Syntax references: official [object documentation](https://plantuml.com/object-diagram) and [use-case documentation](https://plantuml.com/use-case-diagram), inspected 2026-10-20. The grammar above deliberately selects narrower local support. The existing language target/reference-version distinction remains unchanged. No product tests, reference renders, or performance experiments were run while writing this specification.
