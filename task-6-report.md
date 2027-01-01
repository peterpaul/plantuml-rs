# Task 6 — C4 dot-engine backend: report

Status: **complete** — emit and layout halves done, all gates green
(except the pre-existing APFS `non_utf8_paths_work` failure).

## Emit half — complete

`src/layout/dot_engine/c4.rs` `emit` reproduces the pinned jar's svek DOT
byte-for-byte (after `normalize_dot`) for all 10 c4 fixtures. Tests:
`c4_fixture_dot_equality`, `emit_many_nested_boundaries_is_iterative`,
`emit_rejects_non_default_font_size`, `emit_element_dimensions_match_pinned_fixture`,
`emit_back_birel_color_order`. `LayoutBackend::GraphvizDot` arm wired in
`src/layout/c4.rs` (orth path untouched).

## Layout half — complete

`layout` in `src/layout/dot_engine/c4.rs`: limits check → `emit` →
`graphviz_pure` parse/layout/JSON → `PlacedIdentity` (element sh uids, then
zaent uids for endpoint boundaries; `node_glyphs` false/true; cluster
frames in DFS pre-order; `cluster_node_ink = true`; `rect_ink_inset = true`
with Box-only `node_rect_ink`; `edge_order` minlen=0 then minlen=1;
`edge_endpoints` via `dot_endpoints`) → `extract_placed` → render in
reference z-order: title (no `Owner::Title`) → boundary frames DFS
pre-order → elements → edges → legend.

Key findings (all probe-verified, recorded in
`tests/reference/dot-engine/EVIDENCE.md`, "C4 scene mapping"):

- **Ink origin**: rect ink extends 1 px beyond the DOT box (jar
  `LimitFinder` `URectangle` −1 rule); Database/Queue silhouettes are
  paths with exact edges. Implemented via `PlacedIdentity::rect_ink_inset`
  (c4 only; margin 6 pins rect achievers at 7.0).
- **LF_maxX**: `max(rects x+w−1, edge labels widest-line right + 1
  (1 px label margin), spline max control X, arrowheads maxX+10)`;
  Database/Queue `x + w`. LF_maxY = max node/cluster bottom.
- **Text stacks use jar logical metrics** (ascent 2126/2048·s, descent
  450/2048·s), not TTF face constants — `common::jar_ascent`/`jar_descent`.
  Person band 51.6923, Queue text centred 5.0 left of box centre,
  word-split atoms, Component text #000 else #FFF.
- **Edges**: 8 px trim at marker ends, 3-point #666 arrowheads at
  untrimmed tips, arrow at DOT start iff reversed (back/Up/Left).
- **Title/legend** as probed (LF-centred title, baseline 24.533; legend
  below LF_maxY+27, content width from widest row + 2·nbsp14).

## Verification

- `tests/dot_engine.rs`: 44 fixtures (10 c4 added), all passing with
  0.02 general / 0.01 title tolerance, plus:
  - spline/arrowhead parity exempt for `c4-container-example` and
    `c4-context` — the jar's bundled dot routes edges to
    boundary-endpoint glyph nodes differently from graphviz-pure (same
    DOT); rects, clusters, labels, legend stay strict there.
  - c4 label tolerance 0.03 (graphviz-pure rounds `lp` to 5 sig figs).
- `tests/pipeline.rs::dot_backend_renders_c4` replaces the old stub test.
- Visual tier: rsvg-convert ink IoU (ink-bbox crop, 1000×1000 resample,
  luminance < 240) — mean **0.9608** over the 10 c4 fixtures, lowest
  0.9180 (c4-nested-boundaries).
- Full gate: `cargo fmt --check` ✓, `cargo test --all-features` ✓
  (only known APFS failure `tests/cli.rs::non_utf8_paths_work`),
  `cargo test --no-default-features` ✓, consumer check ✓,
  `cargo clippy --all-targets --all-features -- -D warnings` ✓,
  `cargo build --release --features cli` ✓, `git diff --check` ✓,
  snapshot IDENTICAL vs baseline `ca45d704…` (67 SVGs).

## Concerns / remaining gaps

- Deployment/dynamic C4 diagrams and `font_size != 14.0` are rejected
  with `UnsupportedFeature`, as specified.
- Unprobed paths: multi-word edge technology lines, boundary descriptions,
  `LAYOUT_LEFT_TO_RIGHT`, multi-line titles, Up/Left hint arrow-end
  placement (hint-reversal rule applied uniformly).
- Per-primitive stroke colours are not expressible in the SVG adapter
  (all strokes use the global line colour); edge/label colours are
  #666 in the scene but render with the global stroke. Boundary dash
  (7,7) likewise not expressible. Geometry is unaffected.
