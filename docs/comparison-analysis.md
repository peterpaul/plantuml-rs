# Comparison analysis: plantuml-rs and PlantUML renders

Status: analysis and proposal. Nothing here is implemented. It answers one question: how do PlantUML's renders of our 24 examples differ from ours, and what would a user notice? Supported syntax stays in [compatibility](compatibility.md). Existing layout metrics and ratchets are in [layout quality](layout-quality.md).

## 1. Method

- **Inputs.** The 24 pairs listed in [the comparison page](../examples/comparison/comparison.md): our committed `examples/diagrams/<name>.svg` and the PlantUML render `examples/comparison/plantuml/<name>.svg` (PlantUML 1.2026.10, `-tsvg`), both made from `examples/diagrams/<name>.puml`. All were inspected at source revision `6014d26` with a clean tree.
- **Viewing.** Both SVGs of each pair were rasterized with `rsvg-convert -b white` and placed side by side at 1x into scratch PNGs, then inspected by eye. Nothing was viewed in a browser. The PlantUML C4 legend could be an `rsvg-convert` artefact (see 2e).
- **Measurements taken.** Canvas width and height come from each root `<svg>`. Element sizes and offsets come from `rect`, `polygon`, `ellipse`, `text` and `line` coordinates, read with `grep` on these files: classes-extended, activity, activity-repeat, sequence. Font sizes, colors, stroke widths and dash patterns come from attribute counts over all 48 files. Curve counts for PlantUML come from `<path d=...C...>` in `class="link"` groups. Our crossings and bends come from `cargo test --release --test layout_quality quality_report` at `6014d26`.
- **Reference probes.** The local `plantuml.jar` (PlantUML 1.2026.10 / a00edda, SHA-256 `142e5069…c2739d4`, OpenJDK 27.0.1.1) ran three two-class probes: `Parent <|-- Child`, `Child --|> Parent` and `A -> B`. The same probes ran through our release CLI built at `6014d26`. The jar is a development reference only.
- **Limits.** This is visual inspection plus the numbers above, not a pixel diff. Our bend and crossing metrics work on scene geometry, so they cannot be computed for PlantUML output. PlantUML draws Bézier splines, so its routes have no corners to count. No user study was done. "User would notice" is a judgement made by looking at the images.

### Headline numbers (canvas, SVG units)

| Example | Ours W x H | PlantUML W x H | Area ratio | Ours aspect | PlantUML aspect |
| --- | --- | --- | ---: | ---: | ---: |
| activity | 470 x 836 | 273 x 401 | 3.59 | 1.78 | 1.47 |
| activity-fork | 588 x 690 | 382 x 347 | 3.06 | 1.17 | 0.91 |
| activity-notes | 571 x 777 | 431 x 365 | 2.82 | 1.36 | 0.85 |
| activity-repeat | 492 x 878 | 273 x 393 | 4.02 | 1.79 | 1.44 |
| activity-swimlanes | 356 x 668 | 239 x 341 | 2.91 | 1.88 | 1.43 |
| c4-component | 1251 x 945 | 825 x 770 | 1.86 | 0.76 | 0.93 |
| c4-container | 1164 x 1384 | 893 x 1189 | 1.52 | 1.19 | 1.33 |
| c4-context | 1287 x 834 | 750 x 783 | 1.83 | 0.65 | 1.04 |
| class-packages | 523 x 528 | 310 x 404 | 2.20 | 1.01 | 1.30 |
| class-routing | 259 x 1000 | 244 x 601 | 1.77 | 3.86 | 2.46 |
| classes | 349 x 389 | 163 x 364 | 2.29 | 1.11 | 2.23 |
| classes-extended | 174 x 512 | 142 x 349 | 1.80 | 2.94 | 2.46 |
| component-packages | 478 x 640 | 236 x 498 | 2.61 | 1.34 | 2.11 |
| components | 375 x 508 | 272 x 411 | 1.71 | 1.35 | 1.51 |
| cyclic-classes | 234 x 663 | 254 x 419 | 1.46 | 2.84 | 1.65 |
| endpoint-labels | 436 x 551 | 312 x 215 | 3.58 | 1.26 | 0.69 |
| mindmap | 614 x 385 | 553 x 350 | 1.22 | 0.63 | 0.63 |
| objects | 251 x 654 | 250 x 337 | 1.95 | 2.61 | 1.35 |
| sequence | 463 x 688 | 308 x 436 | 2.37 | 1.49 | 1.42 |
| sequence-extended | 451 x 654 | 285 x 435 | 2.38 | 1.45 | 1.53 |
| sequence-notes | 686 x 543 | 501 x 373 | 1.99 | 0.79 | 0.74 |
| state | 272 x 649 | 272 x 404 | 1.61 | 2.39 | 1.49 |
| usecase-boundary | 656 x 492 | 423 x 341 | 2.24 | 0.75 | 0.81 |
| usecases | 377 x 752 | 262 x 509 | 2.12 | 2.00 | 1.94 |

Our canvases have a median of 2.16x PlantUML's area: 1.46x the width and 1.49x the height. The range is 1.22x (mindmap) to 4.02x (activity-repeat). Ours is never smaller in area. At the same zoom, this is the first thing a user sees.

## 2. Difference categories

### (a) Arrows and lines

- **Routing style.** Ours is orthogonal, a deliberate decision in [layout quality](layout-quality.md#decisions). PlantUML draws every graph-family edge as a cubic Bézier: 7 of 7 links in state, 10 of 10 in class-routing, 7 of 7 in c4-context and 7 of 7 in usecases. Our bend counts on the same examples are 15 (state), 29 (class-routing), 14 (c4-context), 27 (usecases) and 65 (c4-component). The count itself is not what users see. They see long rectangular detours where PlantUML draws one short curve: `reset` in state, `ships to` in objects, `places` and `settles` in cyclic-classes, and `Sends e-mails to` in c4-context.
- **Self loops.** PlantUML draws a small curved loop of about 20 units on the node's right side with the label beside it (`progress` in state, `revise` in objects, `self check` in class-routing). Ours draws a rectangular loop with the label below it, so the loop is several times larger (`poll` in components, `retry` in usecases).
- **Activity joins and forks.** In PlantUML, branches enter the merge diamond from its left and right corners, and each fork-bar arrow drops straight onto its branch. Ours collects the branches on a horizontal bar, then draws one stem into a 16 x 16 diamond (activity, activity-repeat, activity-notes). Our fork output splits from one trunk (activity-fork). A loop back edge leaves our decision from the bottom corner, while PlantUML leaves from the side corner (activity-repeat `retry`).
- **Side connections (done).** Decisions now leave from their left and right corners at mid-height and drop into each branch, and two-input merges take their inputs at their corners, as PlantUML does. Branches start about 20 units below the decision's middle instead of one row gap below its base. Canvases: activity 707.5 to 597.5 high, activity-repeat 749.5 to 639.5, activity-notes 697.5 to 581.7. Swimlane diagrams keep bottom ports (a horizontal run could cross a lane); fork bars are unchanged.
- **Spine jogs.** In activity-notes, a note pushes our main flow sideways. We get two jogs (start to `Validate cart`, `Validate cart` to the decision). PlantUML keeps a straight spine and puts the note beside it.
- **Arrowheads.** Ours is a closed triangle, 9 units wide and 9 deep. PlantUML uses a four-point notched head, about 8 wide and 10 deep, in both graph and sequence diagrams. PlantUML's back-edge arrow in activity sits halfway along the vertical segment. Ours sits at the target.
- **Dash patterns and strokes.** We use one dash `6 4` (40 uses) and one stroke width, 1.3. PlantUML uses `7,7` for class/graph dashes (16 uses), `5,5` for lifelines (9) and `2,2` for sequence replies (8). Its stroke is 1.0 on edges (389), 0.5 on node borders (232) and 1.5 on fragment frames (24). Next to PlantUML, our lines look heavier. **Status (finding 4).** Route polylines are now 1.0 and node boxes 0.5 (`src/adapters/svg.rs`), the PlantUML 1.2026.10 values. Fragment frames (1.5) and dash patterns are unchanged. Curved routes stay out of scope: the user chose orthogonal routes, so no spline work is planned for this finding.
- **Ports.** PlantUML attaches curves anywhere on the node outline. Ours attaches at ports on the top or bottom border, so parallel edges come out as tight bundles of vertical lanes (class-routing `first`/`second`, `bypass`/`load`).

### (b) Shapes

- **Activity decision.** Status: size and shape matched (S4 decision slice, [layout quality](layout-quality.md#activity-decision-hexagons-s4)). Ours was a rhombus with the text inside: `Valid request?` measured 227.0 x 71.3. PlantUML 1.2026.10 draws a hexagon: its top edge is the label width, its side corners sit 12 units in, and it is 24 high. At a 14 px activity font the jar gives 113.503 x 24.000 for `Valid request?`. Ours is now 113.50 x 24.00. The old `76.0 x 24.0` figure is the same rule at the jar's default 11 px font for `Accepted?`. The `yes`/`no` labels still sit below the decision, not at its side corners; moving them is not done.
- **Activity actions.** Ours: 43.6 high, `rx` 10, font 14. PlantUML: 33.8 high, `rx` 12.5, font 12. Start dot radius: ours 7, PlantUML 10. End: ours 12/7, PlantUML 11/6.
- **Class boxes.** PlantUML puts a circled kind glyph before the name: `C` green, `I` purple, also `E` and `A`. It centers the name, shows the interface name in italics, and always draws separate field and method compartments, even empty ones. It also replaces `+` and `-` prefixes with visibility icons (`+id` becomes a green circle and `id`). Ours left-aligns the name, shows `«interface»` as a caption, uses one member compartment, and keeps `+id` literal (classes, classes-extended, class-routing, cyclic-classes).

**Status (finding 3c, slice 1: visibility icons shipped; kind circles not shipped).**
- Shipped: a leading `+`, `-`, `#` or `~` on a class, interface, abstract or annotation member becomes an icon, and the sign leaves the text. Fields are outlined and methods filled, as in the jar. Once a compartment has a signed member, all its rows use a 14-unit icon column (jar: text at 20 against 6 without signs). Enum members stay literal. The icon uses our line colour, not the jar's per-sign stroke.
- Jar 1.2026.10 measurements (probe in scratch, not committed): icon centre 11 units from the box edge (pad 6), text 9 units right of the centre; public = 6-unit circle, private = 6-unit square, protected = diamond, package = triangle; methods fill `#84BE84`, `#F24D5C`, `#FFFF44`, `#4177AF`; fields `none`.
- Still open: the kind circle. The jar draws it for every class-family node, implicit ones too: r=11, fill `C` `#ADD1B2`, `I` `#B4A7E5`, `A` `#A9DCDF`, `E` `#EB937F`; the name follows it 3 units on (centred group); interface drops the `«interface»` caption; annotation uses `@` `#E3664A`.
- Negative result for the kind circle (not committed): drawing it at 22 units grew header-driven boxes (`Customer`, `Payment`). In cyclic-classes that moved the dashed `notifies` route by 2.6 units, and the label placement then put `notifies` across its own route (own-route crossing 0 to 1, the guard in `tests/layout_quality.rs` failed). The attempt is kept as a test (`declared_kinds_draw_plantuml_kind_circles`, ignored) and in the scratch patch for a later slice that fixes label placement first.
- Still open: split field and method compartments (the jar always draws two, even when empty).
- **Packages.** PlantUML draws a folder tab with the name in bold. Ours draws a plain rectangle with the name inside (class-packages, component-packages). **Status (3c, package tab): done.** Frames are now an open outline with a slanted tab over a bold name (`Primitive::Package`); the top edge shows only over the tab, as in the jar. Tab width follows the name, so class-packages and component-packages canvases may move. Corner rounding is not drawn.
- **Components and interfaces.** PlantUML puts the component icon in the top-right corner and the lollipop label below its circle. Ours puts the icon after the label and the lollipop label beside the circle (components, component-packages).
- **Sequence participants.** PlantUML boxes fit the label: `API` is 36.6 x 30.1 with the text centered. Ours is 70 x 84.6 with the text in the top-left corner (sequence, sequence-extended). PlantUML repeats the participants at the bottom by default (footbox). We do not.
  - Status (3b, box size and centring): done. A plain or glyph participant box is its label width + 14 (+ glyph inset) by its label height + 10, with the label centred (`API` 36.6 x 29.6 against PlantUML's 36.6 x 30.1; `Order Service` 100.4 against 100.4; `Web` 42.8 against 42.8). Lifelines start at the box bottom. Column spacing and row pitch are unchanged, so no lifeline moves; canvas narrows only where the last box shrinks (sequence-extended, 450.8 to 439.5). Actor headers are unchanged. Still open: the footbox.
  - Status (S5a, column spacing and row pitch): done, see [layout quality](layout-quality.md#sequence-spacing-and-row-pitch-s5a). Adjacent lifelines are now a box gap of 10 apart (`API` to `Web` 49.7, PlantUML 49.7; was 120.0). One-line message rows are 28.9 apart (PlantUML 28.9; was 47.6), and labels sit 4.8 above their arrows (PlantUML 4.8; was 27.0). Canvases shrink: sequence 462.9 x 687.8 to 407.1 x 594.3, sequence-extended 439.5 x 653.8 to 421.6 x 579.0, sequence-notes 686.2 x 542.8 to 632.3 x 468.0. Still open: the left gutter (first lifeline at 55 plus half a box), the footbox, and 14 pt message labels against PlantUML's 13 pt.
- **Notes.** PlantUML notes have a folded corner (dog-ear). Ours are plain rectangles (sequence-notes, sequence-extended, activity-notes). **Status (3c, note dog-ear): done.** Note boxes (role `note`) now draw a 10-unit folded corner, as the jar does (sequence-notes, sequence-extended, activity-notes regenerated). Packages still open.
- **Fragments.** PlantUML draws `alt` in a tab with a bold keyword and puts the condition in 11-point bold. Ours writes `alt [valid request]` as one plain line inside the frame (sequence).
- **Objects.** We underline object names, which is UML notation. PlantUML does not (objects).
- **Mind map.** PlantUML uses rounded boxes and curved connectors. Ours uses square boxes and elbow connectors. The geometry is otherwise close: area 1.22x, the same aspect 0.63.
- **Actors, use cases and C4 shapes** match in kind. C4 colors are nearly identical. PlantUML's C4 person icon is larger, and it shows no `«person»`/`«system»` caption, where ours does (c4-context).

### (c) Diagram size and whitespace

- **Rank gap (status).** Two-class and chain probes now match the jar's 36 between boxes (S3, [layout quality](layout-quality.md#graph-rank-gap-and-corridor-s3)). classes-extended is still 114.9, because its endpoint-label stacks set the gap, not the corridor. The text below is the measurement at `6014d26`.
- **Rank gap.** classes-extended: ours is 114.9 between boxes (`Order` to `Item`, `Item` to `Product`). PlantUML's is 54.0, which is 2.1x tighter. Our gap contains the 24-unit terminal corridor on each side, plus label rows (`MIN_ROW_GAP` 50, `CORRIDOR` 24 in `src/layout/graph_core.rs`).
- **Activity steps.** From the bottom of `Read request` to the top of `Save order`, through one decision: ours 209.9, PlantUML 54.0.
- **Sequence.** Message rows: ours 119.3 from `POST /orders` to `Save order`, PlantUML 59.9. Lifeline pitch: ours 144.2 and 125.0, PlantUML 129.5 and 92.6. Label baseline above its arrow: ours 27.0, PlantUML 4.8.
- **Margins and title.** PlantUML's first node starts at x = 10. Our margin is 24, plus title padding: the first box in classes-extended starts at y = 79.6 for us and y = 49.1 in PlantUML.
- **Layout choices.** PlantUML puts siblings side by side more often (state `Failed` beside the final state, objects, class-routing `Cache` beside `Repository`). Ours stacks them, which gives tall canvases: class-routing aspect 3.86 against 2.46, objects 2.61 against 1.35.

### (d) Labels

- **Placement.** PlantUML puts an edge label at the curve's midpoint, beside the line. Ours puts it at a track or lane, sometimes far from the segment it names (class-routing `fill`, usecases `include` and `retry`, sequence message labels 27 units above the arrow).
- **Font size.** Ours is 14 everywhere. PlantUML uses 14 for names, 13 for edge and message labels, 12 for activity actions, and 11 for activity branch labels and fragment conditions. **Status (finding 4).** Done for edge and message labels, sequence notes, activity actions (12), activity decisions and branch labels (11), and activity notes (13), all as a role scale of the base size (`TextLayout::role`). Not done: fragment conditions (11 bold) and `alt` (13 bold), C4 element names (16 bold) and descriptions (12), mindmap (16), graph-family notes (no jar sample checked yet), and sequence `ref` boxes (kept at 14, unverified).
- **Clashes, ours.** The `error` label in state is crossed by its neighbour route. The sequence lifeline runs through `[valid request]`. In class-packages, the `bills` route and its label cross the `Billing` frame border. In c4-container, `Uses`/`Corresponds` and `Publishes`/`Reads/writes` sit close together.
- **Clashes, PlantUML: worse in places.** endpoint-labels is unreadable in PlantUML. `many many many many`, `zero or more items`, `loop`, `itself` and `self` pile on top of one another and on the self loop. Ours is readable but 3.58x the area. In classes-extended, PlantUML's `1` and `many` touch the box borders and the diamond. In usecase-boundary, an arrow crosses PlantUML's frame title `Online shop`.
- **Autonumber.** PlantUML prints a bold `10 Submit order`. Ours prints `10. Submit order` (sequence-extended).

### (e) Colors, fonts, legend, title, notes

- **Palette.** Ours: slate `#334155` lines, `#eff6ff` blue-tinted fills, `#0f172a` text. PlantUML: `#181818` lines, `#F1F1F1` grey fills, `#E2E2F0` sequence participants, black text, pastel class glyphs. C4 colors are close in both.
- **Fonts.** Ours: explicit `Liberation Sans`, with measurement matching drawing. PlantUML: generic `sans-serif` plus a `textLength` on every text, which forces the measured width whatever font the viewer uses.
- **Title.** PlantUML centers it in bold 14. Ours was left-aligned at x = 28–36 in regular 14. **Status (finding 4): done.** The title is bold and centred over the canvas width (`Scene::centre_titles`, measured width, no `text-anchor`, so no public API change). Canvases shrink where label heights drop from 14 to 13, 12 or 11; none grew.
- **Legend (C4).** Ours is a framed box at the top right with swatches. PlantUML puts it at the bottom right as colored bars. In our `rsvg-convert` rasterization, those bars overlap the next row's text (c4-context, c4-container). We did not check this in a browser, so it may be an artefact of the rasterizer.
- **Notes.** Both use pale yellow. PlantUML adds the dog-ear corner and puts activity notes right beside the node.

### (f) Structure and semantics

- **Rank order of reversed arrows, a user-visible defect.** The probes on 1.2026.10 show that PlantUML ranks the left operand above the right one. `Parent <|-- Child` puts Parent at y 33 and Child at y 117. `Child --|> Parent` puts Child on top. Ours puts Child on top in both, because `src/frontend/classes.rs` swaps reversed arrows into (from, to) and layout ranks from before to. The idiomatic `Parent <|-- Child` comes out upside down. In the examples this affects classes (`Repository <|.. SqlRepository`: interface below in ours, above in PlantUML) and components (`Store <.. [Audit Log]`: Audit Log above Store in ours, below in PlantUML).
- **Single-dash arrows.** In PlantUML, `A -> B` puts B to the right of A in the same rank. Ours rejects it: `UnsupportedFeature: unsupported class statement: A -> B`. That is correct behaviour under our rules, but it is a large gap in practice, because real-world sources use `->` and `-left->`/`-right->` hints all the time. None of the 24 examples uses them, so the comparison page hides this gap. **Status (grammar slice).** Accepted in class, object, use-case and component diagrams as the double-dash relation: `->`, `<-`, `-`, `<|-`, `-|>`, `*-`, `-*`, `o-`, `-o` where PlantUML accepts them (class, object, use case and component; the bracket component forms too). Byte-identical SVG to the double-dash form. Still open: PlantUML's same-rank placement (S9 below), so `A -> B` is laid out like `A --> B`; direction hints such as `-left->` and `-up->` stay `UnsupportedFeature`; single-dot `.>` and `<.` are not accepted; sequence `A - B`, activity `-> label;` and state reversed forms are separate gaps.
- **Missing content, ours.** No class kind circles, no split compartments, no sequence footbox, no fragment tab. Visibility icons are shipped (finding 3c, slice 1).
- **Wrong or unclear content, PlantUML.** In c4-container, PlantUML's `Escalates` arrow to the enterprise boundary stops in empty space inside the boundary. Ours reaches the boundary border. In usecases, the generalization triangle lands near `Customer` but not clearly on it.
- Every example renders with the same nodes and edges in both. No content is missing outright.

## 3. Classification

| Category | Complexity | Effort | User expectation | Rationale |
| --- | --- | --- | --- | --- |
| (f) Rank order by operand | Low | S (1–2 d) | Must-match | An upside-down hierarchy changes how the diagram reads. Arrowheads already keep their meaning. |
| (f) Single-dash and direction hints | High | L (8–15 d) | Must-match (for adoption) | Common syntax is rejected today. It needs a same-rank constraint in `graph_core`. |
| (c) Spacing and margins | Medium | M (3–5 d) | Should-match | At 2.16x the area, diagrams look sparse and shrink when embedded. Metrics and ratchets must hold. |
| (b) Activity hexagon and compact actions | Medium | M (3–4 d) | Should-match | The biggest single size driver in activity diagrams, and a recognisable PlantUML look. |
| (b) Sequence participants, footbox, fragment tab | Medium | M (3–5 d) | Should-match | Sequence is the most used family. Our tall boxes with text in the corner look unfinished. |
| (e) Title bold and centered | Low | S (0.5 d) | Should-match | Seen in every diagram. Bold measurement is already bundled. |
| (e) Palette and stroke widths | Low | S (1 d) | Nice | Our palette is fine. Matching it mainly lowers "this looks different" friction. `skinparam` still overrides it. |
| (d) Per-role font sizes and label offsets | Medium | M (2–4 d) | Should-match | Labels far from their arrows are hard to read. Measurement has to switch with the size. |
| (b) Class glyphs, compartments, visibility icons | Medium | M (3–4 d) | Should-match | Users recognise PlantUML class boxes by these. Visibility icons change how member text is shown. |
| (b) Notes dog-ear, package tab, component icon, lollipop label | Low | S (1–2 d) | Nice | Cosmetic, but cheap. |
| (a) Compact self loops | Medium | M (2–3 d) | Should-match | Large loops waste space and collide with labels. |
| (a) Fork and merge attachment | Medium | S–M (2 d) | Nice | Ours is correct, just busier. |
| (a) Arrowheads and dash patterns | Low | S (0.5–1 d) | Nice | Users rarely notice unless the images sit side by side. |
| (a) Curved routing | High | L (15+ d) | Not-needed now | Contradicts the decided orthogonal policy. It would invalidate every bend and spacing ratchet, and splines do not fix PlantUML's own clashes. |
| (c) Side-by-side placement (wider ranks) | High | L (5–10 d) | Nice | Needs crossing-aware ordering. Shares work with single-dash support. |

## 4. Top 10 by user impact per effort

1. **Operand-order ranking** (f, S). Fixes upside-down hierarchies in the most common class idiom.
2. **Title bold and centered** (e, S). Visible in all 24 examples for half a day of work. Done (finding 4).
3. **Activity hexagon decisions and compact actions** (b/c, M). Cuts activity height by about half (activity-repeat area ratio 4.02).
4. **Graph rank gap and margin compaction** (c, M). Brings the median area ratio from 2.16 toward 1.3 for class, state, object, use case and component diagrams.
5. **Sequence compaction**: participant boxes fit the label, labels sit about 5 above the arrow, row pitch about 60 (b/c/d, M).
6. **Per-role font sizes** (d, M): 13 for edge and message labels, 12 for activity. Partly done (finding 4); see the (d) status note.
7. **Compact self loops with the label beside them** (a, M).
8. **Sequence footbox and fragment tab** (b, S–M).
9. **Class glyphs and split compartments** (b, M). Visibility icons wait for decision 5.
10. **PlantUML-like palette and strokes** (e, S), after decision 1.

Single-dash arrows have high impact but large effort. They are the first large slice after these ten (S9 below).

## 5. Plan: PlantUML-like output, native at runtime

Rules for every slice: keep the typestate pipeline (`preprocess -> parse -> validate -> layout -> generate`). Layout changes go in `src/layout/`, meaning in `src/domain/`, and nothing moves into the SVG adapter. Output stays deterministic and byte-identical for repeated runs. No `unsafe`. Budgets are charged before inserts. Java and Graphviz are used only to regenerate `examples/comparison/plantuml/` and to run probes, never at runtime or in Rust tests. Each slice adds a failing regression first. It then runs the full gate from `AGENTS.md`, regenerates the affected examples, checks them in `rsvg-convert` rasterizations, and appends results to [layout quality](layout-quality.md#results). A slice may not raise any crossing, overlap, clarity or spacing ratchet. Bends may change only where routes get shorter, and the slice must record that.

**S1: Operand-order ranking.**
- Goal: layout ranks the left operand of a relation first. Arrowheads, decorations and semantic direction stay as they are.
- Files: `src/frontend/classes.rs` (stop losing written order). `src/domain/model.rs` (a layout-order flag on the relation; a new public field affects struct literals, so document the API impact and prefer a non-breaking accessor where possible). `src/layout/graph.rs` / `graph_rank.rs`. Then the same for component, use case, object and state reversed forms.
- Failing-first: `tests/classes.rs` `written_parent_ranks_above_child`. `Parent <|-- Child` must give Parent's rect y < Child's rect y, with the triangle on Parent's border. `Child --|> Parent` must keep Child on top. This test is red at `6014d26`.
- Accept: both probes match the PlantUML probe order. classes and components are regenerated and match PlantUML's vertical order. No ratchet is raised.
- Stop: if a family's ratchet rises and one narrowing does not fix it, ship the classes part only and record the rest.
- Status: classes done (reversed class arrows rank the written left-hand name first; `examples/diagrams/classes` is the only changed example). Object and use-case reversed forms are done as the S2 follow-up in [layout quality](layout-quality.md#reversed-forms-in-object-and-use-case-diagrams-s2): `usecase-direction` is the only changed SVG. Component reversed forms were measured and dropped: `examples/diagrams/components` gains two bends (17 to 19), so the bend ratchet blocks them. State has no reversed form (`UnsupportedFeature`). The brief's second probe was corrected: the jar puts Child above Parent for `Child --|> Parent`, which the general rule also requires. See [layout quality](layout-quality.md#operand-order-ranking-s1).

**S2: Title.**
- Goal: the title is bold, centered over the canvas, and measured with the bold face.
- Files: title placement in `src/layout/` (shared helper), `src/adapters/svg.rs` (weight attribute, if not already emitted).
- Failing-first: `tests/layout.rs`. The title center must be within 1 unit of the canvas center, and the title run must be bold.
- Accept: all 24 examples are regenerated. The title clears the first node by at least 8 units.
- Stop: if a long title widens the canvas past content width + 2 x margin, keep it left-aligned for that case and record it.

**S3: Graph compaction.**
- Goal: rank gap about 54 when a gap has no labels or tracks, and a 10-unit canvas margin.
- Files: `src/layout/graph_core.rs` (`MIN_ROW_GAP`, `CORRIDOR`, `DECORATION_DEPTH`, margin), `graph_lanes.rs`.
- Failing-first: `tests/layout.rs`. In a three-class chain with no labels, the box-to-box gap must be at most 60 (it is 114.9 now). Canvas x of the first node must be at most 12.
- Accept: classes-extended gap at most 60. The median area ratio over graph examples drops by at least 30%. No ratchet rises. Arrowheads and diamonds stay outside labels.
- Stop: if the corridor reduction creates a clarity or overlap increase that no single constant fixes, keep the margin change only.
- Status: rank gap done, see [layout quality](layout-quality.md#graph-rank-gap-and-corridor-s3). Two-class probe gap 60 to 36 (jar 36); labelled 75.6 to 55.6 (jar 54); surface falls 0.6% to 13.3% in 14 examples, median canvas area ratio 1.83 to 1.71. Not met: sibling gap stays 40 (jar 17.7), since 18 moves the `error` label in `state` off its own route and breaks a retained regression. `classes-extended` is unchanged (its gap is set by endpoint-label stacks). The 6-unit margin and the 10-unit canvas margin are not changed.

**S4: Activity decisions.**
- Goal: hexagon decisions sized to the text, with branch labels at the side corners. Action height about 34 at the active font size.
- Files: `src/layout/activity.rs`, `src/domain/scene.rs` (only if a hexagon primitive is missing; a polygon may be enough).
- Failing-first: `tests/activity.rs`. The decision height must be at most text height + 12, and the `yes`/`no` labels must start within 4 units of the hexagon's side vertices.
- Accept: activity and activity-repeat heights fall by at least 35%. Lane centering and the fork rules still pass.
- Stop: if branch labels collide with incoming routes in an example and one rule does not fix it, keep the hexagon and leave labels where they are.
- Status: decision size and hexagon shape done; see [layout quality](layout-quality.md#activity-decision-hexagons-s4). Not met: the 35% height goal. Canvas height falls 11% for `activity` and 11% for `activity-repeat`; the rest of the height is action size and row gaps, which are outside this slice. Branch labels not moved to the side corners.

**S5: Sequence compaction.**
- Goal: participant box = label + 7 padding with the text centered. Message label 5 above its arrow. Row pitch from content height.
- Files: `src/layout/sequence.rs`.
- Failing-first: `tests/sequence.rs`. For `API`, the box height must be at most 34 and the label baseline offset at most 8.
- Accept: sequence area ratio at most 1.4, with no label crossing a lifeline that it did not cross before.
- Stop: activation and fragment geometry must not change meaning. If they do, revert to the old pitch for that event kind.

**S6: Sequence footbox and fragment tab.**
- Goal: participants repeated at the bottom, `hide footbox` supported, `alt` keyword in a tab.
- Files: `src/frontend/sequence.rs` (`hide footbox`), the sequence model, `src/layout/sequence.rs`.
- Failing-first: two header rects per participant by default and one with `hide footbox`.
- Accept: sequence examples are regenerated and inspected.
- Stop: `create`/`destroy` participants must follow PlantUML's rule (probe the jar first). If that is unclear, keep footbox for non-created participants only and document it.

**S7: Per-role fonts and label offsets.**
- Goal: 13 for edge and message labels, 12 for activity actions, 11 for branch labels and conditions, measured with the same size.
- Files: `src/domain/presentation.rs` (role scale factors), `src/layout/text.rs` callers.
- Failing-first: in a measured label rect, the width must equal the run width at 13 within 0.01.
- Accept: `skinparam defaultFontSize` still scales every role proportionally.
- Stop: if `Presentation` needs new public fields, document their exhaustive-match and struct-literal impact first, or use private constants.

**S8: Shape details.**
- Goal: class glyph circles, split field and method compartments, notes dog-ear, package tab, component icon at the top right, lollipop label below, compact self loops.
- Files: graph and family layouts, `src/layout/graph_core.rs` (`SelfLoop` shape).
- Failing-first: one geometry test per shape, for example "self loop extends at most 24 beyond its node's right side".
- Accept: each shape lands separately, as its own commit.
- Stop: drop any shape that raises a ratchet.

**S9: Single-dash arrows and direction hints (large).**
- Goal: `->` gives the same rank. `-left->`, `-right->`, `-up->` and `-down->` are honoured.
- Files: frontends, domain relation length, and a same-rank constraint in `graph_core`. This is also the work D8 notes need.
- Failing-first: `A -> B` is `UnsupportedFeature` today. The test expects the parse to succeed, the two nodes to share a y, and B to be to the right of A.
- Accept: the probes match the jar's order.
- Stop: unsupported combinations stay explicit `UnsupportedFeature`. Nothing is silently ignored.

**What we should not copy from PlantUML**
- Overlapping endpoint labels (endpoint-labels) and labels touching borders (classes-extended): our label clearance tier stays a hard rule.
- Arrows that stop inside a boundary without reaching it (c4-container `Escalates`).
- An edge crossing a frame title (usecase-boundary).
- `textLength` on every text, which stretches glyphs when the viewer's font differs. We already bundle and measure the font.
- Graphviz node ordering quirks, and exact spline shapes. We match conventions (rank order, sizes, shapes), not pixels.
- Any runtime fallback to Java or Graphviz.

## 6. Open decisions

1. **Default look.** Should the PlantUML-like palette and strokes become the default `Presentation`, or an opt-in preset? *Recommended:* make them the default geometry and palette, keep the `Presentation` override, and document the output change for embedders.
2. **Routing style.** Keep orthogonal routes, or start curved routing? *Recommended:* keep orthogonal (the existing decision). Revisit after S3–S5, since compaction removes most of the visible difference.
3. **Operand-order ranking (S1).** Adopt PlantUML's left-operand-first rule in all graph families? *Recommended:* yes. It is a correctness issue, not taste.
4. **Footbox default (S6).** On, as in PlantUML? *Recommended:* yes, with `hide footbox` supported.
5. **Visibility icons.** Replace the `+`, `-`, `#` and `~` prefixes with icons, as PlantUML does by default? *Recommended:* yes, only when the first character is one of those four, with the member text otherwise literal.
6. **Object name underline.** Keep the UML underline, or match PlantUML (none)? *Recommended:* match PlantUML.
7. **Stereotype captions in C4** (`«person»`, `«system»`). PlantUML hides them by default. *Recommended:* hide them by default and keep a way to show them.
8. **Comparison tooling.** Add a dev-only script under `tools/` that prints the canvas table in section 1 from the committed pairs? *Recommended:* yes, Python, no runtime dependency, run by hand when examples are regenerated.
9. **Slice order.** *Recommended:* S1, S2, S3, S4, S5, then S7, S6, S8, and S9 last as a separately planned project.
