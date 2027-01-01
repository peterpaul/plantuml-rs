//! svek use-case DOT emission: reproduces the pinned reference jar's `svek.dot`
//! string for use-case diagrams so `graphviz-pure` yields PlantUML-exact geometry.
//!
//! Every formula in this module was probed against the pinned jar and recorded in
//! `tests/reference/dot-engine/EVIDENCE.md` ("Use-case-diagram probes"). The emitter
//! follows the jar's structure: root cluster color reservation, boundary clusters in
//! declaration order (frame/title/two reserved colors, then member nodes), external
//! root nodes (printed before the cluster block, allocated after), then edges in
//! `getOrderedLinks` order with four colors each. DOT start is the written left-hand
//! name (`UseCaseLink::reversed_arrow`), so a reversed arrow draws its filled head —
//! or its generalization hollow head, which sits at the parent end — at the DOT start.
//!
//! Actors are `shape=rect` glyph nodes (svek draws the stickman and label itself);
//! use cases are `shape=ellipse` glyph nodes sized by the jar's
//! `TextBlockInEllipse`/`Footprint`/`ContainingEllipse` chain: the label lines' corners
//! are reverse-transformed by the clamped aspect ratio `α`, fed to a Welzl smallest
//! enclosing circle, and the entity box is `(2r+6, 2r·α+6)`. Only the default diagram
//! font size (14) is reproduced; other sizes are rejected with
//! `UnsupportedFeature` (see [`emit`]). Graph notes are emitted by [`super::notes`].
//!
//! The family-agnostic half of the pipeline — graphviz JSON extraction, ink origin/flip,
//! spline trimming, marker/label geometry, and the shared scene rendering of
//! title/clusters/edges — lives in [`super::common`]. This module keeps the
//! use-case-specific `emit`, color allocation, the ellipse/actor scene mapping, and
//! marker selection for link kinds.

use super::common::{
    self, ColorCounter, LABEL_MARGIN, LABEL_SIZE, Marker, SELF_LABEL_MARGIN, hex_color, inches,
    line_height, trunc, uid,
};
use crate::domain::scene::pt;
use crate::domain::usecase::{
    UseCaseDiagram, UseCaseLink, UseCaseLinkKind, UseCaseNode, UseCaseNodeKind,
};
use crate::layout::geometry::{PlacedGraph, Route};
use crate::layout::{font_metrics, text};
use crate::{
    Diagnostic, DiagnosticCode, GraphDirection, Limits, Owner, Primitive, Scene, TextMeasurer,
};

/// The only diagram font size this emitter reproduces, equal to the resolved default
/// (`Presentation::default().font_size`); same rationale as the class backend.
const DEFAULT_FONT_SIZE: f64 = 14.0;

/// The root cluster consumes four colors but is never printed (same reservation as
/// class/component: the first node color is 6).
const ROOT_CLUSTER_COLORS: usize = 4;
/// Each boundary cluster allocates frame, title, and two reserved colors before its
/// member nodes.
const CLUSTER_RESERVED_COLORS: usize = 2;
/// Cluster title height = line height minus 5 (probed: `HEIGHT="12"` at size 14).
const CLUSTER_TITLE_HEIGHT: f64 = 5.0;

/// svek draws use-case entities half a pen width (default `penwidth/2 = 0.5`)
/// above the dot engine's node centres — use-case glyph placement is
/// svek-specific: the other families run the same engine versions and match the
/// jar without a lift. Probed against all eight fixtures: ellipse entities,
/// ellipse labels, boundary frames/titles, splines, markers and edge labels sit
/// uniformly ~0.5 px below the jar, while actor stickmen (which svek places
/// exactly on the node centre) and the diagram title match. Lifting the
/// non-actor placed geometry reproduces the jar's vertical placement.
const SVEK_ENTITY_LIFT: f64 = 0.5;

/// Stickman preferred width: `max(13, 13) · 2 + 2 · thickness(0.5)` (probed: a short
/// actor label still reserves 27).
const ACTOR_MIN_WIDTH: f64 = 27.0;
/// Stickman preferred height: `58 + 2 · thickness + deltaShadow + 1` (probed: a one-line
/// actor is `60 + line_height(14)` tall).
const ACTOR_HEIGHT_BASE: f64 = 60.0;
/// Actor label block top below the entity-box top (the stickman preferred height); the
/// first baseline sits one line height below that block top minus the logical descent,
/// less the 0.5 head-top vs entity-box ink-pin difference. Derived at the default font
/// size (the only size this emitter reproduces): `60 + line_height(14) − descent(14) −
/// 0.5 = 74.033203125` (probed exact; EVIDENCE.md "Node interiors").
const ACTOR_LABEL_BASELINE: f64 = 74.033203125;
/// Stickman geometry relative to the entity-box top (the head top lands exactly on the
/// box top; see EVIDENCE.md "Actor stickman"): head centre `+8` r=8, body `+16 → +43`,
/// arms `+24`, legs `+43 → +58`, half-width 13.
const STICKMAN_HEAD_CENTRE_Y: f64 = 8.0;
const STICKMAN_HEAD_RADIUS: f64 = 8.0;
const STICKMAN_BODY_TOP: f64 = 16.0;
const STICKMAN_BODY_BOTTOM: f64 = 43.0;
const STICKMAN_ARMS_Y: f64 = 24.0;
const STICKMAN_LEGS_BOTTOM: f64 = 58.0;
const STICKMAN_HALF_WIDTH: f64 = 13.0;

/// A measured box in pixels.
#[derive(Clone, Copy)]
struct Dimensions {
    width: f64,
    height: f64,
}

/// A point in the plane (x, y).
type Pt = (f64, f64);

/// The four colors the jar allocates per edge, in allocation order.
#[derive(Clone, Copy)]
struct EdgeColors {
    line: u32,
    label: u32,
    #[allow(dead_code)]
    tail: u32,
    #[allow(dead_code)]
    head: u32,
}

/// Per-boundary cluster colors (frame and title; the reserved slots are never printed).
#[derive(Clone, Copy)]
struct ClusterColors {
    frame: u32,
    title: u32,
}

/// Color allocation results, indexed by node/boundary for emission.
struct Allocation {
    node_colors: Vec<u32>,
    cluster_colors: Vec<ClusterColors>,
    note_colors: Vec<u32>,
    counter: ColorCounter,
}

/// True when `text` carries the paired stereotype construct `<<…>>`: a `<<`
/// followed later by `>>`. The jar converts that construct to `«…»` wherever it
/// appears in rendered label text and measures the svek label tables on the
/// converted text (probed against the pinned jar: link labels `<<include>>` →
/// «include», `foo <<bar>> baz` → `foo «bar» baz`, `a << b >> c` → `a «b» c`,
/// `<<a>> and <<b>>` → `«a» and «b»`; node label `<<inc>>` → «inc»; boundary
/// title `<<shop>>` → «shop»). A lone `<<` with no following `>>` is not the
/// construct — the jar renders it literally — so it stays supported.
fn has_stereotype_pair(text: &str) -> bool {
    match text.find("<<") {
        // `<<` is two ASCII characters, so `open + 2` is a char boundary.
        Some(open) => text[open + 2..].contains(">>"),
        None => false,
    }
}

/// Emits the svek DOT string for `model`.
///
/// Returns `UnsupportedFeature` for `<<…>>` stereotype text in
/// node/link/boundary labels (the jar converts it to `«…»` and measures the
/// label tables on the converted text — see [`has_stereotype_pair`]) and for any
/// diagram font size other than the default. Graph notes are emitted by
/// [`super::notes`]. Nested boundaries, actors inside
/// boundaries, notes inside boundaries and `left to right direction` with
/// boundaries are rejected earlier by the frontend, which has no model for them.
pub(crate) fn emit(model: &UseCaseDiagram, font_size: f64) -> Result<String, Diagnostic> {
    if font_size != DEFAULT_FONT_SIZE {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "non-default diagram font sizes are not supported in dot-engine use-case output",
        ));
    }
    if model
        .nodes
        .iter()
        .map(|node| node.label.as_str())
        .chain(model.links.iter().map(|link| link.label.as_str()))
        .chain(model.boundaries.iter().map(|b| b.label.as_str()))
        .any(has_stereotype_pair)
    {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "stereotype text <<...>> in labels is not supported in dot-engine use-case output",
        ));
    }

    let line_h = line_height(font_size);
    let sizes: Vec<Dimensions> = model
        .nodes
        .iter()
        .map(|node| node_dimensions(node, font_size, line_h))
        .collect();
    let allocation = allocate(model);

    let mut out = String::new();
    out.push_str("digraph unix {\n");
    out.push_str("nodesep=0.486111;\n");
    out.push_str("ranksep=0.833333;\n");
    out.push_str("remincross=true;\n");
    out.push_str("searchsize=500;\n");
    if model.direction == GraphDirection::LeftToRight {
        out.push_str("rankdir=LR;\n");
    }

    // Edge colors are allocated once: family edges first, in the jar's
    // ordered-link sequence, then note connectors in note order (four slots
    // each, label slots included even when the text is absent) — even though
    // the horizontal connectors print first, in lines0.
    let order = ordered_link_indices(&model.links);
    let mut edge_colors = vec![
        EdgeColors {
            line: 0,
            label: 0,
            tail: 0,
            head: 0
        };
        model.links.len()
    ];
    let mut counter = allocation.counter;
    for &index in &order {
        edge_colors[index] = EdgeColors {
            line: counter.value(),
            label: counter.value(),
            tail: counter.value(),
            head: counter.value(),
        };
    }
    let mut note_edge_colors = vec![
        EdgeColors {
            line: 0,
            label: 0,
            tail: 0,
            head: 0
        };
        model.notes.len()
    ];
    for colors in &mut note_edge_colors {
        *colors = EdgeColors {
            line: counter.value(),
            label: counter.value(),
            tail: counter.value(),
            head: counter.value(),
        };
    }

    // lines0: horizontal (left/right) note connectors, in note order.
    for (index, note) in model.notes.iter().enumerate() {
        if matches!(
            note.side,
            crate::GraphNoteSide::Left | crate::GraphNoteSide::Right
        ) {
            super::notes::push_connector(
                &mut out,
                note,
                index,
                model.nodes.len(),
                &allocation.node_colors,
                &allocation.note_colors,
                note_edge_colors[index].line,
            );
        }
    }
    // External root nodes print first, in model order (allocated after
    // clusters), then note nodes, then the boundary clusters.
    for (index, node) in model.nodes.iter().enumerate() {
        if node.boundary.is_none() {
            push_node_line(
                &mut out,
                &model.nodes[index],
                &sizes[index],
                allocation.node_colors[index],
            );
        }
    }
    for (index, note) in model.notes.iter().enumerate() {
        super::notes::note_node(&mut out, note, allocation.note_colors[index]);
    }
    let direct_nodes = boundary_indices(model);
    push_clusters(
        &mut out,
        model,
        &allocation,
        &sizes,
        font_size,
        &direct_nodes,
    );

    // Edges after all clusters, in the jar's ordered-link sequence, then
    // vertical (top/bottom) note connectors in note order.
    for link_index in order {
        push_edge_line(
            &mut out,
            &model.links[link_index],
            &allocation,
            edge_colors[link_index],
        );
    }
    for (index, note) in model.notes.iter().enumerate() {
        if matches!(
            note.side,
            crate::GraphNoteSide::Top | crate::GraphNoteSide::Bottom
        ) {
            super::notes::push_connector(
                &mut out,
                note,
                index,
                model.nodes.len(),
                &allocation.node_colors,
                &allocation.note_colors,
                note_edge_colors[index].line,
            );
        }
    }

    out.push('\n');
    out.push('}');
    Ok(out)
}

fn allocate(model: &UseCaseDiagram) -> Allocation {
    let mut counter = ColorCounter::new();
    for _ in 0..ROOT_CLUSTER_COLORS {
        counter.value();
    }
    let mut node_colors = vec![0; model.nodes.len()];
    let mut cluster_colors = vec![ClusterColors { frame: 0, title: 0 }; model.boundaries.len()];
    let direct_nodes = boundary_indices(model);
    // Boundaries are flat (no parent field); iterating in declaration order is
    // inherently iterative — there is no tree to recurse over.
    for (index, _boundary) in model.boundaries.iter().enumerate() {
        cluster_colors[index].frame = counter.value();
        cluster_colors[index].title = counter.value();
        for _ in 0..CLUSTER_RESERVED_COLORS {
            counter.value();
        }
        for &node_index in &direct_nodes[index] {
            node_colors[node_index] = counter.value();
        }
    }
    // External root nodes, allocated after all clusters but printed before them
    // (probed: usecase-boundary Customer takes color 13, after the cluster members).
    for (index, node) in model.nodes.iter().enumerate() {
        if node.boundary.is_none() {
            node_colors[index] = counter.value();
        }
    }
    // Note nodes, allocated after all family nodes (probed: note colors
    // follow the last family node, before any edge color).
    let note_colors: Vec<u32> = model.notes.iter().map(|_| counter.value()).collect();
    Allocation {
        node_colors,
        cluster_colors,
        note_colors,
        counter,
    }
}

/// Direct-node index per boundary, in model (first-mention) order.
fn boundary_indices(model: &UseCaseDiagram) -> Vec<Vec<usize>> {
    let mut direct_nodes = vec![Vec::new(); model.boundaries.len()];
    for (index, node) in model.nodes.iter().enumerate() {
        if let Some(boundary) = node.boundary {
            direct_nodes[boundary].push(index);
        }
    }
    direct_nodes
}

/// The jar's `getOrderedLinks`/`addLinkNew` order over the links (shared unordered
/// pairs group; see [`common::ordered_link_indices`]).
fn ordered_link_indices(links: &[UseCaseLink]) -> Vec<usize> {
    common::ordered_link_indices(links, |link| {
        (link.from.min(link.to), link.from.max(link.to))
    })
}

/// Node box geometry. Actors are `shape=rect` glyph boxes sized from the stickman and
/// the label; use cases are `shape=ellipse` boxes sized by the enclosing-ellipse chain
/// (see [`ellipse_geometry`]).
fn node_dimensions(node: &UseCaseNode, font_size: f64, line_h: f64) -> Dimensions {
    match node.kind {
        UseCaseNodeKind::Actor => {
            let max_width = node
                .label
                .split('\n')
                .map(|line| font_metrics::measure(line, font_size).width)
                .fold(0.0, f64::max);
            let lines = node.label.split('\n').count();
            Dimensions {
                width: max_width.max(ACTOR_MIN_WIDTH),
                height: ACTOR_HEIGHT_BASE + lines as f64 * line_h,
            }
        }
        UseCaseNodeKind::UseCase => {
            let geometry = ellipse_geometry(&node.label, font_size);
            Dimensions {
                width: geometry.width,
                height: geometry.height,
            }
        }
    }
}

/// The ellipse geometry of a use-case label, reproducing the jar's
/// `TextBlockInEllipse`/`Footprint`/`ContainingEllipse` chain:
///
/// - `W = max(line widths)`, `H = lines · line_height`, `α = clamp(H / W, 0.2, 0.8)`;
/// - each line's rect spans `x ∈ [(W−w_i)/2, (W+w_i)/2]`, `y ∈ [i·lh, (i+1)·lh]`; its
///   four corners (TL, BL, TR, BR) are reverse-transformed (`y ÷ α`) and fed to a Welzl
///   smallest enclosing circle;
/// - the entity box is `(2r + 6, 2r·α + 6)`, and `alpha_cy_raw` is the forward-transformed
///   (`· α`) MEC centre y, which the scene label baseline subtracts from the entity-box
///   centre (see [`render_placed`]).
fn ellipse_geometry(label: &str, font_size: f64) -> EllipseGeometry {
    let lh = line_height(font_size);
    let lines: Vec<&str> = label.split('\n').collect();
    let widths: Vec<f64> = lines
        .iter()
        .map(|&line| font_metrics::measure(line, font_size).width)
        .collect();
    let w = widths.iter().copied().fold(0.0, f64::max);
    let h = lines.len() as f64 * lh;
    let alpha = (h / w).clamp(0.2, 0.8);

    // Reverse-transform the per-line corner points (y ÷ α) and collect them in the
    // jar's append order: per line TL, BL, TR, BR; lines in order.
    let mut points: Vec<Pt> = Vec::with_capacity(lines.len() * 4);
    for (index, &width) in widths.iter().enumerate() {
        let dx = (w - width) / 2.0;
        let y0 = index as f64 * lh / alpha;
        let y1 = (index as f64 + 1.0) * lh / alpha;
        points.push((dx, y0));
        points.push((dx, y1));
        points.push((dx + width, y0));
        points.push((dx + width, y1));
    }
    let circle = smallest_enclosing_circle(&points);
    EllipseGeometry {
        width: 2.0 * circle.radius + 6.0,
        height: 2.0 * circle.radius * alpha + 6.0,
        alpha_cy_raw: circle.center.1 * alpha,
    }
}

/// The ellipse result: entity-box size and the forward-transformed MEC centre y.
#[derive(Debug)]
struct EllipseGeometry {
    width: f64,
    height: f64,
    alpha_cy_raw: f64,
}

/// A circle in the plane: centre and radius.
#[derive(Clone, Copy)]
struct Circle {
    center: Pt,
    radius: f64,
}

fn circle_from_point(p: Pt) -> Circle {
    Circle {
        center: p,
        radius: 0.0,
    }
}

fn circle_from_diameter(p1: Pt, p2: Pt) -> Circle {
    let center = ((p1.0 + p2.0) / 2.0, (p1.1 + p2.1) / 2.0);
    let radius = distance(p1, center);
    Circle { center, radius }
}

/// `Circle.getCircle(p1, p2, p3)`: swaps to `(p2, p1, p3)` when `p3.y == p2.y` so the
/// denominator never vanishes; the radius is the distance to the (possibly swapped)
/// first point.
fn circle_from_three_points(p1: Pt, p2: Pt, p3: Pt) -> Circle {
    let (a, b, c) = if p3.1 != p2.1 {
        (p1, p2, p3)
    } else {
        (p2, p1, p3)
    };
    let num1 = c.0 * c.0 * (a.1 - b.1)
        + (a.0 * a.0 + (a.1 - b.1) * (a.1 - c.1)) * (b.1 - c.1)
        + b.0 * b.0 * (-a.1 + c.1);
    let den1 = 2.0 * (c.0 * (a.1 - b.1) + a.0 * (b.1 - c.1) + b.0 * (-a.1 + c.1));
    let x = num1 / den1;
    let den2 = c.1 - b.1;
    let y = (b.1 + c.1) / 2.0 - (c.0 - b.0) / den2 * (x - (b.0 + c.0) / 2.0);
    let center = (x, y);
    let radius = distance(center, a);
    Circle { center, radius }
}

fn distance(p: Pt, q: Pt) -> f64 {
    let dx = q.0 - p.0;
    let dy = q.1 - p.1;
    (dx * dx + dy * dy).sqrt()
}

fn is_outside(circle: &Circle, point: Pt) -> bool {
    distance(circle.center, point) > circle.radius
}

/// The jar's `SmallestEnclosingCircle.findSec`: the move-to-front Welzl recursion. The
/// basis list `b` is mutated in place and shared across the recursive calls; `m` never
/// exceeds 3 (the three-point case returns before recursing), so the recursion depth is
/// bounded regardless of the point count.
fn find_sec(n: usize, p: &[Pt], m: usize, b: &mut Vec<Pt>) -> Circle {
    let mut sec = circle_from_point((0.0, 0.0));
    if m == 1 {
        sec = circle_from_point(b[0]);
    } else if m == 2 {
        sec = circle_from_diameter(b[0], b[1]);
    } else if m == 3 {
        return circle_from_three_points(b[0], b[1], b[2]);
    }
    for i in 0..n {
        if is_outside(&sec, p[i]) {
            b[m] = p[i];
            sec = find_sec(i, p, m + 1, b);
        }
    }
    sec
}

/// The Welzl smallest enclosing circle over `points`, deduplicated with exact equality
/// (mirroring `SmallestEnclosingCircle.append`/`XPoint2D.equals`).
fn smallest_enclosing_circle(points: &[Pt]) -> Circle {
    let mut all: Vec<Pt> = Vec::with_capacity(points.len());
    for &point in points {
        if !all.contains(&point) {
            all.push(point);
        }
    }
    let mut basis = all.clone();
    find_sec(all.len(), &all, 0, &mut basis)
}

fn push_node_line(out: &mut String, node: &UseCaseNode, dimensions: &Dimensions, color: u32) {
    let shape = match node.kind {
        UseCaseNodeKind::Actor => "rect",
        UseCaseNodeKind::UseCase => "ellipse",
    };
    out.push_str(&format!(
        "{uid} [shape={shape},label=\"\",width={width},height={height},color=\"{color}\"];\n",
        uid = uid(color),
        width = inches(dimensions.width),
        height = inches(dimensions.height),
        color = hex_color(color),
    ));
}

/// Emits boundary clusters in declaration order, each with the component `p0`/`p1`
/// protection wrappers and its direct nodes in model order.
fn push_clusters(
    out: &mut String,
    model: &UseCaseDiagram,
    allocation: &Allocation,
    sizes: &[Dimensions],
    font_size: f64,
    direct_nodes: &[Vec<usize>],
) {
    for (index, _boundary) in model.boundaries.iter().enumerate() {
        let colors = allocation.cluster_colors[index];
        out.push_str(&format!(
            "subgraph cluster{frame}p0 {{label=\"\";subgraph cluster{frame} {{style=solid;color=\"{color}\";labeljust=\"c\";label=<<TABLE BGCOLOR=\"{title}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>;\n",
            frame = colors.frame,
            color = hex_color(colors.frame),
            title = hex_color(colors.title),
            width = trunc(font_metrics::measure_bold(&model.boundaries[index].label, font_size).width),
            height = trunc(line_height(font_size) - CLUSTER_TITLE_HEIGHT),
        ));
        out.push_str(&format!(
            "subgraph cluster{}p1 {{label=\"\";\n",
            colors.frame
        ));
        for &node_index in &direct_nodes[index] {
            push_node_line(
                out,
                &model.nodes[node_index],
                &sizes[node_index],
                allocation.node_colors[node_index],
            );
        }
        out.push_str("\n}}}\n");
    }
}

fn push_edge_line(
    out: &mut String,
    link: &UseCaseLink,
    allocation: &Allocation,
    colors: EdgeColors,
) {
    // DOT start = the written left-hand name: for a reversed arrow the model's `to`
    // is the written left-hand name.
    let (start, end) = if link.reversed_arrow {
        (link.to, link.from)
    } else {
        (link.from, link.to)
    };
    out.push_str(&format!(
        "{start}->{end}[arrowtail=none,arrowhead=none,minlen=1,color=\"{color}\"",
        start = uid(allocation.node_colors[start]),
        end = uid(allocation.node_colors[end]),
        color = hex_color(colors.line),
    ));
    if !link.label.is_empty() {
        let margin = if start == end {
            SELF_LABEL_MARGIN
        } else {
            LABEL_MARGIN
        };
        let lines: Vec<&str> = link.label.split('\n').collect();
        let max_width = lines
            .iter()
            .map(|line| font_metrics::measure(line, LABEL_SIZE).width)
            .fold(0.0, f64::max);
        out.push_str(&format!(
            ",label=<<TABLE BGCOLOR=\"{color}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>",
            color = hex_color(colors.label),
            width = trunc(max_width + 2.0 * margin),
            height = trunc(line_height(LABEL_SIZE) * lines.len() as f64 + 2.0 * margin),
        ));
    }
    out.push_str("];\n");
}
/// Lays a use-case diagram out with the dot engine: [`emit`] the svek DOT, run it
/// through `graphviz-pure` (parse, `dot` layout, JSON render), then map the JSON
/// geometry onto a [`Scene`]. Limits and error mapping follow the class backend.
pub(crate) fn layout<M: TextMeasurer>(
    model: &UseCaseDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let element_count =
        model.nodes.len() + model.links.len() + model.notes.len() + model.boundaries.len();
    if element_count > limits.elements {
        return Err(Diagnostic::new(
            DiagnosticCode::ResourceLimit,
            "model element limit exceeded",
        ));
    }
    let font_size = m.presentation.font_size;
    let dot = emit(model, font_size)?;
    let mut graph = graphviz_pure::parse_dot(&dot)
        .map_err(common::map_graphviz_error)?
        .into_output();
    let _ = graphviz_pure::layout_graph(&mut graph, graphviz_pure::LayoutEngine::Dot)
        .map_err(common::map_graphviz_error)?;
    let json_text = graphviz_pure::render_graph(&graph, graphviz_pure::OutputFormat::Json)
        .map_err(common::map_graphviz_error)?
        .into_output();
    let value: serde_json::Value = serde_json::from_str(&json_text).map_err(|_| {
        Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "dot layout produced unparsable geometry",
        )
    })?;
    let allocation = allocate(model);
    // Combined node space: family nodes first, then note nodes (in note
    // order). Note boxes count as other ink (probed: a left note pins at
    // x = 6.0, not 7.0), so their glyph flags are set.
    let mut node_uids: Vec<String> = allocation
        .node_colors
        .iter()
        .map(|&color| uid(color))
        .collect();
    node_uids.extend(allocation.note_colors.iter().map(|&color| uid(color)));
    // Every use-case node is a glyph (an actor stickman or an ellipse), not a node
    // box: their ink counts toward the margin as "other" ink (probed: the leftmost
    // ellipse node pins at x = 6.0).
    let node_glyphs = vec![true; model.nodes.len() + model.notes.len()];
    let cluster_frames: Vec<String> = allocation
        .cluster_colors
        .iter()
        .map(|colors| format!("cluster{}", colors.frame))
        .collect();
    // Combined edge-slot space: family links first, then note connectors.
    // JSON edge order is the print order: horizontal note connectors
    // (lines0), family edges (lines1), vertical note connectors (lines1).
    let (horizontal, vertical) = super::notes::note_slots(&model.notes, model.links.len());
    let mut edge_order: Vec<usize> = horizontal;
    edge_order.extend(ordered_link_indices(&model.links));
    edge_order.extend(vertical);
    let mut edge_endpoints: Vec<(usize, usize)> = model
        .links
        .iter()
        .map(|link| {
            if link.reversed_arrow {
                (link.to, link.from)
            } else {
                (link.from, link.to)
            }
        })
        .collect();
    edge_endpoints.extend(
        model
            .notes
            .iter()
            .enumerate()
            .map(|(index, note)| super::notes::connector(note, index, model.nodes.len()).0),
    );
    let mut placed = common::extract_placed(
        common::PlacedIdentity {
            node_uids: &node_uids,
            node_glyphs: &node_glyphs,
            cluster_frames: &cluster_frames,
            // Boundary frames are node-box ink (margin 7): usecase-boundary pins its
            // frame at x = 7.0.
            cluster_node_ink: true,
            rect_ink_inset: false,
            node_rect_ink: &[],
            edge_order: &edge_order,
            edge_endpoints: &edge_endpoints,
        },
        title,
        &value,
    )?;
    lift_svek_entities(&mut placed, model);
    render_placed(model, title, m, limits, placed)
}

/// Applies [`SVEK_ENTITY_LIFT`]: raises every use-case ellipse entity, boundary
/// frame, note box and routed-edge geometry (splines, markers, edge labels)
/// half a pixel so the scene matches the jar, whose svek output sits half a
/// pen width above the dot engine's node centres. Actor nodes keep their
/// engine placement — the jar draws stickmen exactly on the node centre — so
/// only `UseCase` nodes are lifted.
fn lift_svek_entities(placed: &mut PlacedGraph, model: &UseCaseDiagram) {
    for (index, node) in model.nodes.iter().enumerate() {
        if matches!(node.kind, UseCaseNodeKind::UseCase)
            && let Some(bounds) = placed.nodes.get_mut(index)
        {
            bounds.y -= SVEK_ENTITY_LIFT;
        }
    }
    // Note boxes are svek entities too (probed: usecase-notes note text
    // baselines sit 0.5 px above the unlifted engine placement).
    for bounds in placed.nodes.iter_mut().skip(model.nodes.len()) {
        bounds.y -= SVEK_ENTITY_LIFT;
    }
    for cluster in &mut placed.clusters {
        cluster.bounds.y -= SVEK_ENTITY_LIFT;
        cluster.header.y -= SVEK_ENTITY_LIFT;
    }
    for edge in &mut placed.edges {
        match &mut edge.route {
            Route::Spline { start, segments } => {
                start.y -= SVEK_ENTITY_LIFT;
                for segment in segments.iter_mut() {
                    for point in segment.iter_mut() {
                        point.y -= SVEK_ENTITY_LIFT;
                    }
                }
            }
            Route::Polyline(points) => {
                for point in points.iter_mut() {
                    point.y -= SVEK_ENTITY_LIFT;
                }
            }
        }
        for bounds in [&mut edge.label, &mut edge.from_label, &mut edge.to_label]
            .into_iter()
            .flatten()
        {
            bounds.y -= SVEK_ENTITY_LIFT;
        }
    }
}

/// Renders the placed use-case geometry onto a [`Scene`]: the family-agnostic title,
/// boundary frames/titles, edge splines, markers and labels come from
/// [`common::render_placed_common`] (use-case style); the actor stickmen and the
/// use-case ellipses with their labels are drawn here, last, so they sit above edges
/// and clusters as in the reference.
fn render_placed<M: TextMeasurer>(
    model: &UseCaseDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
    placed: PlacedGraph,
) -> Result<Scene, Diagnostic> {
    let mut scene = Scene::new(limits, m.presentation);
    let clusters: Vec<common::CommonCluster> = model
        .boundaries
        .iter()
        .map(|boundary| common::CommonCluster {
            label: &boundary.label,
        })
        .collect();
    let mut edges: Vec<common::CommonEdge> = model
        .links
        .iter()
        .map(|link| common::CommonEdge {
            label: &link.label,
            from_cardinality: None,
            to_cardinality: None,
            reversed: link.reversed_arrow,
            from_node: link.from,
            to_node: link.to,
            dashed: matches!(
                link.kind,
                UseCaseLinkKind::Dependency | UseCaseLinkKind::DashedUndirected
            ),
            start_marker: marker_at_start(link),
            end_marker: marker_at_end(link),
            note_index: None,
        })
        .collect();
    // Note connectors follow the family links in placed order: dashed
    // splines with no markers or labels.
    edges.extend(model.notes.iter().enumerate().map(|(index, note)| {
        let (start, end) = super::notes::connector(note, index, model.nodes.len()).0;
        common::CommonEdge {
            label: "",
            from_cardinality: None,
            to_cardinality: None,
            reversed: false,
            from_node: start,
            to_node: end,
            dashed: true,
            start_marker: None,
            end_marker: None,
            note_index: Some(index),
        }
    }));
    common::render_placed_common(
        &mut scene,
        title,
        m,
        &placed,
        &clusters,
        &edges,
        common::FamilyStyle::Usecase,
    )?;
    let font_size = m.presentation.font_size;
    let lh = line_height(font_size);
    for (index, node) in model.nodes.iter().enumerate() {
        let bounds = placed.nodes[index];
        scene.with_owner(Owner::Node(index), |scene| {
            match node.kind {
                UseCaseNodeKind::UseCase => {
                    let fill = scene.presentation().node_fill.clone();
                    scene.push(Primitive::Ellipse { bounds, fill })?;
                    // Each line is centred on the entity centre x; the baseline steps
                    // one line height per line below the entity centre adjusted by the
                    // forward-transformed MEC centre y (probed exact; EVIDENCE.md).
                    let geometry = ellipse_geometry(&node.label, font_size);
                    let cy = bounds.y + bounds.height / 2.0;
                    for (line_index, line) in node.label.split('\n').enumerate() {
                        let metrics = text::measure(m, line)?;
                        let baseline =
                            cy + (lh - 3.5) - geometry.alpha_cy_raw + line_index as f64 * lh;
                        let x = bounds.x + (bounds.width - metrics.width) / 2.0;
                        text::draw(scene, m, line, x, baseline - metrics.ascent)?;
                    }
                }
                UseCaseNodeKind::Actor => {
                    let cx = bounds.x + bounds.width / 2.0;
                    let fill = scene.presentation().node_fill.clone();
                    // Head: a 16×16 circle whose top lands on the entity-box top.
                    scene.push(Primitive::Ellipse {
                        bounds: crate::domain::scene::Bounds {
                            x: cx - STICKMAN_HEAD_RADIUS,
                            y: bounds.y,
                            width: 2.0 * STICKMAN_HEAD_RADIUS,
                            height: 2.0 * STICKMAN_HEAD_RADIUS,
                        },
                        fill,
                    })?;
                    scene.line(
                        vec![
                            pt(cx, bounds.y + STICKMAN_BODY_TOP),
                            pt(cx, bounds.y + STICKMAN_BODY_BOTTOM),
                        ],
                        false,
                    )?;
                    scene.line(
                        vec![
                            pt(cx - STICKMAN_HALF_WIDTH, bounds.y + STICKMAN_ARMS_Y),
                            pt(cx + STICKMAN_HALF_WIDTH, bounds.y + STICKMAN_ARMS_Y),
                        ],
                        false,
                    )?;
                    scene.line(
                        vec![
                            pt(cx, bounds.y + STICKMAN_BODY_BOTTOM),
                            pt(cx - STICKMAN_HALF_WIDTH, bounds.y + STICKMAN_LEGS_BOTTOM),
                        ],
                        false,
                    )?;
                    scene.line(
                        vec![
                            pt(cx, bounds.y + STICKMAN_BODY_BOTTOM),
                            pt(cx + STICKMAN_HALF_WIDTH, bounds.y + STICKMAN_LEGS_BOTTOM),
                        ],
                        false,
                    )?;
                    // Label block top at the stickman preferred height; each line centred
                    // on the entity centre x.
                    for (line_index, line) in node.label.split('\n').enumerate() {
                        let metrics = text::measure(m, line)?;
                        let baseline = bounds.y + ACTOR_LABEL_BASELINE + line_index as f64 * lh;
                        let x = cx - metrics.width / 2.0;
                        text::draw(scene, m, line, x, baseline - metrics.ascent)?;
                    }
                }
            }
            Ok(())
        })?;
    }
    // Note boxes sit above their connectors, after the family nodes.
    super::notes::draw(
        &mut scene,
        m,
        &model.notes,
        &placed.nodes[model.nodes.len()..],
    )?;
    Ok(scene)
}

/// The filled head (directed/dependency arrows) and the hollow head (generalization,
/// at the parent end) sit at the model `to` end, which is the DOT start when the arrow
/// is written reversed and the DOT end otherwise.
fn marker_at_start(link: &UseCaseLink) -> Option<Marker> {
    match link.kind {
        UseCaseLinkKind::Directed | UseCaseLinkKind::Dependency if link.reversed_arrow => {
            Some(Marker::FilledHead)
        }
        UseCaseLinkKind::Generalization if link.reversed_arrow => Some(Marker::HollowHead),
        _ => None,
    }
}

fn marker_at_end(link: &UseCaseLink) -> Option<Marker> {
    match link.kind {
        UseCaseLinkKind::Directed | UseCaseLinkKind::Dependency if !link.reversed_arrow => {
            Some(Marker::FilledHead)
        }
        UseCaseLinkKind::Generalization if !link.reversed_arrow => Some(Marker::HollowHead),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{GraphDirection, SourceSpan};

    const FONT_SIZE: f64 = 14.0;

    fn span() -> SourceSpan {
        SourceSpan {
            source: String::new(),
            start: 0,
            end: 0,
            line: 1,
            column: 1,
        }
    }

    fn node(label: &str, kind: UseCaseNodeKind, boundary: Option<usize>) -> UseCaseNode {
        UseCaseNode {
            alias: label.to_string(),
            label: label.to_string(),
            kind,
            boundary,
            span: span(),
            context: Vec::new(),
        }
    }

    fn link(
        from: usize,
        to: usize,
        kind: UseCaseLinkKind,
        label: &str,
        reversed: bool,
    ) -> UseCaseLink {
        UseCaseLink {
            from,
            to,
            kind,
            label: label.to_string(),
            span: span(),
            context: Vec::new(),
            reversed_arrow: reversed,
        }
    }

    fn boundary(label: &str) -> crate::domain::usecase::UseCaseBoundary {
        crate::domain::usecase::UseCaseBoundary {
            alias: label.to_string(),
            label: label.to_string(),
            span: span(),
            context: Vec::new(),
        }
    }

    fn model(
        nodes: Vec<UseCaseNode>,
        links: Vec<UseCaseLink>,
        boundaries: Vec<crate::domain::usecase::UseCaseBoundary>,
    ) -> UseCaseDiagram {
        UseCaseDiagram {
            nodes,
            links,
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            boundaries,
        }
    }

    /// Pinned from the reference DOT for `actor "Customer" as C / usecase "Place
    /// order" / C --> Place`: the actor rect is 60.683 × 77.609 and the ellipse is the
    /// Place-order enclosing ellipse 107.247 × 30.903 (r = 50.624, α = 0.245966).
    #[test]
    fn emit_node_dimensions_match_pinned_dot() {
        let diagram = model(
            vec![
                node("Customer", UseCaseNodeKind::Actor, None),
                node("Place order", UseCaseNodeKind::UseCase, None),
            ],
            vec![link(0, 1, UseCaseLinkKind::Directed, "", false)],
            Vec::new(),
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        let actor_w = inches(font_metrics::measure("Customer", FONT_SIZE).width);
        let actor_h = inches(ACTOR_HEIGHT_BASE + line_height(FONT_SIZE));
        let place = ellipse_geometry("Place order", FONT_SIZE);
        assert!(
            (place.width - 107.247).abs() < 0.01 && (place.height - 30.903).abs() < 0.01,
            "Place order entity {:?} != 107.247 × 30.903",
            place
        );
        assert!(
            dot.contains(&format!(
                "sh0006 [shape=rect,label=\"\",width={actor_w},height={actor_h},color=\"#000006\"];"
            )),
            "{dot}"
        );
        assert!(
            dot.contains(&format!(
                "sh0007 [shape=ellipse,label=\"\",width={},height={},color=\"#000007\"];",
                inches(place.width),
                inches(place.height)
            )),
            "{dot}"
        );
    }

    /// The two-line Track label's enclosing circle is a three-point circle (not the
    /// bounding-rect circumcircle): r = 37.184 → 80.368 × 52.106 (α = 0.61998).
    #[test]
    fn ellipse_geometry_two_line_is_three_point_circle() {
        let track = ellipse_geometry("Track\nshipment", FONT_SIZE);
        assert!(
            (track.width - 80.368).abs() < 0.01 && (track.height - 52.106).abs() < 0.01,
            "Track entity {:?} != 80.368 × 52.106",
            track
        );
    }

    /// The clamped aspect ratio: a wide single-line label (α floor 0.2) gives a shorter,
    /// wider ellipse than the raw text rectangle.
    #[test]
    fn ellipse_geometry_clamps_alpha() {
        let wide = ellipse_geometry("Validate payment", FONT_SIZE);
        // α = clamp(17.609/108.179, 0.2, 0.8) = 0.2; r = half-diagonal of the raw rect.
        assert!(
            (wide.height - 33.896).abs() < 0.01,
            "Validate payment height {:?} != 33.896",
            wide
        );
    }

    /// Reversed arrows put the head at the DOT start; the generalization hollow head
    /// sits at the parent (`to`) end on the opposite sides.
    #[test]
    fn marker_selection_follows_reversed_arrow() {
        let directed = link(0, 1, UseCaseLinkKind::Directed, "", false);
        assert_eq!(marker_at_end(&directed), Some(Marker::FilledHead));
        assert_eq!(marker_at_start(&directed), None);
        let directed_rev = link(1, 0, UseCaseLinkKind::Directed, "", true);
        assert_eq!(marker_at_start(&directed_rev), Some(Marker::FilledHead));
        assert_eq!(marker_at_end(&directed_rev), None);
        let generalization = link(0, 1, UseCaseLinkKind::Generalization, "", false);
        assert_eq!(marker_at_end(&generalization), Some(Marker::HollowHead));
        let association = link(0, 1, UseCaseLinkKind::Association, "", false);
        assert_eq!(marker_at_start(&association), None);
        assert_eq!(marker_at_end(&association), None);
        let dashed = link(0, 1, UseCaseLinkKind::DashedUndirected, "", false);
        assert_eq!(marker_at_start(&dashed), None);
        assert_eq!(marker_at_end(&dashed), None);
    }

    /// Boundary clusters allocate frame/title/two reserved colors then member nodes;
    /// external nodes allocate after all clusters but print first (ColorCounter starts
    /// at 2, the root reservation consumes 2-5, so the first cluster color is 6 and the
    /// first external node color 11 — after the cluster member at 10).
    #[test]
    fn emit_boundary_cluster_colors_precede_externals() {
        let diagram = model(
            vec![
                node("Customer", UseCaseNodeKind::Actor, None),
                node("Browse", UseCaseNodeKind::UseCase, Some(0)),
                node("Warehouse", UseCaseNodeKind::Actor, None),
            ],
            vec![link(0, 1, UseCaseLinkKind::Directed, "", false)],
            vec![boundary("Shop")],
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        assert!(dot.contains("subgraph cluster6p0"), "{dot}");
        // Customer (external) is sh0011, allocated after the cluster member (sh0010).
        assert!(dot.contains("sh0011 [shape=rect"), "{dot}");
        assert!(dot.contains("sh0010 [shape=ellipse"), "{dot}");
        let pos_external = dot.find("sh0011 [shape=rect").expect("customer");
        let pos_cluster = dot.find("subgraph cluster6p0").expect("cluster");
        assert!(pos_external < pos_cluster, "{dot}");
        let width = trunc(font_metrics::measure_bold("Shop", FONT_SIZE).width);
        assert!(
            dot.contains(&format!("WIDTH=\"{width}\" HEIGHT=\"12\"")),
            "{dot}"
        );
    }

    #[test]
    fn emit_note_emits_note_node_and_connector() {
        let mut diagram = model(
            vec![node("A", UseCaseNodeKind::UseCase, None)],
            Vec::new(),
            Vec::new(),
        );
        diagram.notes.push(crate::GraphNote {
            target: 0,
            side: crate::GraphNoteSide::Left,
            text: "note".to_string(),
            span: span(),
            context: Vec::new(),
        });
        let dot = emit(&diagram, FONT_SIZE).expect("notes must emit");
        assert!(
            dot.starts_with(
                "digraph unix {\nnodesep=0.486111;\nranksep=0.833333;\nremincross=true;\nsearchsize=500;\nsh0007->sh0006[arrowtail=none,arrowhead=none,minlen=0,color=\"#000008\"];\n"
            ),
            "left-note connector must lead the DOT: {dot}"
        );
        assert!(
            dot.contains("sh0007 [shape=rect,label=\"\""),
            "note node line missing: {dot}"
        );
    }

    #[test]
    fn emit_rejects_non_default_font_size() {
        let diagram = model(
            vec![node("A", UseCaseNodeKind::UseCase, None)],
            Vec::new(),
            Vec::new(),
        );
        for font_size in [13.0, 15.0, 16.0, 20.0] {
            let error =
                emit(&diagram, font_size).expect_err("non-default font sizes must be rejected");
            assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
        }
        assert!(emit(&diagram, FONT_SIZE).is_ok());
    }

    /// The jar converts paired `<<…>>` stereotype text in labels to `«…»` and
    /// measures the label tables on the converted text (probed: link labels
    /// `foo <<bar>> baz` → `foo «bar» baz` and `a << b >> c` → `a «b» c`, node
    /// label `<<inc>>` → `«inc»`, boundary title `<<shop>>` → `«shop»`; a lone
    /// `<<` stays literal). Our labels are plain text, so the construct cannot
    /// reproduce the jar's DOT — `emit` must reject it instead of diverging
    /// silently.
    #[test]
    fn emit_rejects_stereotype_labels() {
        let diagram = model(
            vec![
                node("A", UseCaseNodeKind::UseCase, None),
                node("B", UseCaseNodeKind::UseCase, None),
            ],
            vec![link(
                0,
                1,
                UseCaseLinkKind::Dependency,
                "<<include>>",
                false,
            )],
            Vec::new(),
        );
        let error = emit(&diagram, FONT_SIZE).expect_err("stereotype link labels must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);

        // Node labels reach the model through the quoted declaration form (the
        // frontend stereotype check only inspects unquoted tokens).
        let diagram = model(
            vec![node("<<inc>>", UseCaseNodeKind::UseCase, None)],
            Vec::new(),
            Vec::new(),
        );
        let error = emit(&diagram, FONT_SIZE).expect_err("stereotype node labels must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);

        let diagram = model(
            vec![node("U", UseCaseNodeKind::UseCase, Some(0))],
            Vec::new(),
            vec![boundary("<<shop>>")],
        );
        let error =
            emit(&diagram, FONT_SIZE).expect_err("stereotype boundary titles must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);

        // A lone `<<` is not the construct: the jar renders it literally, so it
        // stays supported.
        let diagram = model(
            vec![
                node("A", UseCaseNodeKind::UseCase, None),
                node("B", UseCaseNodeKind::UseCase, None),
            ],
            vec![link(0, 1, UseCaseLinkKind::Dependency, "a << b", false)],
            Vec::new(),
        );
        assert!(emit(&diagram, FONT_SIZE).is_ok());
    }

    /// Every acceptance fixture's emitted DOT, after `normalize_dot`, must be
    /// byte-for-byte identical to the pinned reference `.dot` (which has no trailing
    /// newline, matching `emit`).
    #[test]
    fn usecase_fixture_dot_equality() {
        use crate::adapters::memory::DenyIncludes;
        use crate::layout::dot_engine::normalize_dot;
        use crate::{Diagram, Options, Pipeline, SourceDocument};
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/dot-engine");
        for name in [
            "usecase-basic",
            "usecase-lr",
            "usecase-boundary",
            "usecase-direction",
            "usecase-escapes",
            "usecase-aliases",
            "usecase-labels",
            "usecase-self-parallel",
            "usecase-topology",
            "usecase-notes",
            "usecase-note-right",
        ] {
            let source = std::fs::read_to_string(format!("{dir}/{name}.puml")).unwrap();
            let validated =
                Pipeline::new(vec![SourceDocument::new(name, source)], Options::default())
                    .unwrap()
                    .preprocess(&DenyIncludes)
                    .unwrap()
                    .parse()
                    .unwrap()
                    .validate()
                    .unwrap();
            let Diagram::UseCase(diagram) = &validated.diagrams()[0].model else {
                panic!("{name} is not a use-case diagram");
            };
            let expected = std::fs::read_to_string(format!("{dir}/{name}.dot")).unwrap();
            assert_eq!(
                normalize_dot(&emit(diagram, FONT_SIZE).unwrap()),
                normalize_dot(&expected),
                "{name}: emitted DOT differs from reference"
            );
        }
    }

    /// Boundaries are flat in the frontend (a nested `rectangle` is rejected before
    /// any backend runs) and allocation/emission iterate boundaries with plain loops,
    /// so a 256 KB stack handles a 10,000-boundary model without overflow.
    #[test]
    fn emit_many_boundaries_is_iterative() {
        let worker = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let depth: usize = 10_000;
                let diagram = model(
                    (0..depth)
                        .map(|k| node(&format!("U{k}"), UseCaseNodeKind::UseCase, Some(k)))
                        .collect(),
                    Vec::new(),
                    (0..depth).map(|k| boundary(&format!("B{k}"))).collect(),
                );
                let dot = emit(&diagram, FONT_SIZE).unwrap();
                assert_eq!(
                    dot.matches("subgraph cluster").count(),
                    3 * depth,
                    "each boundary emits p0, inner and p1 subgraphs"
                );
                // Boundary k takes frame 6+5k and its node 10+5k; innermost node is
                // 10 + 5*9999 = 50005.
                assert!(dot.contains("sh50005 [shape=ellipse"), "{dot}");
                assert!(dot.ends_with("\n}"));
            })
            .unwrap();
        worker.join().expect("no stack overflow");
    }
}
