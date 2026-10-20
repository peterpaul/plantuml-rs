# Diagram Family Expansion Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans for the authorized inline implementation. A single independent read-only review follows the complete change.

**Goal:** Implement the approved four slices in order, keeping every family a real semantic/layout implementation.

**Architecture:** Reuse the owned typestate pipeline, source provenance, input ports and output scene. Add explicit family block metadata and centralized runtime dispatch. Share presentation/text handling and keep activity/tree semantics separate from class graphs.

**Tech Stack:** Existing Rust 2024 package and dependencies; native resvg and official Java only as development checks.

**Spec:** `docs/superpowers/specs/2026-10-20-family-expansion.md`.

## Global constraints

- Entirely native Rust product runtime; optional CLI and no-default-feature embedding remain valid.
- Unsupported constructs fail explicitly; model and scene limits remain enforced.
- Source and include context survive family dispatch and validation.
- Original all-PlantUML goal remains incomplete; compatibility claims track tested constructs only.

## Review focus

- Mixed/mismatched block delimiters and family-looking literal content cannot select the wrong parser.
- Deep/wide trees and nested control flow cannot overflow the stack or skip resource budgets.
- Measured font styles and generated multiline text must agree across every family.
- Sequence numbering, activation depth and class endpoint cardinalities preserve meaning and bounds.
- Activity branches, terminating paths and loop back edges must survive lowering and rendering.

### Task 1: Mind-map vertical slice

Files: `frontend/{blocks,dispatch,mindmap}.rs`, `domain/model.rs`, `layout/tree.rs`, `application/pipeline.rs`, tests/mindmap.rs and embedding tests.

Interfaces: BlockKind::{Uml,MindMap}; Diagram::MindMap(MindMap); TreeNode stores label, parent and source location; `mindmap::parse(Block, usize)`, `mindmap::validate(&MindMap)`, `tree::layout(...)`. Diagram supplies element count; dispatch chooses family and preserves literal scopes.

- [ ] Write tests for tree parents/depth, ordering, malformed depths/multiple roots, delimiters, include provenance, early budgets, mixed documents, generator adapter and deep/wide bounds.
- [ ] Observe intended failures.
- [ ] Implement iterative semantic/layout path and centralized dispatch.
- [ ] Run focused/full suites and commit the coherent vertical slice.

### Task 2: Shared presentation

Files: domain/presentation.rs, application/options.rs, frontend/presentation.rs, layout/text.rs, all layouts, scene/SVG adapter, tests/presentation.rs.

Interfaces: Options::presentation default value; CompiledDiagram::presentation; `TextLayout<'a,M>` carries measurer and effective TextStyle; Scene exposes immutable presentation. Single shared text decoder handles escaped newlines/backslashes.

- [ ] Test label escapes, changed font size affecting geometry and SVG equally, common colors in every existing family, invalid colors/metrics, directive provenance and literal class/note bodies.
- [ ] Observe intended failures.
- [ ] Implement shared defaults/skinparam subset and remove no content from literal scopes.
- [ ] Run focused/full suites and commit.

### Task 3: Sequence/class completeness slice

Files: family parsers/models/layouts and sequence/classes/layout tests; common dispatch/literal scanning as needed.

Interfaces: Sequence messages retain optional number separately; notes retain joined text and origin. ClassRelation retains source/target cardinalities and association/diamond endpoint semantics. Existing variants/callers updated explicitly.

- [ ] Test numbering/start/increment/overflow, multiline notes, actor glyph, nested activation endpoint geometry, consecutive self-message spacing; test arrow directions, diamonds/cardinalities, empty bodies and repeated full class SVG output.
- [ ] Observe intended failures.
- [ ] Implement syntax/model/layout changes without weakening unsupported-syntax diagnostics.
- [ ] Run focused/full suites and commit.

### Task 4: Activity vertical slice

Files: frontend/activity.rs, domain/model.rs, layout/activity.rs, dispatch, scene/SVG primitives if needed, tests/activity.rs.

Interfaces: Activity nodes/edges represent start/action/decision/merge/stop and explicit forward/back edges with branch labels. Parsing uses iterative frames bounded at 128; validation rejects incomplete/unreachable flows. Layout excludes back edges from ranks and routes them separately.

- [ ] Test linear/multiline flow, nested conditionals, implicit no branch, both terminal branches, loops/back edges, unreachable/incomplete paths, malformed nesting, unsupported constructs, provenance and budgets.
- [ ] Observe intended failures.
- [ ] Implement dedicated control-flow path and measured shapes/routing.
- [ ] Run focused/full suites and commit.

### Task 5: Evidence, examples and review

Files: examples/diagrams, benches/render.rs, docs/compatibility.md, README.md, docs/family-expansion.md.

- [ ] Exercise mixed-family/custom-adapter/no-default consumer paths and add deep/wide tree benchmark cases.
- [ ] Visually inspect native rasterizations and check a small syntax/content set against official Java.
- [ ] Run fmt, clippy -D warnings, all-feature/no-default tests and external consumer check; record actual results.
- [ ] Request one independent read-only review. Fix Important/Critical with regression proof; record Minor findings without hiding them.
- [ ] Update documentation and commit verified work. Keep local repository in place; no push, merge or publication.
