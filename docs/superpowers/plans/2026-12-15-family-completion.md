# Family completion slices (sequence, class, object, use case, state, component, activity, mind map, C4)

Status: 28 of 29 slices done, verified 2026-12-18 against commits and CLI probes. Slice 09 is partial (see its entry). Each slice's entry names its commit.

## Scope and verified baseline

Goal: make the supported-but-partial families more complete, in small shippable steps, without claiming full PlantUML compatibility. Every gap below was checked in `src/frontend/*`, `src/layout/*` and `src/domain/*` on 2026-12-15 (not only in the docs). "Current" lines cite the code path that produces the present behavior.

Verified facts that shape the plan:

- Sequence: only `participant`/`actor` declarations; fragments only `alt`/`loop` (`else` only inside `alt`); `note over` accepts one participant and is centered on its lifeline (`src/frontend/sequence.rs`, `src/layout/sequence.rs:215`).
- Class: `abstract`, `enum`, `annotation`, `package`, `namespace` and `..` links fall through to `UnsupportedFeature` (`src/frontend/classes.rs`).
- Object: `map` is not recognized, so a map block is parsed as a sequence and rejected (`src/frontend/dispatch.rs`).
- Use case: `..` is not in the arrow table (`src/frontend/usecase.rs:13`); `:Name:` actors are classified as activity by `dispatch.rs` (any line starting with `:`), which yields `AmbiguousFamily` in a use-case block.
- State: `<<choice>>`/`<<fork>>` and `state X {` are rejected in `declare` (`src/frontend/state.rs`).
- Component: `interface` is rejected in component blocks (`src/frontend/component.rs:171`); `()` lollipops are not parsed.
- Activity: `elseif`, `repeat`, `fork`, `note`, `detach`, `kill`, `end`, `|lane|`, and `if (c) then` without a branch label are rejected by the catch-all (`src/frontend/activity.rs`, `condition()` requires `) then (`).
- Mind map: `+`/`-` markers are rejected (`src/frontend/mindmap.rs`, depth 0); `_` and `[` styles are rejected; layout is rightward only (`src/layout/tree.rs`).
- Presentation: `skinparam` maps exactly three keys (`src/frontend/presentation.rs:72-85`); the model has `node_fill` and `line_color` with no skinparam path.
- Notes: no note syntax exists in any graph family or in activity; sequence and C4 only.
- Direction, stereotypes, packages, composites and swimlanes: absent everywhere (`docs/graph-families.md`, `docs/structural-expansion.md`, `docs/family-expansion.md` agree).
- Containers: `layout::graph_groups::layout_grouped` (compound geometry with padding and disjoint siblings) is used only by C4 (`src/layout/c4.rs:375`). Slices 23, 24, 25 and 26 reuse it rather than writing a second compound engine.
- C4: stereotype captions are not drawn (`docs/c4.md`, probe `c4-probe-stereotype`); relation positional `descr` is outside the signature (`src/frontend/c4.rs`, `RELATION` supported = 4).
- `@startwbs` returns `UnsupportedFeature` (`src/frontend/blocks.rs`). WBS is a separate family and is not a completion of a supported family; it is excluded (decision D13).

## Common rules for every slice

1. Before editing, run `git status`; preserve unrelated changes. Read the slice's listed files and the matching `tests/*.rs` file.
2. Failing first (AGENTS.md): add the listed regression tests, run them with `cargo test --offline --test <file> <name>`, confirm they fail for the stated reason, then implement the narrowest change.
3. Assertions are semantic (model kind, indexes, direction, dashed flag, error code) or geometric (rectangle containment, endpoint on boundary, disjointness, x/y ordering). Label presence alone never proves a slice.
4. Acceptance for every slice: the byte-identity check of slice 01 shows no change except the files the slice explicitly lists as changed. New examples go in `examples/diagrams/` with a `.svg` next to them, and the native rasterization of changed or new examples is inspected with a throwaway project outside the repository (not committed).
5. Each slice updates `docs/compatibility.md` (Implemented syntax or Deviations table) and the family document named in the slice. Unsupported forms named in a slice remain `UnsupportedFeature` or `Syntax` with a message; no generic graph or source panel fallback.
6. Public API: every new public field or variant is listed in the slice's "API" line with its exhaustive-match or struct-literal impact. No port, typestate or adapter signature changes.
7. Charge model budgets before inserting elements; keep iterative traversal; keep deterministic ordering (no hash-map iteration in output).

Final gate for every slice (from the repository root; add `--offline` when dependencies are cached):

```sh
cargo fmt --check
cargo test --all-features
cargo test --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --manifest-path tests/consumer/Cargo.toml
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --features cli
git diff --check
```

Do not commit or push unless the user asks. Java/JDK comparisons are optional development evidence (AGENTS.md); they are not gates and are not required for any slice.

## Slice index

| Id | Family | Title | Status |
| --- | --- | --- | --- |
| 01 | shared | Byte-identity snapshot harness | done |
| 02 | sequence | Double-head arrows and `return` | done |
| 03 | sequence | Fragments: opt, break, critical, par, group | done |
| 04 | sequence | Side notes and multi-participant notes | done |
| 05 | sequence | Participant kinds (database, entity, control, boundary, queue, collections) | done |
| 06 | sequence | Dividers, delays and `ref over` | done |
| 07 | shared | Skinparam subset: ArrowColor, NodeBackgroundColor | done |
| 08 | class, object, component | Stereotype captions | done |
| 09 | class | `abstract class`, `enum`, `annotation`, dotted association | partial |
| 10 | use case | Colon actors and dotted links | done |
| 11 | object | Map objects | done |
| 12 | state | Choice, fork, join and end pseudostates (flat) | done |
| 13 | activity | Branch-label and terminator forms: `if (c) then`, `elseif`, `detach`, `kill`, `end` | done |
| 14 | mind map | Left and right sides | done |
| 15 | mind map | Unboxed nodes and node fill colors | done |
| 16 | C4 | Person/System captions and positional relation description | done |
| 17 | activity | `repeat` loops | done |
| 18 | activity | Notes attached to the previous action | done |
| 19 | class, state, component, object, use case | Left-to-right direction | done |
| 20 | class, state, component, object, use case | Notes on named nodes | done |
| 21 | component | Interfaces and lollipop declarations | done |
| 22 | sequence | `create` and `destroy` lifelines | done |
| 23 | class | Packages and namespaces (compound container) | done |
| 24 | use case, component | System boundaries and packages (compound container) | done |
| 25 | state | One-level composite states | done |
| 26 | state | Nested composites and per-composite pseudostates | done |
| 27 | activity | `fork` / `fork again` / `end fork` | done |
| 28 | activity | Swimlanes: lane model and columns | done |
| 29 | activity | Swimlanes: cross-lane routing and loops | done |

## Slices

### 01 gate-snapshot: byte-identity harness (shared, tooling only)

- Status: done (`08154e4`, `tools: add SVG byte-identity snapshot script`).

- Current: no committed way to prove "byte-identical unless intended"; `tools/` holds Python benchmark tools only.
- Scope: add `tools/svg_snapshot.sh <cli-binary> <out-dir>`. It renders every `examples/diagrams/*.puml` and `tests/reference/**/*.puml` through the release CLI (check current CLI arguments with `--help` first) and writes a sorted `sha256sum` manifest. Running it twice on the same binary must give identical manifests.
- Out: no product code change.
- Model/frontend/layout: none. API: none.
- Tests: the script is checked by running it twice (shell check in the slice report), not by a Rust test.
- Docs: header comment in the script only.
- Acceptance: the manifest from the pre-slice HEAD binary is saved in the scratchpad (not the repository) and is the baseline for every later slice; `git diff --check` clean.

### 02 seq-arrows-return: double-head arrows and `return`

- Status: done (`9460eec`, `feat: add sequence double-head arrows and return`).

- Current: `A ->> B` fails in relation parsing (`>` is taken as an identifier); `return` falls through to `UnsupportedFeature`.
- In scope: `A ->> B : m` (same direction as `->`, standard arrowhead; D1), `A -->> B : m` (dashed); `return [label]` is a dashed reply from the receiver of the most recent unanswered message back to its sender. Under `autonumber`, a reply is numbered.
- Out: `->x`, `->o`, `<->`, `[->`, `&`, arrow colors, `activate` colors. `return` with no unanswered message is `Syntax`. `return` does not deactivate (D2).
- Model/API: no new variant; the reply is `SequenceEventKind::Message { dashed: true }`.
- Frontend: `src/frontend/sequence.rs`; keep a small vector stack of unanswered messages (no recursion).
- Layout: none.
- Failing-first (`tests/sequence.rs`, semantic): `double_head_arrows_match_single_head_indexes`; `return_replies_callee_to_caller_dashed`; `return_without_pending_message_is_syntax`; `return_is_numbered_under_autonumber`.
- Docs: `docs/compatibility.md` sequence bullet; `docs/family-expansion.md` sequence paragraph.
- Acceptance: snapshot diff empty for all existing files.

### 03 seq-fragments: opt, break, critical, par, group

- Status: done (`58b6c29`, `feat: add sequence opt, break, critical, par and group fragments`).

- Current: fragment starts accept only `alt` and `loop` (`sequence.rs`, filter `"alt" | "loop"`); `else` is valid only when the open fragment is `alt` (`validate`).
- In scope: `opt <label>`, `break <label>`, `critical <label>`, `par <label>`, `group <label>` as fragments (nesting uses the existing budget). `else [label]` is valid in `alt`, `par`, `critical` and `group`.
- Out: `else` inside `opt`, `loop` or `break` is `Syntax`; `ref` is slice 06; `end` mismatch stays `Syntax`.
- Model/API: none (`FragmentStart.kind` is already a string).
- Frontend: keyword table in `sequence.rs` and the `else` rule in `validate`.
- Layout: none expected (`text::draw` already labels any kind); verify that an empty label draws without a stray space.
- Failing-first (`tests/sequence.rs`): `opt_break_critical_par_group_parse_as_fragments` (semantic kinds); `else_rejected_for_opt_loop_and_break` (code `Syntax`); `else_accepted_for_par_critical_group`; geometry in `tests/layout.rs`: `fragment_frame_contains_nested_messages`.
- Docs: compatibility sequence bullet ("nested `alt`/`else`/`loop`/`end`" becomes the new list).
- Acceptance: existing `alt`/`loop` output byte-identical (snapshot).

### 04 seq-notes: side notes and multi-participant notes

- Status: done (`d7c1be8`, `feat: add sequence side notes and span notes`).

- Current: `note over A` only (`sequence.rs`); `note left of`, `note right of` and `note over A, B` fall to `UnsupportedFeature`; `layout/sequence.rs:215` centers every note on one lifeline.
- In scope: `note left of A : text`, `note right of A : text`, `note over A, B : text` (spans from the first to the last named participant; D3); each form also as a block closed by `end note`; `\n` decodes once (shared decoder).
- Out: `note across`, `note top/bottom`, `hnote`, `rnote`, notes with colors or `<<>>`, floating notes (`note "x" as N`). Each is `UnsupportedFeature`.
- Model/API: keep `SequenceEventKind::Note { over, label }` unchanged; add `SideNote { over: usize, right: bool, label: String }` and `SpanNote { first: usize, last: usize, label: String }`. External exhaustive matches on `SequenceEventKind` need two arms.
- Frontend: extend the `note` branch in `sequence.rs`; split the participant list with `syntax::tokens`.
- Layout: `layout/sequence.rs` widths reserve the note width on the chosen side of the lifeline (side notes) or across the span (SpanNote); all coordinates remain finite and inside checked bounds.
- Failing-first (`tests/sequence.rs` and `tests/layout.rs`): geometry `left_note_box_ends_before_its_lifeline` (box right edge <= lifeline x - 4); `right_note_starts_after_lifeline`; `span_note_covers_both_lifelines`; semantic `note_over_list_keeps_order`; `note_left_of_unknown_participant_is_unknown_identifier`.
- Docs: compatibility (remove "rich note placement" from the sequence deviation row); `docs/family-expansion.md`.
- Acceptance: `examples/diagrams/sequence*.svg` and existing `note over A` output byte-identical; new example `examples/diagrams/sequence-notes.puml`.

### 05 seq-participant-kinds: database, entity, control, boundary, queue, collections

- Status: done (`c7d70ae`, `feat: add sequence participant kinds`).

- Current: only `participant` and `actor` prefixes (`sequence.rs`); other keywords fall to `UnsupportedFeature`.
- In scope: `database|entity|control|boundary|queue|collections Name` and `... "Display" as Alias`, same identifier rules as `participant`.
- Out: `participant X order N`, `box ... end box` grouping, `participant X #color`, `$` variables.
- Model/API: add `pub kind: ParticipantKind` (`Plain`, `Actor`, `Database`, `Entity`, `Control`, `Boundary`, `Queue`, `Collections`) to `Participant`. `actor: bool` stays for compatibility and `kind` is set consistently with it. Struct-literal sites of `Participant` (tests and `src/layout/sequence.rs` if constructing) need the field. Exhaustive matches on `ParticipantKind`: header glyph drawing only.
- Frontend: prefix table in the participant loop.
- Layout: header glyph per kind from existing primitives (circle, line, cylinder path); header height unchanged; lifelines unchanged.
- Failing-first (`tests/sequence.rs`): semantic `database_declaration_sets_kind_and_alias`; geometry (`tests/svg.rs` or `tests/layout.rs`) `database_glyph_inside_header_box`; negative `participant_order_clause_is_unsupported`.
- Docs: compatibility sequence bullet.
- Acceptance: `actor` and `participant` output byte-identical.

### 06 seq-dividers-delay-ref: dividers, delays and `ref over`

- Status: done (`36599f2`, `feat: add sequence dividers, delays and ref over`).

- Current: `== x ==`, `...`, `...x...` and `ref over` fall to `UnsupportedFeature` (no arrow).
- In scope: `== text ==` (full-width divider with label); `...` and `...text...` (vertical gap, centered text when given); `ref over A[, B] : text` (box spanning the named participants, like SpanNote).
- Out: `|||` spacers and their numbers, `ref ... end ref` block form, `== text` without the closing `==` (`Syntax`).
- Model/API: new `SequenceEventKind::Divider(String)`, `Delay(String)`, `Ref { first: usize, last: usize, label: String }`. External exhaustive matches need three arms.
- Frontend: `sequence.rs` keyword checks before the message parser.
- Layout: divider line across all lifelines with label band; delay adds a fixed-height row; ref box padded around the span.
- Failing-first (`tests/sequence.rs`, `tests/layout.rs`): geometry `divider_line_spans_all_lifelines`; `delay_adds_vertical_gap_with_text`; `ref_box_covers_only_named_participants`; semantic `unbalanced_divider_is_syntax`.
- Docs: compatibility sequence bullet.
- Acceptance: existing sequence examples byte-identical.

### 07 skinparam-subset: ArrowColor and NodeBackgroundColor

- Status: done (`47a2897`, `feat: add skinparam ArrowColor and NodeBackgroundColor`).

- Current: `src/frontend/presentation.rs:72-85` accepts `defaultFontSize`, `defaultFontColor`, `backgroundColor`; all others are `UnsupportedFeature`.
- In scope: `skinparam ArrowColor <color>` sets `Presentation.line_color`; `skinparam NodeBackgroundColor <color>` sets `Presentation.node_fill`. Colors use the existing validator. Key match stays case-insensitive.
- Out: `BorderColor`, family-specific keys (`ClassBackgroundColor`, `SequenceArrowColor`), `monochrome`, `handwritten`, `defaultFontName`, `skinparam { }` blocks. Each stays `UnsupportedFeature`.
- Known limit (D5): this renderer uses one line color for arrows and node outlines, so `ArrowColor` also changes outlines; document it. C4 keeps fixed fills (documented).
- Model/API: no new fields (`Presentation` fields already exist). API: none.
- Frontend: two match arms in `presentation.rs`.
- Layout: none.
- Failing-first (`tests/presentation.rs`): `arrow_color_reaches_sequence_and_class_svg`; `node_background_reaches_class_and_state_svg` (fill attribute); `border_color_remains_unsupported`.
- Docs: compatibility "Shared presentation" bullet; `docs/family-expansion.md` shared presentation paragraph.
- Acceptance: unchanged examples byte-identical (the snapshot shows the change only where a file uses the new keys, which none does today).

### 08 stereotype-captions: class, object, component

- Status: done (`cae479d`, `feat: add stereotype captions for class, object and component`).

- Current: `class A <<x>>`, `object A <<x>>`, `component A <<x>>` fail in declaration parsing (`classes.rs`, `object.rs:94`, `component.rs:108`).
- In scope: exactly one trailing `<<name>>` after the alias and before any `{`; drawn as `«name»` centered above the name in the header. `interface` keeps its existing `«interface»` caption (`src/layout/graph.rs:15`); a stereotype is added below it.
- Out: several stereotypes, stereotypes on links, states or use cases, `#color` in stereotypes, `<<` inside member bodies (stays literal).
- Model/API: add `pub stereotype: Option<String>` to `ClassNode`, `ObjectNode`, `ComponentNode` (struct-literal impact: test fixtures and in-crate constructors). Default `None`.
- Frontend: strip a trailing `<<...>>` token before `syntax::declaration` / `display_declaration`.
- Layout: header height grows by one caption line only when a stereotype exists (`graph.rs` header heights, `object.rs:18`, `component.rs`).
- Failing-first: `tests/classes.rs` semantic `class_stereotype_is_stored`; `tests/objects.rs` `object_stereotype_is_stored`; `tests/components.rs` `component_stereotype_is_stored`; geometry `stereotype_caption_inside_header_above_name` (`tests/layout.rs`); `second_stereotype_is_unsupported`.
- Docs: compatibility Class, Object, Component bullets.
- Acceptance: all examples without stereotypes byte-identical.

### 09 class-kinds-and-dashed: abstract, enum, annotation, dotted association

- Status: partial. Abstract, enum and annotation declarations work when the block also has a `class` line. A block whose only declaration is `abstract class`, `enum` or `annotation` is dispatched to sequence and fails with `UnsupportedFeature` (`src/frontend/dispatch.rs`, `markers`). Remaining: add those keywords as class markers. (`e4a5060`, `feat: add class kinds and dotted association`)

- Current: `abstract class`, `enum`, `annotation` and `A .. B` fall to `UnsupportedFeature` (`classes.rs` relation table has no `..` undirected entry).
- In scope: `abstract class X [{...}]`, `enum X [{...}]` (members are literal lines), `annotation X [{...}]`; `A .. B` (undirected, dashed), with optional label and quoted cardinalities. `annotation` uses the stereotype field from slice 08 with value `annotation`; `enum` draws members only (D7).
- Out: `abstract` members (italic per member), generics `class X<T>`, `package`, `hide`/`show`, `..` with `o` or `*` decorations (`UnsupportedFeature`).
- Model/API: `ClassNode.kind: ClassKind` (`Class`, `AbstractClass`, `Enum`, `Annotation`; default `Class`; struct-literal impact). `RelationKind::DashedUndirected` (exhaustive matches in `src/layout/graph.rs`, the class SVG path and `tests/`).
- Frontend: `classes.rs` declaration prefixes and the relation table.
- Layout: abstract name in `FontStyle::Italic` (existing); enum and class share the box; dashed stroke via the existing dashed line primitive.
- Failing-first (`tests/classes.rs`): semantic `abstract_class_sets_kind`; `enum_declaration_keeps_members_in_order`; `dotted_association_is_undirected_and_dashed` (kind and SVG `stroke-dasharray`); negative `generic_class_is_unsupported`.
- Docs: compatibility Class bullet; `docs/family-expansion.md` class paragraph.
- Acceptance: `examples/diagrams/classes*.svg` byte-identical.

### 10 usecase-colon-actors-dashed: colon actors and dotted links

- Status: done (`c5efebb`, `feat: add use-case colon actors and dotted links`).

- Current: `:Name:` in a use-case block is classified as activity (`dispatch.rs` markers: any line starting with `:`), causing `AmbiguousFamily`; `A .. B` is missing from `usecase.rs:13`.
- In scope: `:Name:` (a line that starts and ends with `:`, no trailing `;`) is a use-case actor when the block has a use-case marker; otherwise it keeps its existing activity meaning. `A .. B` is an undirected dashed link with an optional label.
- Out: `:Name:` without the closing colon; `:text;` actions in use-case blocks (stays `AmbiguousFamily`); business actors `actor/`; `<<include>>`/`<<extend>>` semantics (labels stay literal).
- Model/API: no new node kind; add `UseCaseLinkKind::DashedUndirected` if no existing variant is undirected and dashed (check first; exhaustive matches in `src/layout/usecase.rs`).
- Frontend: dispatch gets a colon-actor marker that reuses the contextual `Actor` mechanism; `usecase.rs` gets the `..` arrow.
- Layout: none beyond the new link kind.
- Failing-first: `tests/usecase.rs` semantic `colon_actor_in_usecase_block_is_actor`; `colon_text_without_usecase_marker_stays_activity` (also in `tests/activity.rs`); `dotted_link_is_undirected_dashed`.
- Docs: compatibility use-case bullet; `docs/structural-expansion.md` use-case table.
- Acceptance: activity examples and `examples/diagrams/usecases.svg` byte-identical.

### 11 object-maps: map objects

- Status: done (`07047a7`, `feat: add object map tables with key => value rows`).

- Current: `map X {` is not recognized; the block parses as a sequence and fails (`dispatch.rs`).
- In scope: `map Id {` and `map "Name" as Id {` with `key => value` rows (literal text, blank lines kept), closed by `}`; `map Id {}` empty. Links to maps use the existing object link rules.
- Out: nested maps, `*` headers, table rows without `=>`, colors and stereotypes (`UnsupportedFeature`, like objects).
- Model/API: `ObjectNode.kind: ObjectNodeKind` (`Object`, `Map`; default `Object`) and `ObjectNode.entries: Vec<MapEntry>` with `MapEntry { key, value, span, context }`. Struct-literal impact on `ObjectNode`; new public types.
- Frontend: `object.rs` body handling for `map`; `dispatch.rs` marker for `map` (object family, so conflicts reuse `AmbiguousFamily`).
- Layout: `layout/object.rs` draws a two-column table (key left, value right, divider line), header underline as for objects.
- Failing-first: `tests/objects.rs` semantic `map_entries_keep_order_and_split_on_arrow`; geometry `map_value_column_right_of_key_column`; negative `map_inside_class_block_is_ambiguous`.
- Docs: `docs/structural-expansion.md` object table; compatibility Objects bullet.
- Acceptance: `examples/diagrams/objects.svg` byte-identical.

### 12 state-pseudostates: choice, fork, join, end (flat)

- Status: done (`9cdbf08`, `feat: add state choice, fork, join and end pseudostates`).

- Current: `state X <<choice>>` and the other stereotypes are `UnsupportedFeature` (`state.rs` declare, stereotype check).
- In scope: `state Id <<choice>>` (diamond), `<<fork>>` and `<<join>>` (horizontal bar, 80 x 8), `<<end>>` (same ring as `[*]` final, not a second final). Transitions attach as for simple states.
- Out: `<<entry>>`, `<<exit>>`, `<<sdlreceive>>`, `<<sdlsend>>`, `<<history>>`, `[H]`, `[H*]`, descriptions on pseudostates (`UnsupportedFeature`). Fork and join degrees are not validated; the docs state this explicitly.
- Model/API: `StateNodeKind::{Choice, Fork, Join, End}`; exhaustive matches in `src/layout/state.rs`, `state::validate` and any adapter match. Document.
- Frontend: `declare` accepts a trailing `<<kind>>` token for these four names only.
- Layout: diamond sized like activity decisions (`layout/activity.rs`); bars reuse the rectangle primitive; end reuses the final ring.
- Failing-first (`tests/state.rs`): geometry `choice_transitions_end_on_diamond_boundary`; `fork_bar_is_horizontal`; semantic `choice_node_kind_and_transitions`; negative `entry_stereotype_is_unsupported`.
- Docs: compatibility State bullet; `docs/graph-families.md` state table.
- Acceptance: `examples/diagrams/state.svg` byte-identical.

### 13 activity-branch-terminators: branch labels, elseif, detach, kill, end

- Status: done (`1dd0465`, `feat: add activity branch labels, elseif, detach, kill and end`).

- Current: `if (c) then` (no branch label), `elseif`, `detach`, `kill`, `end` are `UnsupportedFeature` (`activity.rs` catch-all; `condition()` needs `) then (`).
- In scope: `if (c) then` (empty branch label); `elseif (c) then [(label)]`, lowered to a decision inside the previous decision's else branch (one `endif` merge; chains are iterative); `detach` ends the path without a node; `kill` and `end` draw the existing stop node (D15).
- Out: `elseif` after `else` (`Syntax`), `or`/`and` conditions (literal text only inside the diamond), `else` without an open `if` (stays `Syntax`).
- Model/API: no new variants; no public change.
- Frontend: `activity.rs` (condition parsing, else-chain frame, path removal for `detach`).
- Layout: none; uses existing decision and stop nodes.
- Failing-first (`tests/activity.rs`): semantic `elseif_chain_has_one_merge_and_branch_labels`; `detach_ends_path_without_stop_node` (validate passes when another stop exists); `kill_and_end_draw_stop_nodes`; negative `elseif_after_else_is_syntax`.
- Docs: `docs/family-expansion.md` activity section; compatibility activity bullet.
- Acceptance: `examples/diagrams/activity.svg` byte-identical.

### 14 mindmap-sides: left and right sides

- Status: done (`44d1b62`, `feat: add mind map left and right sides`).

- Current: `+`/`-` markers are `UnsupportedFeature` (`mindmap.rs`, depth 0); `src/layout/tree.rs` places all children to the right.
- In scope: `*` root and `**` children keep the current meaning and place to the right by default. `+`/`++` mark right-side nodes and `-`/`--` mark left-side nodes (D12). A descendant inherits the side of its depth-1 ancestor. Marker kind is fixed for a whole tree: mixing `*` depth markers with `+`/`-` in one tree is `Syntax`.
- Out: multiple roots, side changes below depth 1, mixed markers (see above), Markdown, icons.
- Model/API: `TreeNode.side: TreeSide` (`Root`, `Right`, `Left`); struct-literal impact on `TreeNode`.
- Frontend: `mindmap.rs` marker parsing (repeated char gives depth).
- Layout: `layout/tree.rs` mirrors the left-side subtrees (iterative, same budget); the root stays centered on its right and left extents.
- Failing-first (`tests/mindmap.rs`): geometry `left_side_children_have_smaller_x_than_root`; `right_side_children_have_larger_x`; `sides_do_not_overlap_within_a_side`; semantic `side_inherits_from_depth_one_ancestor`; `deep_left_tree_is_iterative` (1,000 depth, existing style).
- Docs: `docs/family-expansion.md` mind map section; compatibility mind map bullet.
- Acceptance: `examples/diagrams/mindmap.svg` byte-identical.

### 15 mindmap-unboxed-and-fill: unboxed nodes and fill colors

- Status: done (`f5bc3c1`, `feat: add mind map unboxed and filled nodes`).

- Current: `**_ label` and `**[` styles are `UnsupportedFeature` (`mindmap.rs`).
- In scope: `_` unboxed node (text only, no rectangle); `[#color]` fill validated by the existing color grammar. `_` and `[#color]` on one node is `Syntax`.
- Out: `<<stereotype>>`, `[#color,dashed]` and other style keys, borders, icons, multi-line node text.
- Model/API: `TreeNode.style: TreeNodeStyle` (`Boxed`, `Unboxed`, `Filled(String)`); struct-literal impact on `TreeNode` (shared with slice 14, so run after it).
- Frontend: `mindmap.rs`.
- Layout: unboxed nodes skip the rectangle and keep measured text size; fill replaces the family fill.
- Failing-first: `tests/mindmap.rs` geometry `unboxed_node_emits_no_rectangle`; semantic `fill_color_is_validated` (invalid color gives the existing presentation error code); negative `unboxed_and_filled_is_syntax`.
- Docs: compatibility mind map bullet.
- Acceptance: existing mind map examples byte-identical.

### 16 c4-captions-and-relation-descr: captions and positional description

- Status: done (`a3d6e5a`, `feat: add C4 person/system captions and relation description`).

- Current: Person and System captions are not drawn (`docs/c4.md`, probe `c4-probe-stereotype`); a fifth positional argument to `Rel` is outside the signature (`src/frontend/c4.rs` `RELATION`, supported = 4).
- In scope: `«person»` caption on `Person` and `Person_Ext`; `«system»` caption on `System`, `System_Ext`, `SystemDb`, `SystemQueue` and `_Ext` variants (match the Java probe labels; if the Java reference is not available, follow `docs/c4.md`, and mark it unverified); positional `descr` as the fifth argument of `Rel`, `Rel_*` and `BiRel_*`, drawn as a second relation-label line.
- Out: `$descr` keyword on relations and boundaries (remains `UnsupportedFeature`, as documented), `$sprite`, `$tags`, `$link`, deployment, dynamic and sequence libraries.
- Model/API: `C4Relation.description: Option<String>` (struct-literal impact in `src/frontend/c4.rs` and tests).
- Frontend: `RELATION` signature supported count to 5; keep `$descr` rejection.
- Layout: element header gains a caption line for Person/System; relation label band grows only when a description exists. Output of every C4 example changes; no other family changes.
- Failing-first (`tests/c4.rs`): semantic `relation_description_is_stored`; `dollar_descr_on_rel_is_unsupported`; geometry `relation_description_inside_label_band`; caption presence test restricted to the caption text in `<text>` nodes plus geometry inside the element.
- Docs: `docs/c4.md` tables and "Stereotype captions" / probe sections (update the probe status, do not delete the probe record).
- Acceptance: all non-C4 examples byte-identical; C4 examples changed only in the new caption/description lines (recorded in the slice report).

### 17 activity-repeat: repeat loops

- Status: done (`d3467f7`, `feat: add activity repeat loops`).

- Current: `repeat` is `UnsupportedFeature`.
- In scope: `repeat ... repeat while (c)`, `repeat ... repeat while (c) is (label)`; the back edge returns to the loop entry node; exit uses the existing empty-label convention.
- Out: `backward :action;`, `repeat while (c) not (label)` (`UnsupportedFeature`), `repeat` without a closing `repeat while` (`Syntax`).
- Model/API: reuses Decision and Merge nodes; no public change.
- Frontend: `activity.rs` new frame (entry merge node + decision at close).
- Layout: back edge uses the existing loop lane logic.
- Failing-first (`tests/activity.rs`): semantic `repeat_back_edge_targets_entry_node`; `unclosed_repeat_is_syntax`; geometry `repeat_back_edge_avoids_nodes` (reuse the activity geometry helper).
- Docs: `docs/family-expansion.md` activity section; compatibility.
- Acceptance: `examples/diagrams/activity.svg` byte-identical; new example `examples/diagrams/activity-repeat.puml`.

### 18 activity-notes: notes attached to the previous action

- Status: done (`c6b88c4`, `feat: add activity notes attached to actions and decisions`).

- Current: `note` is `UnsupportedFeature` in activity.
- In scope: `note left: text` / `note right: text` and `note left` ... `end note` block form, attached to the most recent action or decision; drawn as a note box beside that node with a dashed connector.
- Out: `floating note`, notes on edges or swimlanes, `note top/bottom`, colors.
- Model/API: new `Kind::Note { side: NoteSide }` nodes excluded from control flow, plus `attached_to: usize`. Exhaustive matches in `src/layout/activity.rs` and `activity::validate`.
- Frontend: `activity.rs`; a note before any node is `Syntax`.
- Layout: note box placed beside its target in the same row; row width grows to fit; routes must not cross the box (checked).
- Failing-first: `tests/activity.rs` semantic `note_attaches_to_previous_action`; negative `note_before_any_node_is_syntax`; geometry `note_box_clear_of_nodes_and_routes`.
- Docs: compatibility activity bullet; family-expansion activity section.
- Acceptance: existing activity examples byte-identical.

### 19 graph-direction: left to right

- Status: done (`4a72cb8`, `feat: add left to right direction for graph families`).

- Current: no direction syntax in any graph family (`docs/graph-families.md` remaining gaps).
- In scope: `left to right direction` and `top to bottom direction` (default), at most one per block, in class, state, component, object and use-case blocks. Ranks run along x.
- Out: `right to left direction`, `bottom to top direction` (`UnsupportedFeature`); per-edge hints such as `-left->` (`UnsupportedFeature`, as today).
- Model/API: `pub direction: GraphDirection` (`TopToBottom`, `LeftToRight`) on `ClassDiagram`, `StateDiagram`, `ComponentDiagram`, `ObjectDiagram`, `UseCaseDiagram`; default `TopToBottom`. Struct-literal impact on those five structs.
- Frontend: one shared helper in `src/frontend/syntax.rs` used by the five parsers.
- Layout: `graph_core` lays out in the transposed space (swap node width/height, transpose ports) and maps points and rectangles back; text is measured in the final orientation.
- Failing-first: geometry `left_to_right_targets_have_larger_x` (class, state, component, object, use case); semantic `direction_sets_model_field`; `second_direction_statement_is_syntax`; unsupported directions stay `UnsupportedFeature`.
- Docs: compatibility shared-layout rows; `docs/graph-families.md`.
- Acceptance: all examples without the statement byte-identical.

### 20 graph-notes: notes on named nodes

- Status: done (`d12807e`, `feat: add notes on named nodes for graph families`).

- Current: no notes in class, object, state, component or use-case blocks (`UnsupportedFeature` via the fallthrough).
- In scope: `note left|right|top|bottom of Id : text` and the block form closed by `end note`, for declared or implicit nodes of the five graph families.
- Out: notes on links, floating notes, `note "x" as N`, colors, `hnote`/`rnote`.
- Model/API: `pub notes: Vec<GraphNote>` with `GraphNote { target: usize, side: NoteSide, text: String, span, context }` on the five diagram structs (default empty; struct-literal impact).
- Frontend: statement branch in each family plus literal-scope check (note bodies stay literal).
- Layout (D8): each note is an extra measured node in `graph_core` with a dashed attachment edge, placed in a gap row next to its target; it is not drawn beside the node. Charge one budget unit per note.
- Failing-first: geometry `note_box_clear_of_all_nodes_and_routes` (per family); semantic `note_targets_declared_node`; `note_on_unknown_alias_is_unknown_identifier`.
- Docs: compatibility deviation table (graph families); family docs.
- Acceptance: examples without notes byte-identical.

### 21 component-interfaces: interfaces and lollipops

- Status: done (`33a6b5a`, `feat: add interfaces and lollipops to component diagrams`).

- Current: `interface X` in component blocks is `UnsupportedFeature` (`component.rs:171`); `()` is not parsed.
- In scope: `interface Id`, `interface "Name" as Id`, `() "Name" as Id`, `() Id`; drawn as a small circle (diameter 24) with the label; links use the existing component operators (`--`, `..`, `-->`, `<--`, `..>`, `<..`). Interfaces count in the element budget.
- Out: interface bodies, ports `[` `]` `#`, socket notation `-(` `)-`, lollipops inside links such as `--()` (`UnsupportedFeature`).
- Model/API: `ComponentNode.kind: ComponentNodeKind` (`Component`, `Interface`; default `Component`; struct-literal impact).
- Frontend: `dispatch.rs` marks `interface` in component blocks as a component marker (it was a class marker); `component.rs` accepts the declarations.
- Layout: circle shape with the attachment policy `Cardinal`, so routes meet the circle at its boundary.
- Failing-first: `tests/components.rs` semantic `interface_declaration_is_interface_kind`; `interface_in_class_block_is_still_class`; geometry `lollipop_route_ends_on_circle_boundary`.
- Docs: compatibility component bullet; `docs/graph-families.md` component table.
- Acceptance: `examples/diagrams/components.svg` byte-identical.

### 22 sequence-create-destroy: lifelines

- Status: done (`176772c`, `feat: add sequence create and destroy lifelines`).

- Current: `create` and `destroy` are `UnsupportedFeature` (`sequence.rs`).
- In scope: `create X` (header drawn at the creation event's y; lifeline starts there); `destroy X` (lifeline ends at that event with an X mark). A message to a participant before its `create` is `Syntax`; any event after `destroy` is `Syntax`; a second `create` is `Syntax`.
- Out: `create` combined with `participant` kinds beyond slice 05 defaults is allowed; parallel `&` messages.
- Model/API: `SequenceEventKind::Create(usize)`, `Destroy(usize)`; external exhaustive matches need two arms.
- Frontend: lifecycle checks in `validate` (iterative over events).
- Layout: `layout/sequence.rs` computes per-participant start and end y from the lifecycle events.
- Failing-first (`tests/sequence.rs`, `tests/layout.rs`): geometry `created_header_top_is_creation_event_y`; `destroyed_lifeline_ends_at_destroy_event`; semantic `use_before_create_is_syntax`, `event_after_destroy_is_syntax`.
- Docs: compatibility sequence bullet; `docs/family-expansion.md`.
- Acceptance: sequence examples without lifecycle events byte-identical.

### 23 class-packages: packages and namespaces (compound container)

- Status: done (`33f1bb8`, `feat: add class packages and namespaces`).

- Current: `package` and `namespace` are `UnsupportedFeature` (`classes.rs`). `layout::graph_groups::layout_grouped` is available (C4 only today).
- In scope: `package Name {` / `namespace Name {` ... `}` and `package "Display" as Alias {`, nested up to the existing group depth budget; classes declared inside belong to the innermost package; relations cross package frames.
- Out: package-level relations (`UnsupportedFeature`), `together {`, colors and stereotypes on packages, notes inside packages (`UnsupportedFeature`, until slice 20 adds notes).
- Model/API: `ClassNode.package: Option<usize>`; `ClassDiagram.packages: Vec<ClassPackage>` with `ClassPackage { alias, label, parent, span, context }`. Struct-literal impact on `ClassNode` and `ClassDiagram`.
- Frontend: `classes.rs` keeps a block stack; `}` closes a body or a package by the stack top.
- Layout: map classes and packages to `GroupSpec` and call `layout_grouped`; the no-package path must keep the existing `graph_core` call so existing class output stays byte-identical.
- Failing-first (`tests/classes.rs`, `tests/layout.rs`): geometry `packaged_class_inside_package_frame_with_padding`; `sibling_packages_are_disjoint`; semantic `class_records_innermost_package`; negative `package_relation_is_unsupported`.
- Docs: compatibility class bullet; `docs/structural-expansion.md`.
- Acceptance: `examples/diagrams/classes*.svg` and `class-routing.svg` byte-identical.

### 24 usecase-and-component-packages: system boundaries and packages

- Status: done (`2fb0cdc`, `feat: add use-case boundaries and component packages`).

- Current: `rectangle` in use-case blocks and `package` in component blocks are `UnsupportedFeature`.
- In scope: use case `rectangle Name {` / `rectangle "Name" as Id {` as a system boundary containing use cases; component `package Name {` containing components and interfaces. Relations cross boundaries. Same grouping engine as slice 23.
- Out: actors inside a boundary (`UnsupportedFeature`; actors stay outside), `node`, `folder`, `frame`, `cloud`, `database` containers, `rectangle` outside use-case blocks.
- Model/API: `UseCaseDiagram.boundaries` and `ComponentDiagram.packages` with their node index fields (struct-literal impact).
- Frontend: block-stack handling in `usecase.rs` and `component.rs`.
- Layout: `layout_grouped` for both families; ungrouped diagrams keep their current path.
- Failing-first: geometry `usecase_inside_system_boundary_frame`, `component_inside_package_frame`; semantic `actor_inside_boundary_is_unsupported`, `nested_boundary_is_unsupported`.
- Docs: compatibility use-case and component bullets.
- Acceptance: `usecases.svg`, `components.svg` byte-identical.

### 25 state-composites-one-level: composite states

- Status: done (`57b0cd5`, `feat: add one-level composite states`).

- Current: `state X {` is `UnsupportedFeature` (`state.rs` declare, brace check).
- In scope: `state Id {` ... `}` containing simple states and transitions among its children; transitions may cross the composite border; composite sized from its children through `layout_grouped`; pseudostates inside a composite are `UnsupportedFeature` in this slice.
- Out: regions (`--`), nested composites (slice 26), `[*]`/`[H]` inside composites, stereotypes or colors on composites, descriptions on composites.
- Model/API: `StateDiagram.composites: Vec<StateComposite>` and `StateNode.composite: Option<usize>` (struct-literal impact).
- Frontend: `state.rs` block stack; `}` is valid only when a composite is open.
- Layout: flat state diagrams keep the current path (byte-identical).
- Failing-first (`tests/state.rs`): geometry `child_states_inside_composite_frame`, `outer_transition_enters_composite_border`; semantic `composite_children_are_indexed`; negative `regions_remain_unsupported`, `pseudostate_in_composite_is_unsupported`.
- Docs: compatibility state bullet; `docs/graph-families.md` state table.
- Acceptance: `state.svg` byte-identical.

### 26 state-composite-nesting-pseudostates: nesting and per-composite pseudostates

- Status: done (`5e45cb6`, `feat: add nested composite states and per-composite pseudostates`).

- Current: depth 1 only (slice 25 rule).
- In scope: nested composites to depth 16 (budget and iterative traversal); `[*]` inside a composite is that composite's initial or final node, with the same validation as the block-level rule, once per composite; transitions may cross any number of borders.
- Out: history `[H]`, `[H*]`, regions, composite stereotypes.
- Model/API: `StateComposite.parent: Option<usize>` (struct-literal impact); pseudostate indices per composite via existing `StateNodeKind`.
- Frontend: depth check and per-composite pseudostate validation (`state::validate`).
- Layout: nested `layout_grouped` frames; a 1,000-deep composite test must stay iterative.
- Failing-first: geometry `nested_composite_strictly_inside_parent`; semantic `second_initial_in_composite_is_syntax`; `history_remains_unsupported`; resource `deep_composites_are_bounded`.
- Docs: compatibility state bullet; `docs/graph-families.md`.
- Acceptance: slice 25 fixtures unchanged.

### 27 activity-fork: parallel branches

- Status: done (`63cedd1`, `feat: add activity fork, fork again and end fork`).

- Current: `fork`, `fork again`, `end fork` are `UnsupportedFeature`.
- In scope: `fork` ... (`fork again` ...)* `end fork`, at least two branches; each branch ends with a non-empty frontier that joins at the bar; `fork` nests inside `if`/`while` (existing depth budget).
- Out: `split`, `split again`, `end split`, a stop inside a branch (`Syntax`), a single-branch fork (`Syntax`), `end merge`.
- Model/API: `Kind::Fork` and `Kind::Join` (exhaustive matches in `src/layout/activity.rs` and `activity::validate`).
- Frontend: `activity.rs` new frame with branch frontiers.
- Layout: bar spans its branch columns; branches are placed side by side with the existing column packing; joins route to the bar.
- Failing-first: `tests/activity.rs` semantic `fork_creates_one_edge_per_branch_and_one_join`; `single_branch_fork_is_syntax`; geometry `fork_bar_spans_branch_columns`, `branches_do_not_overlap`; negative `split_remains_unsupported`.
- Docs: compatibility activity bullet; `docs/family-expansion.md`.
- Acceptance: existing activity examples byte-identical; new example `examples/diagrams/activity-fork.puml`.

### 28 activity-swimlanes-model-layout: lanes and columns

- Status: done (`9cdd5e3`, `feat: add activity swimlane model and column layout`).

- Current: `|Lane|` is `UnsupportedFeature`.
- In scope: `|Name|` declares or selects a lane (lanes ordered by first appearance); actions, decisions and pseudostates after it belong to that lane; each lane is a column with a header; nodes are centered in their lane.
- Out: lane colors (`|#red|`), `end lane`, lane-spanning actions, lanes inside fork branches (`UnsupportedFeature`).
- Model/API: `Activity.lanes: Vec<String>`; `ActivityNode.lane: Option<usize>` (struct-literal impact).
- Frontend: lane statement in `activity.rs`; nodes created while a lane is active get it.
- Layout: column layout in `layout/activity.rs`; no-lane diagrams keep the current path (byte-identical).
- Failing-first: `tests/activity.rs` semantic `lane_assignment_follows_source_order`; geometry `actions_centered_in_their_lane_column`, `lane_headers_in_declaration_order`.
- Docs: compatibility activity bullet ("swimlanes" leaves the missing list in part).
- Acceptance: all non-lane activity examples byte-identical.

### 29 activity-swimlanes-routing: cross-lane edges and loops

- Status: done (`00cdc16`, `feat: route activity swimlane edges and loops per lane`).

- Current: none (depends on 28).
- In scope: edges between lanes route through the gaps without entering nodes; while, repeat and if loops inside lanes keep their back edges; labels stay outside node envelopes.
- Out: edges that cross lanes at a fork bar (`Syntax` if the fork branch is in another lane).
- Model/API: none beyond slice 28.
- Layout: extend the activity route code (existing lanes and gap logic); no new layout engine.
- Failing-first: geometry `cross_lane_edges_avoid_nodes`, `loop_back_edge_stays_in_lane_region`, `cross_lane_label_clear_of_nodes`.
- Docs: `docs/family-expansion.md`; compatibility.
- Acceptance: all pre-lane examples byte-identical; the lane example rasterization inspected and recorded.

## Deferred (explicitly not in this plan)

- WBS (`@startwbs`): separate family and layout engine; keep `UnsupportedFeature` (D13).
- Sequence `&` parallel messages, `box` participant grouping, `group` with `else` beyond slice 03, sequence `autonumber stop/resume`.
- State regions (`--`), history (`[H]`, `[H*]`), `<<entry>>`/`<<exit>>`/`<<sdlreceive>>` (remain `UnsupportedFeature`).
- Creole and rich text, sprites, math, images, links, subdiagrams; the preprocessor interpreter (variables, procedures, conditionals, loops); standard library execution.
- C4 deployment, dynamic and sequence libraries, C4 tags and style procedures, `$sprite`, `$link`, `LAYOUT_LEFT_RIGHT`, direction hints affecting placement (`Rel_U`, `Rel_Right`, ...): placement is Java-dependent and needs its own design.
- Class generics and member visibility icons; object inheritance, diamonds and implicit objects; use-case business variants; component `node`, `folder`, `frame`, `cloud`, `database` shapes and ports.
- Activity `partition`, `group`, legacy `(*)` grammar, action colors and stereotypes, `backward`.
- Mind map Markdown, icons, multi-line node text.
- Skinparam cascade beyond slice 07; `skinparam` blocks; themes.

## Default decisions (resolved here, not open)

- D1: `->>` and `-->>` are accepted with the same semantics and the standard arrowhead; the visual difference from PlantUML's open head is a documented deviation.
- D2: `return` draws a reply only; it never deactivates (no implicit `autoactivate`).
- D3: `note over A, B` spans from the first to the last named participant, in source order of the endpoints.
- D4: New participant glyphs are simplified shapes drawn from existing primitives; no pixel parity is claimed.
- D5: `ArrowColor` also colors node outlines because the renderer has one line color; documented.
- D6: One stereotype per declaration; more than one is `UnsupportedFeature`.
- D7: `enum` members are literal text with no circled-E icon; `abstract class` uses an italic name.
- D8: Graph-family notes are extra nodes with a dashed connector, placed in a gap row next to the target, not beside it. Side placement needs a same-row constraint that `graph_core` does not have.
- D9: Direction affects only ranking and routing orientation; `left to right direction` transposes geometry, and right-to-left and bottom-to-top are unsupported.
- D10: `elseif` is lowered to a nested decision in the else branch (structure, not a new node kind).
- D11: `detach` ends a path without a node; the other paths keep the existing terminal-stop rule.
- D12: Mind-map side markers follow `+`/`-` for right/left and inherit from depth 1. Reference check: if the Java reference (when the caller supplies it) disagrees, the reference wins and this default is updated before implementation.
- D13: WBS is not a completion of a supported family; it is excluded from this plan and needs its own plan.
- D14: Java reference checks are optional evidence, never gates; they require a caller-supplied JAR and are not bundled.
- D15: `kill` and `end` draw the existing stop node. Upstream draws `end` with a different shape; that visual difference is documented.
- D16: Byte-identity baseline is the slice-01 manifest from the pre-slice HEAD; a slice may change only the files it names.
- D17: Stereotype and C4 captions use the existing `«...»` text convention already used for `«interface»`.
- D18: Slices 23-26 reuse `layout_grouped` unchanged; if a slice needs a change in `graph_groups.rs`, that change is limited to parameters and is covered by the C4 tests.

## Ordering rationale

Slices 02-16 mostly touch one family's parser and model, with no new layout engine (sequence notes and dividers and the stereotype caption change only header/row geometry; slices 07 and 08 are shared but small). Slices 17-22 add one shared or family layout feature each. Slices 23-26 reuse the existing compound engine, which is proven on C4. Slices 27-29 are the heavy activity layouts and come last because they change the activity layout path that every activity example depends on. Slices 19 precedes 20 because note placement depends on final orientation. Slice 14 precedes 15 because both extend `TreeNode`.
