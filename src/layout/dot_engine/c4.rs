//! svek C4 DOT emission: reproduces the pinned reference jar's `svek.dot` string for C4
//! diagrams so `graphviz-pure` yields PlantUML-exact geometry.
//!
//! Every formula was probed against the pinned jar and is recorded in
//! `tests/reference/dot-engine/EVIDENCE.md` ("C4-diagram probes"). The DOT is
//! geometry-only: root nodes are `shape=rect,label=""` boxes and the jar draws all text,
//! sprites, legends and titles itself, so [`emit`] reproduces the geometry graph and
//! [`layout`] maps the extracted positions onto native scene drawing.
//!
//! Emission order: header → `minlen=0` edges (model order) → root-level element nodes
//! (source order) → boundary clusters (DFS pre-order) → `minlen=1` edges (model order) →
//! `\n}`. Colors are allocated in model order even though the `minlen=0` edges print first.
//!
//! Only the default diagram font size (14) is reproduced; other sizes are rejected with
//! `UnsupportedFeature` (same rationale as the other families).

use super::common::{self, ColorCounter, hex_color, inches, line_height, trunc, uid};
use crate::domain::c4::{
    C4BoundaryKind, C4Diagram, C4Element, C4ElementKind, C4Endpoint, C4Relation, C4Shape,
};
use crate::domain::scene::{Bounds, Point, Primitive, pt};
use crate::layout::font_metrics;
use crate::layout::geometry::{PlacedGraph, Route};
use crate::layout::text::{self, Run};
use crate::{
    Diagnostic, DiagnosticCode, FontStyle, FontWeight, Limits, Owner, Scene, TextMeasurer,
};

/// The only diagram font size this emitter reproduces.
const DEFAULT_FONT_SIZE: f64 = 14.0;
/// Root cluster color reservation: slots 2-5 are never printed.
const ROOT_CLUSTER_COLORS: usize = 4;
/// Per-boundary reservation after the frame/title colors (never printed).
const CLUSTER_RESERVED_COLORS: usize = 2;

/// Pixel-wrap width for element/boundary labels and edge labels (`$DEFAULT_WRAP_WIDTH`).
const WRAP_WIDTH: f64 = 200.0;
/// Character-wrap width for edge description lines (`$breakText` width; probed
/// on c4-edge-wrap: descriptions wrap at 32 chars, drawn @12 regular).
const EDGE_DESCR_CHARS: usize = 32;

/// Person sprite band: the reserved height between the caption line and the label line
/// (probed exact: c4-person height 142.1298 = 70.4375 stack + this + 20).
const PERSON_BAND: f64 = 51.6923;
/// Person sprite footprint (the reference draws a 52×52 `<image>`; we draw a native glyph).
const SPRITE_SIZE: f64 = 52.0;
/// The sprite's x offset from `centre − size/2` (probed: c4-person/c4-context exact).
const SPRITE_X_OFFSET: f64 = 0.154;
/// Database/Queue cap radii along the cylinder axis (probed: db cap 10, queue cap 5).
const DATABASE_CAP: f64 = 10.0;
const QUEUE_CAP: f64 = 5.0;
/// Shape height adjustments on top of the line stack: Box +20, Database +29, Queue +10
/// (fixture-verified: orders 79.313 = 50.313+29; events 80.437 = 70.437+10).
const SHAPE_ADJUST_BOX: f64 = 20.0;
const SHAPE_ADJUST_DATABASE: f64 = 29.0;
const SHAPE_ADJUST_QUEUE: f64 = 10.0;

/// A measured box in pixels.
#[derive(Clone, Copy)]
struct Dimensions {
    width: f64,
    height: f64,
}

/// The kind name used in the «…» caption and the "{kind} boundary" legend name.
fn kind_name(kind: C4ElementKind) -> &'static str {
    match kind {
        C4ElementKind::Person => "person",
        C4ElementKind::System => "system",
        C4ElementKind::Container => "container",
        C4ElementKind::Component => "component",
    }
}

/// The element caption text: `«kind»` or `«external_kind»`.
fn element_caption(kind: C4ElementKind, external: bool) -> String {
    if external {
        format!("«external_{}»", kind_name(kind))
    } else {
        format!("«{}»", kind_name(kind))
    }
}

/// The typed boundary caption line: `[enterprise]`/`[system]`/`[container]`, or `[type]`
/// for a generic boundary with a type.
fn boundary_techn(kind: &C4BoundaryKind) -> Option<String> {
    match kind {
        C4BoundaryKind::Enterprise => Some("[enterprise]".into()),
        C4BoundaryKind::System => Some("[system]".into()),
        C4BoundaryKind::Container => Some("[container]".into()),
        C4BoundaryKind::Generic(t) if t.is_empty() => None,
        C4BoundaryKind::Generic(t) => Some(format!("[{t}]")),
    }
}

/// The reserved boundary stereo lines: typed boundaries reserve «boundary» plus
/// «{kind}_boundary»; a generic boundary reserves «boundary» alone.
fn boundary_stereotypes(kind: &C4BoundaryKind) -> Vec<String> {
    match kind {
        C4BoundaryKind::Enterprise => vec!["«boundary»".into(), "«enterprise_boundary»".into()],
        C4BoundaryKind::System => vec!["«boundary»".into(), "«system_boundary»".into()],
        C4BoundaryKind::Container => vec!["«boundary»".into(), "«container_boundary»".into()],
        C4BoundaryKind::Generic(_) => vec!["«boundary»".into()],
    }
}

/// Splits `text` into lines on existing newlines, then pixel-wraps each segment by words
/// at `width` (greedy: a word joins the line while `line + nbsp + word ≤ width`). The jar
/// splits on `\n` first (`$breakText`), and the renderer wraps at `wrapWidth` (probed:
/// c4-context "Personal Banking Customer" and its description wrap exactly this way).
fn wrap_pixels(
    text: &str,
    width: f64,
    measure: impl Fn(&str) -> f64,
    nbsp_width: f64,
) -> Vec<String> {
    let mut lines = Vec::new();
    for segment in text.split('\n') {
        let mut line = String::new();
        let mut line_width = 0.0;
        for word in segment.split(' ').filter(|w| !w.is_empty()) {
            let word_width = measure(word);
            if line.is_empty() {
                line.push_str(word);
                line_width = word_width;
            } else if line_width + nbsp_width + word_width <= width {
                line.push(' ');
                line.push_str(word);
                line_width += nbsp_width + word_width;
            } else {
                lines.push(std::mem::take(&mut line));
                line.push_str(word);
                line_width = word_width;
            }
        }
        lines.push(line);
    }
    lines
}

/// Greedy character-count wrap (the jar's `$breakText` width mode: scan back from the
/// width for a space, else keep accumulating). Used only for edge descriptions
/// (probed: c4-edge-wrap — a 19-char wide description stays on one line and a
/// 40-char no-space description is not hard-broken; breaks happen only at spaces).
fn wrap_chars(text: &str, limit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for segment in text.split('\n') {
        let mut line = String::new();
        for ch in segment.chars() {
            line.push(ch);
            // Strictly greater: a line of exactly `limit` chars is kept
            // whole (probed: c4-edge-wrap first description line is exactly
            // 32 chars, "A description that is definitely").
            if line.chars().count() > limit
                && let Some(space) = line.rfind(' ')
            {
                let (head, tail) = line.split_at(space);
                lines.push(head.to_string());
                line = tail.trim_start().to_string();
            }
        }
        lines.push(line);
    }
    lines
}

/// The element's rendered text lines, in draw order. The caption is dropped when
/// `hide_stereotype` is set; the empty description separator line is present exactly when
/// a description is (probed: c4-person/c4-context).
struct ElementLines {
    caption: Option<String>,
    labels: Vec<String>,
    techn: Option<String>,
    descr: Vec<String>,
}

fn element_lines(element: &crate::domain::c4::C4Element, hide_stereotype: bool) -> ElementLines {
    let caption = (!hide_stereotype).then(|| element_caption(element.kind, element.external));
    let labels = wrap_pixels(
        &element.label,
        WRAP_WIDTH,
        |s| font_metrics::measure_bold(s, 16.0).width,
        font_metrics::measure_bold("\u{a0}", 16.0).width,
    );
    let techn = element.technology.as_ref().map(|t| format!("[{t}]"));
    let descr = element
        .description
        .as_ref()
        .map(|d| {
            wrap_pixels(
                d,
                WRAP_WIDTH,
                |s| font_metrics::measure(s, 14.0).width,
                font_metrics::measure("\u{a0}", 14.0).width,
            )
        })
        .unwrap_or_default();
    ElementLines {
        caption,
        labels,
        techn,
        descr,
    }
}

/// Element box geometry: the line stack plus the person band and the shape adjustment
/// (see [`ELEMENT_LINES`]); width = max(max line width, caption width + 2) + 20.
fn element_dimensions(element: &crate::domain::c4::C4Element, hide_stereotype: bool) -> Dimensions {
    let lines = element_lines(element, hide_stereotype);
    let mut stack = 0.0_f64;
    let mut max_width: f64 = 0.0;
    if let Some(caption) = &lines.caption {
        stack += line_height(12.0);
        max_width = max_width.max(font_metrics::measure_italic(caption, 12.0).width);
    }
    for label in &lines.labels {
        stack += line_height(16.0);
        max_width = max_width.max(font_metrics::measure_bold(label, 16.0).width);
    }
    if let Some(techn) = &lines.techn {
        stack += line_height(12.0);
        max_width = max_width.max(font_metrics::measure_italic(techn, 12.0).width);
    }
    if !lines.descr.is_empty() {
        stack += line_height(14.0);
        for line in &lines.descr {
            stack += line_height(14.0);
            max_width = max_width.max(font_metrics::measure(line, 14.0).width);
        }
    }
    if let Some(caption) = &lines.caption {
        max_width = max_width.max(font_metrics::measure_italic(caption, 12.0).width + 2.0);
    }
    // A Person box is at least as wide as the sprite box it reserves (the reference SVG
    // draws the sprite scaled to 52×52, but the layout reserves 51.6923px — the same
    // band the height adds; probed exact via c4-legend's narrow "Visitor" box:
    // 0.995726in = 71.6923px = 51.6923 + 20).
    if element.kind == C4ElementKind::Person {
        max_width = max_width.max(PERSON_BAND);
    }
    let height = match element.shape {
        C4Shape::Box => stack + SHAPE_ADJUST_BOX,
        C4Shape::Database => stack + SHAPE_ADJUST_DATABASE,
        C4Shape::Queue => stack + SHAPE_ADJUST_QUEUE,
    } + if element.kind == C4ElementKind::Person {
        PERSON_BAND
    } else {
        0.0
    };
    Dimensions {
        width: max_width + 20.0,
        height,
    }
}

/// The boundary cluster TABLE dimensions: width = trunc(max(label@16b, techn@12b, stereo@6r)),
/// height = 30 + 10·n_stereo (probed exact on all ten fixtures).
fn boundary_table(boundary: &crate::domain::c4::C4Boundary, hide_stereotype: bool) -> (i64, i64) {
    let stereos = if hide_stereotype {
        Vec::new()
    } else {
        boundary_stereotypes(&boundary.kind)
    };
    let mut max_width = font_metrics::measure_bold(&boundary.label, 16.0).width;
    for stereo in &stereos {
        max_width = max_width.max(font_metrics::measure(stereo, 6.0).width);
    }
    if let Some(techn) = boundary_techn(&boundary.kind) {
        max_width = max_width.max(font_metrics::measure_bold(&techn, 12.0).width);
    }
    (trunc(max_width), 30 + 10 * stereos.len() as i64)
}

/// Whether a boundary is a relation endpoint (element→element edges inside a boundary do
/// not make a boundary an endpoint).
fn boundary_is_endpoint(model: &C4Diagram, index: usize) -> bool {
    model.relations.iter().any(|r| {
        matches!(
            (r.from, r.to),
            (C4Endpoint::Boundary(k), _) | (_, C4Endpoint::Boundary(k)) if k == index
        )
    })
}

/// Color allocation: root reservation, then the boundary tree in DFS pre-order (frame,
/// title, two reserved slots, direct elements in source order, then child boundaries),
/// then root-level elements in source order, then edges in model order (four slots each).
struct Allocation {
    element_colors: Vec<u32>,
    cluster_colors: Vec<(u32, u32)>,
    edge_colors: Vec<(u32, u32)>,
}

fn allocate(model: &C4Diagram) -> Allocation {
    let mut counter = ColorCounter::new();
    for _ in 0..ROOT_CLUSTER_COLORS {
        counter.value();
    }
    let order = boundary_preorder(model);
    let mut element_colors = vec![0; model.elements.len()];
    let mut cluster_colors = vec![(0, 0); model.boundaries.len()];
    // Direct elements per boundary, in source order.
    let mut direct = vec![Vec::new(); model.boundaries.len()];
    for (index, element) in model.elements.iter().enumerate() {
        if let Some(boundary) = element.boundary {
            direct[boundary].push(index);
        }
    }
    for &k in &order {
        let frame = counter.value();
        let title = counter.value();
        for _ in 0..CLUSTER_RESERVED_COLORS {
            counter.value();
        }
        cluster_colors[k] = (frame, title);
        for &e in &direct[k] {
            element_colors[e] = counter.value();
        }
    }
    for (index, element) in model.elements.iter().enumerate() {
        if element.boundary.is_none() {
            element_colors[index] = counter.value();
        }
    }
    let edge_colors = model
        .relations
        .iter()
        .map(|_| {
            let line = counter.value();
            let label = counter.value();
            counter.value();
            counter.value();
            (line, label)
        })
        .collect();
    Allocation {
        element_colors,
        cluster_colors,
        edge_colors,
    }
}

/// Boundary indices in DFS pre-order (parents before children, declaration order among
/// siblings). Iterative: a 256 KB stack must handle 10,000-deep nesting.
fn boundary_preorder(model: &C4Diagram) -> Vec<usize> {
    let mut children = vec![Vec::new(); model.boundaries.len()];
    for (index, boundary) in model.boundaries.iter().enumerate() {
        if let Some(parent) = boundary.parent {
            children[parent].push(index);
        }
    }
    let mut order = Vec::with_capacity(model.boundaries.len());
    let mut stack: Vec<usize> = (0..model.boundaries.len())
        .filter(|k| model.boundaries[*k].parent.is_none())
        .rev()
        .collect();
    while let Some(k) = stack.pop() {
        order.push(k);
        for &child in children[k].iter().rev() {
            stack.push(child);
        }
    }
    order
}

/// The DOT node uid of an endpoint: an element's `shNNNN` color uid, or the boundary's
/// `zaentNNNN` attachment point.
fn endpoint_uid(model: &C4Diagram, allocation: &Allocation, endpoint: C4Endpoint) -> String {
    match endpoint {
        C4Endpoint::Element(index) => uid(allocation.element_colors[index]),
        C4Endpoint::Boundary(index) => format!("zaent{:04}", model.boundaries[index].entity_id),
    }
}

/// The DOT edge direction: reversed (`to→from`) iff `back` or an Up/Left hint.
fn dot_endpoints(relation: &crate::domain::c4::C4Relation) -> (C4Endpoint, C4Endpoint) {
    let reversed = relation.back
        || matches!(
            relation.hint,
            Some(crate::domain::c4::C4Direction::Up) | Some(crate::domain::c4::C4Direction::Left)
        );
    if reversed {
        (relation.to, relation.from)
    } else {
        (relation.from, relation.to)
    }
}

/// `minlen=0` iff the hint is Left/Right/Neighbor.
fn relation_minlen(relation: &crate::domain::c4::C4Relation) -> u8 {
    match relation.hint {
        Some(crate::domain::c4::C4Direction::Left)
        | Some(crate::domain::c4::C4Direction::Right)
        | Some(crate::domain::c4::C4Direction::Neighbor) => 0,
        _ => 1,
    }
}

/// The edge label TABLE dimensions, or `None` when the relation carries no label text at
/// all. Lines: pixel-wrapped label @12 bold, pixel-wrapped technology @12 italic
/// (wrapWidth 200), and — when a description is present — an empty separator line plus
/// the char-wrapped (32) description @12 regular. HEIGHT = trunc(15.09375·lines + 2),
/// WIDTH = trunc(max line width + 2) (probed: c4-edge-wrap).
fn edge_table(relation: &crate::domain::c4::C4Relation) -> Option<(i64, i64)> {
    if relation.label.is_empty() && relation.technology.is_none() && relation.description.is_none()
    {
        return None;
    }
    let mut lines: Vec<(String, f64)> = Vec::new();
    for line in wrap_pixels(
        &relation.label,
        WRAP_WIDTH,
        |s| font_metrics::measure_bold(s, 12.0).width,
        font_metrics::measure_bold("\u{a0}", 12.0).width,
    ) {
        let width = font_metrics::measure_bold(&line, 12.0).width;
        lines.push((line, width));
    }
    if let Some(techn) = &relation.technology {
        for line in wrap_pixels(
            &format!("[{techn}]"),
            WRAP_WIDTH,
            |s| font_metrics::measure_italic(s, 12.0).width,
            font_metrics::measure_italic("\u{a0}", 12.0).width,
        ) {
            let width = font_metrics::measure_italic(&line, 12.0).width;
            lines.push((line, width));
        }
    }
    if let Some(descr) = &relation.description {
        lines.push((String::new(), 0.0));
        for line in wrap_chars(descr, EDGE_DESCR_CHARS) {
            let width = font_metrics::measure(&line, 12.0).width;
            lines.push((line, width));
        }
    }
    let max_width = lines.iter().map(|(_, w)| *w).fold(0.0, f64::max);
    Some((
        trunc(max_width + 2.0),
        trunc(line_height(12.0) * lines.len() as f64 + 2.0),
    ))
}

/// Emits the svek DOT string for `model`.
pub(crate) fn emit(model: &C4Diagram, font_size: f64) -> Result<String, Diagnostic> {
    if font_size != DEFAULT_FONT_SIZE {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "non-default diagram font sizes are not supported in dot-engine C4 output",
        ));
    }
    let sizes: Vec<Dimensions> = model
        .elements
        .iter()
        .map(|element| element_dimensions(element, model.hide_stereotype))
        .collect();
    let allocation = allocate(model);
    let mut direct = vec![Vec::new(); model.boundaries.len()];
    for (index, element) in model.elements.iter().enumerate() {
        if let Some(boundary) = element.boundary {
            direct[boundary].push(index);
        }
    }

    let mut out = String::new();
    out.push_str("digraph unix {\n");
    out.push_str("nodesep=0.486111;\n");
    out.push_str("ranksep=0.833333;\n");
    out.push_str("remincross=true;\n");
    out.push_str("searchsize=500;\n");

    // `minlen=0` edges print first, in model order (forward references allowed).
    for (index, relation) in model.relations.iter().enumerate() {
        if relation_minlen(relation) == 0 {
            push_edge_line(&mut out, model, &allocation, index);
        }
    }
    // Root-level element nodes, in source order.
    for (index, element) in model.elements.iter().enumerate() {
        if element.boundary.is_none() {
            push_node_line(&mut out, &sizes[index], allocation.element_colors[index]);
        }
    }
    // Boundary clusters, DFS pre-order.
    push_clusters(&mut out, model, &allocation, &sizes, &direct);
    // `minlen=1` edges, in model order.
    for index in 0..model.relations.len() {
        if relation_minlen(&model.relations[index]) == 1 {
            push_edge_line(&mut out, model, &allocation, index);
        }
    }

    out.push('\n');
    out.push('}');
    Ok(out)
}

fn push_node_line(out: &mut String, dimensions: &Dimensions, color: u32) {
    out.push_str(&format!(
        "{uid} [shape=rect,label=\"\",width={width},height={height},color=\"{color}\"];\n",
        uid = uid(color),
        width = inches(dimensions.width),
        height = inches(dimensions.height),
        color = hex_color(color),
    ));
}

/// Emits every boundary cluster block. Each child is emitted as a whole block (open +
/// contents + close) before the next sibling opens, and a parent closes only after all
/// of its children. An explicit event stack keeps this iterative so a 256 KB stack
/// handles deeply nested boundaries.
fn push_clusters(
    out: &mut String,
    model: &C4Diagram,
    allocation: &Allocation,
    sizes: &[Dimensions],
    direct: &[Vec<usize>],
) {
    let mut children = vec![Vec::new(); model.boundaries.len()];
    for (index, boundary) in model.boundaries.iter().enumerate() {
        if let Some(parent) = boundary.parent {
            children[parent].push(index);
        }
    }
    // Events: `Open(k)` emits the cluster header and its direct elements; `Close(k)`
    // emits the closing braces. Roots seed the stack in reverse so the first root pops
    // first; each open pushes its own close *before* its children (reversed), so a
    // child's whole subtree is processed before the next sibling opens.
    let mut stack: Vec<(usize, bool)> = (0..model.boundaries.len())
        .filter(|k| model.boundaries[*k].parent.is_none())
        .rev()
        .map(|k| (k, false))
        .collect();
    while let Some((k, close)) = stack.pop() {
        if close {
            push_cluster_close(out, model, k);
        } else {
            push_cluster_open(out, model, allocation, k);
            for &e in &direct[k] {
                push_node_line(out, &sizes[e], allocation.element_colors[e]);
            }
            stack.push((k, true));
            for &child in children[k].iter().rev() {
                stack.push((child, false));
            }
        }
    }
}

fn push_cluster_open(out: &mut String, model: &C4Diagram, allocation: &Allocation, index: usize) {
    let boundary = &model.boundaries[index];
    let (frame, title) = allocation.cluster_colors[index];
    let (width, height) = boundary_table(boundary, model.hide_stereotype);
    if boundary_is_endpoint(model, index) {
        out.push_str(&format!("subgraph cluster{frame}a {{label=\"\";"));
    }
    out.push_str(&format!(
        "subgraph cluster{frame}p0 {{label=\"\";subgraph cluster{frame} {{style=solid;color=\"{color}\";labeljust=\"c\";label=<<TABLE BGCOLOR=\"{title}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>;\n",
        frame = frame,
        color = hex_color(frame),
        title = hex_color(title),
    ));
    if boundary_is_endpoint(model, index) {
        out.push_str(&format!(
            "zaent{:04} [shape=point,width=.01,label=\"\"];subgraph cluster{frame}i {{label=\"\";subgraph cluster{frame}p1 {{label=\"\";\n",
            boundary.entity_id,
        ));
    } else {
        out.push_str(&format!("subgraph cluster{frame}p1 {{label=\"\";\n",));
    }
}

fn push_cluster_close(out: &mut String, model: &C4Diagram, index: usize) {
    let braces = if boundary_is_endpoint(model, index) {
        "}}}}}"
    } else {
        "}}}"
    };
    out.push_str(&format!("\n{braces}\n"));
}

fn push_edge_line(out: &mut String, model: &C4Diagram, allocation: &Allocation, index: usize) {
    let relation = &model.relations[index];
    let (start, end) = dot_endpoints(relation);
    let (line_color, label_color) = allocation.edge_colors[index];
    out.push_str(&format!(
        "{start}->{end}[arrowtail=none,arrowhead=none,minlen={minlen},color=\"{color}\"",
        start = endpoint_uid(model, allocation, start),
        end = endpoint_uid(model, allocation, end),
        minlen = relation_minlen(relation),
        color = hex_color(line_color),
    ));
    if let Some((width, height)) = edge_table(relation) {
        out.push_str(&format!(
            ",label=<<TABLE BGCOLOR=\"{color}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>",
            color = hex_color(label_color),
        ));
    }
    out.push_str("];\n");
}
/// C4 arrowhead geometry (probed): a 3-point triangle, tip at the untrimmed
/// spline endpoint, wings 8 back and 3 across. The curve is trimmed 8 px at a
/// marker end (endpoint and adjacent control point shifted by the same vector).
const ARROW_LENGTH: f64 = 8.0;
const ARROW_HALF: f64 = 3.0;
/// Boundary header: label baseline is `frame_top + 18.609 + 10·n_stereo`
/// (n_stereo = 0 when `hide_stereotype`, else 2 typed / 1 generic); the
/// technology line follows at `+15.973` (= descent(16) + ascent(12)).
const BOUNDARY_HEADER_OFFSET: f64 = 18.609;
const BOUNDARY_TECHN_OFFSET: f64 = 15.973;
const BOUNDARY_STEREO_STEP: f64 = 10.0;
/// Element text insets: the first baseline is `box_top + inset + ascent`.
const ELEMENT_INSET_BOX: f64 = 10.0;
const ELEMENT_INSET_QUEUE: f64 = 5.0;
const ELEMENT_INSET_DATABASE: f64 = 24.002;
/// Legend geometry (probed): row height, gap below the layout frame, and the
/// header baseline offset within a row.
const LEGEND_ROW_HEIGHT: f64 = 17.609;
const LEGEND_TOP_GAP: f64 = 27.0;
const LEGEND_BASELINE_OFFSET: f64 = 14.534;
/// Legend name offsets from the row's left edge: person rows carry a 13×13
/// sprite, other rows carry the ▯ swatch + nbsp pair.
const LEGEND_PERSON_NAME_OFFSET: f64 = 42.482;
const LEGEND_OTHER_NAME_OFFSET: f64 = 25.6688;
const LEGEND_PERSON_SPRITE_X: f64 = 21.78;
const LEGEND_PERSON_SPRITE_Y: f64 = 4.686;
const LEGEND_PERSON_SPRITE_SIZE: f64 = 13.0;
const LEGEND_SWATCH_WIDTH: f64 = 14.0;
/// Edge-label first baseline is `box.y + 1 + ascent(12)` (the 1 is the label
/// margin the jar wraps every label in); steps are one line height at 12.
const EDGE_LABEL_MARGIN: f64 = 1.0;
/// Person glyph proportions within a 52×52 sprite (probed): head ellipse at
/// (14, 2) sized 24×24, shoulders rounded rect at (5, 28) sized 41×22.
const GLYPH_HEAD_X: f64 = 14.0;
const GLYPH_HEAD_Y: f64 = 2.0;
const GLYPH_HEAD_SIZE: f64 = 24.0;
const GLYPH_SHOULDER_X: f64 = 5.0;
const GLYPH_SHOULDER_Y: f64 = 28.0;
const GLYPH_SHOULDER_W: f64 = 41.0;
const GLYPH_SHOULDER_H: f64 = 22.0;
const GLYPH_SHOULDER_RADIUS: f64 = 4.9;

/// Lays a C4 diagram out with the dot engine. `emit` is geometry-only (the jar
/// draws all text, sprites, legend and title itself), so this maps the
/// extracted graphviz placement onto native scene drawing in the reference
/// z-order: title → boundary frames (DFS pre-order) → elements → edges →
/// legend. No `SVEK_ENTITY_LIFT` applies: C4 boxes sit exactly on the node
/// centres.
pub(crate) fn layout<M: TextMeasurer>(
    model: &C4Diagram,
    title: Option<&str>,
    m: &crate::layout::text::TextLayout<'_, M>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let element_count = model.elements.len() + model.relations.len() + model.boundaries.len();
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
    // Node uids: element `shNNNN` uids in model order, then `zaentNNNN` uids
    // for endpoint boundaries only (declaration order). `PlacedGraph.nodes`
    // follows this order.
    let mut node_uids: Vec<String> = model
        .elements
        .iter()
        .enumerate()
        .map(|(index, _)| uid(allocation.element_colors[index]))
        .collect();
    let mut endpoint_boundaries: Vec<usize> = Vec::new();
    for index in 0..model.boundaries.len() {
        if boundary_is_endpoint(model, index) {
            endpoint_boundaries.push(index);
            node_uids.push(format!("zaent{:04}", model.boundaries[index].entity_id));
        }
    }
    let node_glyphs: Vec<bool> = node_uids
        .iter()
        .enumerate()
        .map(|(index, _)| index >= model.elements.len())
        .collect();
    let preorder = boundary_preorder(model);
    let cluster_frames: Vec<String> = preorder
        .iter()
        .map(|&index| format!("cluster{}", allocation.cluster_colors[index].0))
        .collect();
    let edge_order: Vec<usize> = model
        .relations
        .iter()
        .enumerate()
        .filter(|(_, relation)| relation_minlen(relation) == 0)
        .map(|(index, _)| index)
        .chain(
            model
                .relations
                .iter()
                .enumerate()
                .filter(|(_, relation)| relation_minlen(relation) == 1)
                .map(|(index, _)| index),
        )
        .collect();
    let mut zaent_slot: Vec<Option<usize>> = vec![None; model.boundaries.len()];
    for (slot, &index) in endpoint_boundaries.iter().enumerate() {
        zaent_slot[index] = Some(model.elements.len() + slot);
    }
    let dot_index = |endpoint: C4Endpoint| -> Result<usize, Diagnostic> {
        match endpoint {
            C4Endpoint::Element(index) => Ok(index),
            C4Endpoint::Boundary(index) => zaent_slot[index].ok_or_else(common::geometry_error),
        }
    };
    let mut edge_endpoints: Vec<(usize, usize)> = Vec::with_capacity(model.relations.len());
    for relation in &model.relations {
        let (start, end) = dot_endpoints(relation);
        edge_endpoints.push((dot_index(start)?, dot_index(end)?));
    }
    let placed = common::extract_placed(
        common::PlacedIdentity {
            node_uids: &node_uids,
            node_glyphs: &node_glyphs,
            cluster_frames: &cluster_frames,
            // Boundary frames are node-box ink (margin 7): the context frame
            // pins at x = 7.0.
            cluster_node_ink: true,
            rect_ink_inset: true,
            node_rect_ink: &model
                .elements
                .iter()
                .map(|element| element.shape == C4Shape::Box)
                .chain(std::iter::repeat_n(false, endpoint_boundaries.len()))
                .collect::<Vec<_>>(),
            edge_order: &edge_order,
            edge_endpoints: &edge_endpoints,
        },
        title,
        &value,
    )?;
    render(model, title, m, limits, &placed, &preorder)
}

fn render<M: TextMeasurer>(
    model: &C4Diagram,
    title: Option<&str>,
    m: &crate::layout::text::TextLayout<'_, M>,
    limits: &Limits,
    placed: &PlacedGraph,
    preorder: &[usize],
) -> Result<Scene, Diagnostic> {
    let mut scene = Scene::new(limits, m.presentation);
    let lf_max_x = compute_lf_max_x(model, m, placed)?;
    let lf_max_y = compute_lf_max_y(placed);
    if let Some(title) = title {
        // Pre-centred: the title sits at the jar's LF-centred x, not the final
        // canvas width, so `centre_titles` must skip it — while it still
        // carries `Owner::Title`, as the orthogonal path maps it.
        scene.with_precentred_title(|scene| draw_title(scene, m, title, lf_max_x))?;
    }
    for (index, &boundary) in preorder.iter().enumerate() {
        let bounds = placed.clusters[index].bounds;
        scene.with_owner(Owner::Group(index), |scene| {
            draw_boundary(scene, m, model, boundary, bounds)
        })?;
    }
    for (index, element) in model.elements.iter().enumerate() {
        let bounds = placed.nodes[index];
        scene.with_owner(Owner::Node(index), |scene| {
            draw_element(scene, m, model, element, bounds)
        })?;
    }
    for (index, relation) in model.relations.iter().enumerate() {
        let edge = &placed.edges[index];
        scene.with_owner(Owner::Edge(index), |scene| {
            draw_edge(scene, m, relation, edge, index)
        })?;
    }
    if model.legend {
        scene.with_owner(Owner::Legend, |scene| {
            draw_legend(scene, m, model, lf_max_x, lf_max_y)
        })?;
    }
    Ok(scene)
}

/// The layout frame's max X, mirroring the jar's `LimitFinder` over the
/// drawn ink: rects contribute `right − 1`, edge labels (wrapped in a 1 px
/// margin) contribute `widest line right + 1`, splines their max control
/// point, and arrowhead polygons `maxX + 10`. Database/Queue silhouettes are
/// paths, so they contribute their right edge.
fn compute_lf_max_x<M: TextMeasurer>(
    model: &C4Diagram,
    m: &crate::layout::text::TextLayout<'_, M>,
    placed: &PlacedGraph,
) -> Result<f64, Diagnostic> {
    // Fold from 0.0, not NEG_INFINITY: an element-less diagram (no nodes,
    // clusters or edges) must yield a finite 0.0, or `draw_title` would
    // compute an infinite x and `Scene::push` would reject it.
    let mut max_x: f64 = 0.0;
    for (index, node) in placed.nodes.iter().enumerate() {
        let is_silhouette = index < model.elements.len()
            && matches!(
                model.elements[index].shape,
                C4Shape::Database | C4Shape::Queue
            );
        let contribution = if is_silhouette {
            node.x + node.width
        } else {
            node.x + node.width - 1.0
        };
        max_x = max_x.max(contribution);
    }
    for cluster in &placed.clusters {
        max_x = max_x.max(cluster.bounds.x + cluster.bounds.width - 1.0);
    }
    for (index, edge) in placed.edges.iter().enumerate() {
        let Route::Spline { start, segments } = &edge.route else {
            return Err(common::geometry_error());
        };
        if segments.is_empty() {
            return Err(common::geometry_error());
        }
        let end_tip = segments.last().expect("non-empty segments")[2];
        let dir_end = unit(end_tip, segments.last().expect("non-empty segments")[1])?;
        let dir_start = unit(*start, segments.first().expect("non-empty segments")[0])?;
        let relation = &model.relations[index];
        max_x = max_x.max(start.x);
        for segment in segments {
            for point in segment {
                max_x = max_x.max(point.x);
            }
        }
        let at_start = arrow_at_start(relation);
        if at_start || relation.bidirectional {
            max_x = max_x.max(
                arrowhead_points(*start, dir_start)
                    .iter()
                    .map(|p| p.x)
                    .fold(f64::NEG_INFINITY, f64::max)
                    + 10.0,
            );
        }
        if !at_start || relation.bidirectional {
            max_x = max_x.max(
                arrowhead_points(end_tip, dir_end)
                    .iter()
                    .map(|p| p.x)
                    .fold(f64::NEG_INFINITY, f64::max)
                    + 10.0,
            );
        }
        if let Some(label) = edge.label
            && edge_table(relation).is_some()
        {
            let lines = edge_label_lines(m, relation)?;
            let wmax = lines.iter().map(|line| line.width).fold(0.0, f64::max);
            let lp_x = label.x + label.width / 2.0;
            let widest_right = lp_x - (wmax.trunc() / 2.0) + wmax;
            max_x = max_x.max(widest_right + 1.0);
        }
    }
    Ok(max_x)
}

/// The layout frame's max Y: the bottom of the lowest node or boundary frame
/// (probed: always a boundary frame bottom in the fixtures).
fn compute_lf_max_y(placed: &PlacedGraph) -> f64 {
    let node_max = placed
        .nodes
        .iter()
        .map(|node| node.y + node.height)
        .fold(0.0, f64::max);
    let cluster_max = placed
        .clusters
        .iter()
        .map(|cluster| cluster.bounds.y + cluster.bounds.height)
        .fold(0.0, f64::max);
    node_max.max(cluster_max)
}

/// Whether the arrowhead sits at the DOT start: the DOT edge was reversed
/// (`back`, or an Up/Left hint), so the DOT start is the model's `to`.
fn arrow_at_start(relation: &C4Relation) -> bool {
    relation.back
        || matches!(
            relation.hint,
            Some(crate::domain::c4::C4Direction::Up) | Some(crate::domain::c4::C4Direction::Left)
        )
}

fn unit(to: Point, from: Point) -> Result<Point, Diagnostic> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = (dx * dx + dy * dy).sqrt();
    if !(length.is_finite() && length > 1e-9) {
        return Err(common::geometry_error());
    }
    Ok(pt(dx / length, dy / length))
}

fn shift_point(p: Point, dir: Point, length: f64) -> Point {
    pt(p.x - dir.x * length, p.y - dir.y * length)
}

/// The three arrowhead points: tip, then the wings 8 back and 3 across.
fn arrowhead_points(tip: Point, dir: Point) -> [Point; 3] {
    let perp = pt(-dir.y, dir.x);
    let wing = |side: f64| {
        pt(
            tip.x - dir.x * ARROW_LENGTH + perp.x * side,
            tip.y - dir.y * ARROW_LENGTH + perp.y * side,
        )
    };
    [tip, wing(ARROW_HALF), wing(-ARROW_HALF)]
}

/// Trims the terminal ends by [`ARROW_LENGTH`] at marker ends (endpoint and
/// adjacent control point shifted by the same vector, as the jar's curve
/// keeps its shape). Returns the trimmed start point.
fn trim_8px(
    start: Point,
    segments: &mut [[Point; 3]],
    dir_start: Point,
    dir_end: Point,
    start_marker: bool,
    end_marker: bool,
) -> Point {
    let mut start = start;
    if start_marker {
        start = shift_point(start, dir_start, ARROW_LENGTH);
        segments.first_mut().expect("non-empty segments")[0] =
            shift_point(segments[0][0], dir_start, ARROW_LENGTH);
    }
    if end_marker {
        let mut end = segments.last_mut().expect("non-empty segments")[2];
        end = shift_point(end, dir_end, ARROW_LENGTH);
        segments.last_mut().expect("non-empty segments")[1] = shift_point(
            segments.last().expect("non-empty segments")[1],
            dir_end,
            ARROW_LENGTH,
        );
        segments.last_mut().expect("non-empty segments")[2] = end;
    }
    start
}

/// A text line's font size, weight, slant and colour.
#[derive(Clone, Copy)]
struct TextSpec {
    size: f64,
    weight: FontWeight,
    style: FontStyle,
    color: &'static str,
}

/// A single text run with an explicit colour; the size comes from the
/// `m.role(size)` layout it is drawn or measured with.
fn run_at(text: &str, spec: TextSpec) -> Run {
    Run {
        text: text.into(),
        size_scale: 1.0,
        weight: spec.weight,
        style: spec.style,
        color: Some(spec.color.into()),
    }
}

fn measure_with<M: TextMeasurer>(
    m: &crate::layout::text::TextLayout<'_, M>,
    spec: TextSpec,
    text: &str,
) -> Result<crate::domain::scene::TextMetrics, Diagnostic> {
    text::measure_run(&m.role(spec.size), &run_at(text, spec))
}

/// Draws one line as word + nbsp atoms, centred on `center_x` at `baseline`.
fn draw_word_split_line<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    text: &str,
    spec: TextSpec,
    center_x: f64,
    baseline: f64,
) -> Result<(), Diagnostic> {
    let mut atoms: Vec<String> = Vec::new();
    for (index, word) in text.split(' ').enumerate() {
        if index > 0 {
            atoms.push("\u{a0}".into());
        }
        atoms.push(word.to_string());
    }
    let mut widths: Vec<f64> = Vec::with_capacity(atoms.len());
    let mut total = 0.0;
    for atom in &atoms {
        let metrics = measure_with(m, spec, atom)?;
        widths.push(metrics.width);
        total += metrics.width;
    }
    let mut x = center_x - total / 2.0;
    for (atom, width) in atoms.iter().zip(&widths) {
        let metrics = measure_with(m, spec, atom)?;
        text::draw_run(
            scene,
            &m.role(spec.size),
            &run_at(atom, spec),
            x,
            baseline - metrics.ascent,
        )?;
        x += *width;
    }
    Ok(())
}

/// Draws a single-text line at `x`, with its baseline at `baseline`.
fn draw_single_line<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    text: &str,
    spec: TextSpec,
    x: f64,
    baseline: f64,
) -> Result<(), Diagnostic> {
    let metrics = measure_with(m, spec, text)?;
    text::draw_run(
        scene,
        &m.role(spec.size),
        &run_at(text, spec),
        x,
        baseline - metrics.ascent,
    )?;
    Ok(())
}

/// The diagram title: bold at the base size, centred on the layout frame
/// (`x = (LF_maxX + 9 − tw) / 2 − 0.5`), first baseline [`TITLE_BASELINE`].
fn draw_title<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    title: &str,
    lf_max_x: f64,
) -> Result<(), Diagnostic> {
    let mut baseline = common::TITLE_BASELINE;
    let mut previous: Option<crate::domain::scene::TextMetrics> = None;
    let spec = TextSpec {
        size: 14.0,
        weight: FontWeight::Bold,
        style: FontStyle::Normal,
        color: "#000000",
    };
    for (index, line) in title.split('\n').enumerate() {
        if index > 0
            && let Some(prev) = previous
        {
            baseline += prev.ascent + prev.descent + 4.0;
        }
        let metrics = measure_with(m, spec, line)?;
        // Clamp at 0: on an element-less diagram `lf_max_x` is 0 and a title
        // wider than 9 px would otherwise compute a negative x.
        let x = ((lf_max_x + 9.0 - metrics.width) / 2.0 - 0.5).max(0.0);
        text::draw_run(
            scene,
            &m.role(spec.size),
            &run_at(line, spec),
            x,
            baseline - metrics.ascent,
        )?;
        previous = Some(metrics);
    }
    Ok(())
}

/// A boundary frame and its header (label + technology line; the reserved
/// «…» stereotypes are never drawn).
fn draw_boundary<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    model: &C4Diagram,
    index: usize,
    bounds: Bounds,
) -> Result<(), Diagnostic> {
    let boundary = &model.boundaries[index];
    let typed = !matches!(boundary.kind, C4BoundaryKind::Generic(_));
    match boundary.kind {
        C4BoundaryKind::Generic(_) => {
            scene.push(Primitive::RoundedRect {
                bounds,
                fill: "none".into(),
                role: "c4-boundary".into(),
                radius: 2.5,
            })?;
        }
        _ => {
            scene.rect(bounds, "none", "c4-boundary")?;
        }
    }
    let n_stereo = if model.hide_stereotype {
        0
    } else if typed {
        2
    } else {
        1
    };
    let baseline = bounds.y + BOUNDARY_HEADER_OFFSET + BOUNDARY_STEREO_STEP * n_stereo as f64;
    let center_x = bounds.x + bounds.width / 2.0;
    draw_word_split_line(
        scene,
        m,
        &boundary.label,
        TextSpec {
            size: 16.0,
            weight: FontWeight::Bold,
            style: FontStyle::Normal,
            color: "#444444",
        },
        center_x,
        baseline,
    )?;
    if let Some(techn) = boundary_techn(&boundary.kind) {
        let techn_spec = TextSpec {
            size: 12.0,
            weight: FontWeight::Bold,
            style: FontStyle::Normal,
            color: "#444444",
        };
        let techn_width = measure_with(m, techn_spec, &techn)?.width;
        draw_single_line(
            scene,
            m,
            &techn,
            techn_spec,
            center_x - techn_width / 2.0,
            baseline + BOUNDARY_TECHN_OFFSET,
        )?;
    }
    Ok(())
}

/// The C4 palette fill for an element (external kinds keep distinct fills).
fn palette_fill(kind: C4ElementKind, external: bool) -> &'static str {
    match (external, kind) {
        (false, C4ElementKind::Person) => "#08427B",
        (false, C4ElementKind::System) => "#1168BD",
        (false, C4ElementKind::Container) => "#438DD5",
        (false, C4ElementKind::Component) => "#85BBF0",
        (true, C4ElementKind::Person) => "#686868",
        (true, C4ElementKind::System) => "#999",
        (true, C4ElementKind::Container) => "#B3B3B3",
        (true, C4ElementKind::Component) => "#CCC",
    }
}

/// Element text colour: Component (internal and external) is black, the
/// rest white.
fn element_text_color(kind: C4ElementKind) -> &'static str {
    if kind == C4ElementKind::Component {
        "#000000"
    } else {
        "#FFFFFF"
    }
}

fn arc(center: Point, rx: f64, ry: f64, from: f64, to: f64) -> impl Iterator<Item = Point> {
    const ARC_STEPS: usize = 16;
    (0..=ARC_STEPS).map(move |i| {
        let t = from + (to - from) * i as f64 / ARC_STEPS as f64;
        pt(center.x + rx * t.cos(), center.y + ry * t.sin())
    })
}

fn draw_element<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    model: &C4Diagram,
    element: &C4Element,
    bounds: Bounds,
) -> Result<(), Diagnostic> {
    let fill = palette_fill(element.kind, element.external).to_string();
    let cap = match element.shape {
        C4Shape::Database => DATABASE_CAP,
        C4Shape::Queue => QUEUE_CAP,
        C4Shape::Box => 0.0,
    };
    match element.shape {
        C4Shape::Box => {
            scene.rect(bounds, &fill, "c4-element")?;
        }
        C4Shape::Database => {
            let a = bounds.width / 2.0;
            let cx = bounds.x + a;
            let top = pt(cx, bounds.y + cap);
            let bottom = pt(cx, bounds.y + bounds.height - cap);
            let mut points: Vec<Point> = arc(bottom, a, cap, std::f64::consts::PI, 0.0).collect();
            points.extend(arc(top, a, cap, 0.0, -std::f64::consts::PI));
            scene.push(Primitive::Polygon { points, fill })?;
            scene.line(arc(top, a, cap, std::f64::consts::PI, 0.0).collect(), false)?;
        }
        C4Shape::Queue => {
            let half = bounds.height / 2.0;
            let cy = bounds.y + half;
            let left = pt(bounds.x + cap, cy);
            let right = pt(bounds.x + bounds.width - cap, cy);
            let mut points: Vec<Point> = arc(
                left,
                cap,
                half,
                1.5 * std::f64::consts::PI,
                0.5 * std::f64::consts::PI,
            )
            .collect();
            points.extend(arc(
                right,
                cap,
                half,
                0.5 * std::f64::consts::PI,
                -0.5 * std::f64::consts::PI,
            ));
            scene.push(Primitive::Polygon { points, fill })?;
            scene.line(
                arc(
                    right,
                    cap,
                    half,
                    1.5 * std::f64::consts::PI,
                    0.5 * std::f64::consts::PI,
                )
                .collect(),
                false,
            )?;
        }
    }
    if element.kind == C4ElementKind::Person {
        let center_x = bounds.x + bounds.width / 2.0;
        let sprite_x = center_x - SPRITE_SIZE / 2.0 + SPRITE_X_OFFSET;
        // The sprite sits directly below the inset when the «person»
        // caption is hidden (hide_stereotype), and one caption line lower
        // when the caption is shown (probed: c4-context staff sprite at
        // box_top + 10; captioned c4-person sprite at box_top + 10 +
        // line_height(12)).
        let sprite_y = bounds.y
            + ELEMENT_INSET_BOX
            + if model.hide_stereotype {
                0.0
            } else {
                line_height(12.0)
            };
        draw_person_glyph(scene, sprite_x, sprite_y, SPRITE_SIZE)?;
    }
    draw_element_text(scene, m, model, element, bounds)
}

/// The native person glyph (head + shoulders) in a `size`×`size` sprite box.
fn draw_person_glyph(
    scene: &mut Scene,
    sprite_x: f64,
    sprite_y: f64,
    size: f64,
) -> Result<(), Diagnostic> {
    let scale = size / SPRITE_SIZE;
    scene.push(Primitive::Ellipse {
        bounds: Bounds {
            x: sprite_x + GLYPH_HEAD_X * scale,
            y: sprite_y + GLYPH_HEAD_Y * scale,
            width: GLYPH_HEAD_SIZE * scale,
            height: GLYPH_HEAD_SIZE * scale,
        },
        fill: "#FFFFFF".into(),
    })?;
    scene.push(Primitive::RoundedRect {
        bounds: Bounds {
            x: sprite_x + GLYPH_SHOULDER_X * scale,
            y: sprite_y + GLYPH_SHOULDER_Y * scale,
            width: GLYPH_SHOULDER_W * scale,
            height: GLYPH_SHOULDER_H * scale,
        },
        fill: "#FFFFFF".into(),
        role: "c4-glyph".into(),
        radius: GLYPH_SHOULDER_RADIUS * scale,
    })
}

/// One element text line with its font size and weight/style.
struct ElementLine {
    text: String,
    size: f64,
    weight: FontWeight,
    style: FontStyle,
    /// The empty description separator: a single nbsp@14 atom.
    separator: bool,
}

fn draw_element_text<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    model: &C4Diagram,
    element: &C4Element,
    bounds: Bounds,
) -> Result<(), Diagnostic> {
    let lines = element_lines(element, model.hide_stereotype);
    let mut draw_lines: Vec<ElementLine> = Vec::new();
    if let Some(caption) = &lines.caption {
        draw_lines.push(ElementLine {
            text: caption.clone(),
            size: 12.0,
            weight: FontWeight::Regular,
            style: FontStyle::Italic,
            separator: false,
        });
    }
    for label in &lines.labels {
        draw_lines.push(ElementLine {
            text: label.clone(),
            size: 16.0,
            weight: FontWeight::Bold,
            style: FontStyle::Normal,
            separator: false,
        });
    }
    if let Some(techn) = &lines.techn {
        draw_lines.push(ElementLine {
            text: techn.clone(),
            size: 12.0,
            weight: FontWeight::Regular,
            style: FontStyle::Italic,
            separator: false,
        });
    }
    if !lines.descr.is_empty() {
        draw_lines.push(ElementLine {
            text: String::new(),
            size: 14.0,
            weight: FontWeight::Regular,
            style: FontStyle::Normal,
            separator: true,
        });
        for descr in &lines.descr {
            draw_lines.push(ElementLine {
                text: descr.clone(),
                size: 14.0,
                weight: FontWeight::Regular,
                style: FontStyle::Normal,
                separator: false,
            });
        }
    }
    let inset = match element.shape {
        C4Shape::Box => ELEMENT_INSET_BOX,
        C4Shape::Queue => ELEMENT_INSET_QUEUE,
        C4Shape::Database => ELEMENT_INSET_DATABASE,
    };
    // Queue text is centred a cap-width left of the box centre (probed);
    // Box and Database text centre on the box.
    let center_x = bounds.x + bounds.width / 2.0
        - if element.shape == C4Shape::Queue {
            QUEUE_CAP
        } else {
            0.0
        };
    let color = element_text_color(element.kind);
    let is_person = element.kind == C4ElementKind::Person;
    let mut baseline: Option<f64> = None;
    for (index, line) in draw_lines.iter().enumerate() {
        let next_baseline = match baseline {
            None => {
                // First line: inset below the box top, plus the person band
                // when no caption reserves it (caption → label inserts the
                // band below instead).
                let mut top = bounds.y + inset;
                if is_person && lines.caption.is_none() {
                    top += PERSON_BAND;
                }
                top + common::jar_ascent(line.size)
            }
            Some(prev) => {
                let prev_line = &draw_lines[index - 1];
                let mut step = common::jar_descent(prev_line.size) + common::jar_ascent(line.size);
                if is_person && prev_line.size == 12.0 && line.size == 16.0 {
                    // caption → first label: the person band sits between.
                    step += PERSON_BAND;
                }
                prev + step
            }
        };
        baseline = Some(next_baseline);
        let spec = TextSpec {
            size: if line.separator { 14.0 } else { line.size },
            weight: line.weight,
            style: line.style,
            color,
        };
        if line.separator {
            let nbsp = "\u{a0}";
            let metrics = measure_with(m, spec, nbsp)?;
            text::draw_run(
                scene,
                &m.role(spec.size),
                &run_at(nbsp, spec),
                center_x - metrics.width / 2.0,
                next_baseline - metrics.ascent,
            )?;
        } else {
            draw_word_split_line(scene, m, &line.text, spec, center_x, next_baseline)?;
        }
    }
    Ok(())
}

/// One edge label line. Label lines are word-split; technology and
/// description lines are single text runs.
struct EdgeLabelLine {
    text: String,
    size: f64,
    weight: FontWeight,
    style: FontStyle,
    split_words: bool,
    /// The empty description separator: a single nbsp@14 atom.
    separator: bool,
    width: f64,
}

fn edge_label_lines<M: TextMeasurer>(
    m: &crate::layout::text::TextLayout<'_, M>,
    relation: &C4Relation,
) -> Result<Vec<EdgeLabelLine>, Diagnostic> {
    let mut lines: Vec<EdgeLabelLine> = Vec::new();
    let label_spec = TextSpec {
        size: 12.0,
        weight: FontWeight::Bold,
        style: FontStyle::Normal,
        color: "#666666",
    };
    for line in wrap_pixels(
        &relation.label,
        WRAP_WIDTH,
        |s| font_metrics::measure_bold(s, 12.0).width,
        font_metrics::measure_bold("\u{a0}", 12.0).width,
    ) {
        let width = measure_with(m, label_spec, &line)?.width;
        lines.push(EdgeLabelLine {
            text: line,
            size: 12.0,
            weight: FontWeight::Bold,
            style: FontStyle::Normal,
            split_words: true,
            separator: false,
            width,
        });
    }
    if let Some(techn) = &relation.technology {
        let techn_spec = TextSpec {
            size: 12.0,
            weight: FontWeight::Regular,
            style: FontStyle::Italic,
            color: "#666666",
        };
        for line in wrap_pixels(
            &format!("[{techn}]"),
            WRAP_WIDTH,
            |s| font_metrics::measure_italic(s, 12.0).width,
            font_metrics::measure_italic("\u{a0}", 12.0).width,
        ) {
            let width = measure_with(m, techn_spec, &line)?.width;
            lines.push(EdgeLabelLine {
                text: line,
                size: 12.0,
                weight: FontWeight::Regular,
                style: FontStyle::Italic,
                // Word-split atoms (probed: c4-edge-wrap reference draws
                // each word as its own <text>).
                split_words: true,
                separator: false,
                width,
            });
        }
    }
    if let Some(descr) = &relation.description {
        lines.push(EdgeLabelLine {
            text: String::new(),
            size: 14.0,
            weight: FontWeight::Regular,
            style: FontStyle::Normal,
            split_words: false,
            separator: true,
            width: 0.0,
        });
        let descr_spec = TextSpec {
            size: 12.0,
            weight: FontWeight::Regular,
            style: FontStyle::Normal,
            color: "#666666",
        };
        for line in wrap_chars(descr, EDGE_DESCR_CHARS) {
            let width = measure_with(m, descr_spec, &line)?.width;
            lines.push(EdgeLabelLine {
                text: line,
                size: 12.0,
                weight: FontWeight::Regular,
                style: FontStyle::Normal,
                // Word-split atoms (probed: c4-edge-wrap reference draws
                // each word as its own <text>).
                split_words: true,
                separator: false,
                width,
            });
        }
    }
    Ok(lines)
}

fn draw_edge<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    relation: &C4Relation,
    edge: &crate::layout::geometry::PlacedEdge,
    index: usize,
) -> Result<(), Diagnostic> {
    let Route::Spline { start, segments } = &edge.route else {
        return Err(common::geometry_error());
    };
    if segments.is_empty() {
        return Err(common::geometry_error());
    }
    let start_tip = *start;
    let end_tip = segments.last().expect("non-empty segments")[2];
    let dir_start = unit(start_tip, segments.first().expect("non-empty segments")[0])?;
    let dir_end = unit(end_tip, segments.last().expect("non-empty segments")[1])?;
    let at_start = arrow_at_start(relation);
    let start_marker = at_start || relation.bidirectional;
    let end_marker = !at_start || relation.bidirectional;
    let mut trimmed = segments.clone();
    let trimmed_start = trim_8px(
        start_tip,
        &mut trimmed,
        dir_start,
        dir_end,
        start_marker,
        end_marker,
    );
    scene.push(Primitive::Bezier {
        start: trimmed_start,
        segments: trimmed,
        dashed: false,
    })?;
    if start_marker {
        scene.push(Primitive::Polygon {
            points: arrowhead_points(start_tip, dir_start).to_vec(),
            fill: "#666666".into(),
        })?;
    }
    if end_marker {
        scene.push(Primitive::Polygon {
            points: arrowhead_points(end_tip, dir_end).to_vec(),
            fill: "#666666".into(),
        })?;
    }
    if let Some(label) = edge.label
        && edge_table(relation).is_some()
    {
        let lines = edge_label_lines(m, relation)?;
        let wmax = lines.iter().map(|line| line.width).fold(0.0, f64::max);
        let lp_x = label.x + label.width / 2.0;
        let center_x = lp_x + (wmax - wmax.trunc()) / 2.0;
        // The first line is always a @12 bold label line (possibly
        // empty); its jar ascent sets the first baseline.
        if lines.is_empty() {
            return Ok(());
        }
        let first_ascent = common::jar_ascent(12.0);
        let mut baseline = label.y + EDGE_LABEL_MARGIN + first_ascent;
        let step = line_height(12.0);
        scene.with_owner(Owner::EdgeLabel(index), |scene| {
            for line in &lines {
                let spec = TextSpec {
                    size: if line.separator { 14.0 } else { line.size },
                    weight: line.weight,
                    style: line.style,
                    color: "#666666",
                };
                if line.separator {
                    let nbsp = "\u{a0}";
                    let metrics = measure_with(m, spec, nbsp)?;
                    text::draw_run(
                        scene,
                        &m.role(spec.size),
                        &run_at(nbsp, spec),
                        center_x - metrics.width / 2.0,
                        baseline - metrics.ascent,
                    )?;
                } else if line.split_words {
                    draw_word_split_line(scene, m, &line.text, spec, center_x, baseline)?;
                } else if !line.text.is_empty() {
                    draw_single_line(
                        scene,
                        m,
                        &line.text,
                        spec,
                        center_x - line.width / 2.0,
                        baseline,
                    )?;
                }
                baseline += step;
            }
            Ok(())
        })?;
    }
    Ok(())
}

/// One legend row: its rect fill (if any), swatch fill, name, name colour,
/// and whether a person sprite precedes the name.
struct LegendRow {
    rect_fill: Option<&'static str>,
    swatch_fill: &'static str,
    name: String,
    name_color: &'static str,
    person: bool,
}

fn draw_legend<M: TextMeasurer>(
    scene: &mut Scene,
    m: &crate::layout::text::TextLayout<'_, M>,
    model: &C4Diagram,
    lf_max_x: f64,
    lf_max_y: f64,
) -> Result<(), Diagnostic> {
    let mut rows: Vec<LegendRow> = Vec::new();
    // Internal kinds present, in fixed order.
    for (kind, external) in [
        (C4ElementKind::Person, false),
        (C4ElementKind::System, false),
        (C4ElementKind::Container, false),
        (C4ElementKind::Component, false),
    ] {
        if model
            .elements
            .iter()
            .any(|e| e.kind == kind && e.external == external)
        {
            rows.push(LegendRow {
                rect_fill: Some(palette_fill(kind, external)),
                swatch_fill: legend_swatch_fill(kind, external),
                name: kind_name(kind).to_string(),
                name_color: if kind == C4ElementKind::Component {
                    "#000000"
                } else {
                    "#FFFFFF"
                },
                person: kind == C4ElementKind::Person,
            });
        }
    }
    // External kinds present, in fixed order.
    for (kind, external) in [
        (C4ElementKind::Person, true),
        (C4ElementKind::System, true),
        (C4ElementKind::Container, true),
        (C4ElementKind::Component, true),
    ] {
        if model
            .elements
            .iter()
            .any(|e| e.kind == kind && e.external == external)
        {
            rows.push(LegendRow {
                rect_fill: Some(palette_fill(kind, external)),
                swatch_fill: legend_swatch_fill(kind, external),
                name: format!("external {}", kind_name(kind)),
                name_color: if kind == C4ElementKind::Component {
                    "#000000"
                } else {
                    "#FFFFFF"
                },
                person: kind == C4ElementKind::Person,
            });
        }
    }
    // Boundary kinds in declaration order (first occurrence wins).
    let mut seen: Vec<String> = Vec::new();
    for boundary in &model.boundaries {
        let name = match &boundary.kind {
            C4BoundaryKind::Enterprise => "enterprise boundary".to_string(),
            C4BoundaryKind::System => "system boundary".to_string(),
            C4BoundaryKind::Container => "container boundary".to_string(),
            C4BoundaryKind::Generic(_) => "boundary".to_string(),
        };
        if seen.contains(&name) {
            continue;
        }
        seen.push(name.clone());
        rows.push(LegendRow {
            rect_fill: None,
            swatch_fill: "#444444",
            name,
            name_color: "#444444",
            person: false,
        });
    }
    let regular14 = |color: &'static str| TextSpec {
        size: 14.0,
        weight: FontWeight::Regular,
        style: FontStyle::Normal,
        color,
    };
    let bold14 = |color: &'static str| TextSpec {
        size: 14.0,
        weight: FontWeight::Bold,
        style: FontStyle::Normal,
        color,
    };
    // Content width: the widest (name_offset + name width) plus two nbsp widths.
    let nbsp14 = measure_with(m, regular14("#FFFFFF"), "\u{a0}")?.width;
    let mut content_w: f64 = 0.0;
    for row in &rows {
        let name_width = measure_with(m, regular14(row.name_color), &row.name)?.width;
        let offset = if row.person {
            LEGEND_PERSON_NAME_OFFSET
        } else {
            LEGEND_OTHER_NAME_OFFSET
        };
        content_w = content_w.max(offset + name_width);
    }
    let content_w = content_w + 2.0 * nbsp14;
    let lf_width = lf_max_x - 6.0;
    let lx = lf_width - content_w - 3.0;
    // Header row.
    let mut row_top = lf_max_y + LEGEND_TOP_GAP;
    scene.rect(
        Bounds {
            x: lx,
            y: row_top,
            width: content_w,
            height: LEGEND_ROW_HEIGHT,
        },
        "none",
        "c4-legend-row",
    )?;
    let header_baseline = row_top + LEGEND_BASELINE_OFFSET;
    draw_single_line(scene, m, "Legend", bold14("#000000"), lx, header_baseline)?;
    let legend_w = measure_with(m, bold14("#000000"), "Legend")?.width;
    draw_single_line(
        scene,
        m,
        "\u{a0}",
        regular14("#FFFFFF"),
        lx + legend_w + nbsp14,
        header_baseline,
    )?;
    row_top += LEGEND_ROW_HEIGHT;
    for row in &rows {
        scene.rect(
            Bounds {
                x: lx,
                y: row_top,
                width: content_w,
                height: LEGEND_ROW_HEIGHT,
            },
            row.rect_fill.unwrap_or("none"),
            "c4-legend-row",
        )?;
        let baseline = row_top + LEGEND_BASELINE_OFFSET;
        draw_single_line(
            scene,
            m,
            "▯",
            regular14(row.swatch_fill),
            lx + nbsp14,
            baseline,
        )?;
        draw_single_line(
            scene,
            m,
            "\u{a0}",
            regular14("#FFFFFF"),
            lx + nbsp14 + LEGEND_SWATCH_WIDTH,
            baseline,
        )?;
        if row.person {
            draw_person_glyph(
                scene,
                lx + LEGEND_PERSON_SPRITE_X,
                row_top + LEGEND_PERSON_SPRITE_Y,
                LEGEND_PERSON_SPRITE_SIZE,
            )?;
            draw_single_line(
                scene,
                m,
                &row.name,
                regular14(row.name_color),
                lx + LEGEND_PERSON_NAME_OFFSET,
                baseline,
            )?;
        } else {
            draw_single_line(
                scene,
                m,
                &row.name,
                regular14(row.name_color),
                lx + LEGEND_OTHER_NAME_OFFSET,
                baseline,
            )?;
        }
        let name_x = if row.person {
            lx + LEGEND_PERSON_NAME_OFFSET
        } else {
            lx + LEGEND_OTHER_NAME_OFFSET
        };
        let name_width = measure_with(m, regular14(row.name_color), &row.name)?.width;
        draw_single_line(
            scene,
            m,
            "\u{a0}",
            regular14("#FFFFFF"),
            name_x + name_width,
            baseline,
        )?;
        row_top += LEGEND_ROW_HEIGHT;
    }
    Ok(())
}

fn legend_swatch_fill(kind: C4ElementKind, external: bool) -> &'static str {
    match (external, kind) {
        (false, C4ElementKind::Person) => "#073B6F",
        (false, C4ElementKind::System) | (false, C4ElementKind::Container) => "#3C7FC0",
        (false, C4ElementKind::Component) => "#78A8D8",
        (true, C4ElementKind::Person) | (true, C4ElementKind::System) => "#8A8A8A",
        (true, C4ElementKind::Container) => "#A6A6A6",
        (true, C4ElementKind::Component) => "#BFBFBF",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SourceSpan;
    use crate::domain::c4::{C4Boundary, C4Element, C4Relation};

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

    fn element(alias: &str, kind: C4ElementKind, boundary: Option<usize>) -> C4Element {
        C4Element {
            alias: alias.to_string(),
            kind,
            shape: C4Shape::Box,
            external: false,
            label: alias.to_string(),
            technology: None,
            description: None,
            boundary,
            span: span(),
            context: Vec::new(),
        }
    }

    fn boundary(
        alias: &str,
        kind: C4BoundaryKind,
        parent: Option<usize>,
        entity_id: usize,
    ) -> C4Boundary {
        C4Boundary {
            alias: alias.to_string(),
            label: alias.to_string(),
            kind,
            parent,
            entity_id,
            span: span(),
            context: Vec::new(),
        }
    }

    fn relation(from: C4Endpoint, to: C4Endpoint) -> C4Relation {
        C4Relation {
            from,
            to,
            back: false,
            bidirectional: false,
            label: String::new(),
            technology: None,
            description: None,
            hint: None,
            span: span(),
            context: Vec::new(),
        }
    }

    /// Every acceptance fixture's emitted DOT, after `normalize_dot`, must be
    /// byte-for-byte identical to the pinned reference `.dot` (which has no trailing
    /// newline, matching `emit`).
    #[test]
    fn c4_fixture_dot_equality() {
        use crate::adapters::memory::DenyIncludes;
        use crate::layout::dot_engine::normalize_dot;
        use crate::{Diagram, Options, Pipeline, SourceDocument};
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/dot-engine");
        for name in [
            "c4-person",
            "c4-context",
            "c4-back-birel",
            "c4-nested-boundaries",
            "c4-container-example",
            "c4-component-example",
            "c4-container",
            "c4-component",
            "c4-system",
            "c4-legend",
            "c4-edge-wrap",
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
            let Diagram::C4(diagram) = &validated.diagrams()[0].model else {
                panic!("{name} is not a C4 diagram");
            };
            let expected = std::fs::read_to_string(format!("{dir}/{name}.dot")).unwrap();
            assert_eq!(
                normalize_dot(&emit(diagram, FONT_SIZE).unwrap()),
                normalize_dot(&expected),
                "{name}: emitted DOT differs from reference"
            );
        }
    }

    /// Boundary allocation/emission traverse the tree with explicit stacks, so a
    /// 256 KB stack handles a 10,000-deep boundary chain without overflow.
    #[test]
    fn emit_many_nested_boundaries_is_iterative() {
        let worker = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let depth: usize = 10_000;
                let diagram = C4Diagram {
                    elements: vec![element("U0", C4ElementKind::Person, Some(depth - 1))],
                    boundaries: (0..depth)
                        .map(|k| {
                            boundary(
                                &format!("B{k}"),
                                C4BoundaryKind::Generic(String::new()),
                                if k == 0 { None } else { Some(k - 1) },
                                k + 1,
                            )
                        })
                        .collect(),
                    relations: vec![relation(C4Endpoint::Element(0), C4Endpoint::Boundary(0))],
                    legend: false,
                    hide_stereotype: false,
                };
                let dot = emit(&diagram, FONT_SIZE).unwrap();
                // Each boundary emits p0 + actual + p1 subgraphs; the endpoint boundary
                // (target of the relation) additionally emits the `a` wrapper and `i`.
                assert_eq!(dot.matches("subgraph cluster").count(), 3 * (depth - 1) + 5);
                assert!(dot.ends_with("\n}"));
            })
            .unwrap();
        worker.join().expect("no stack overflow");
    }

    #[test]
    fn emit_rejects_non_default_font_size() {
        let diagram = C4Diagram {
            elements: vec![element("A", C4ElementKind::Person, None)],
            boundaries: Vec::new(),
            relations: Vec::new(),
            legend: false,
            hide_stereotype: false,
        };
        for font_size in [13.0, 15.0, 16.0, 20.0] {
            let error = emit(&diagram, font_size).expect_err("must reject");
            assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
        }
        assert!(emit(&diagram, FONT_SIZE).is_ok());
    }

    /// Pinned from c4-person.dot: Customer is 94.68 × 142.13 (caption + label + empty +
    /// description lines, person band, Box +20); Courier's caption drives its width.
    #[test]
    fn emit_element_dimensions_match_pinned_fixture() {
        let mut customer = element("customer", C4ElementKind::Person, None);
        customer.label = "Customer".into();
        customer.description = Some("Shopper".into());
        let mut courier = element("courier", C4ElementKind::Person, None);
        courier.label = "Courier".into();
        courier.description = Some("Delivers".into());
        courier.external = true;
        let diagram = C4Diagram {
            elements: vec![customer, courier],
            boundaries: Vec::new(),
            relations: Vec::new(),
            legend: false,
            hide_stereotype: false,
        };
        let dot = emit(&diagram, FONT_SIZE).unwrap();
        assert!(dot.contains("width=1.314996,height=1.974025"), "{dot}");
        assert!(dot.contains("width=1.686171,height=1.974025"), "{dot}");
    }

    /// c4-back-birel: colors are allocated in model order (Notifies 9-12, Syncs 13-16,
    /// Polls 17-20) even though the `minlen=0` edge prints first, and `Rel_Back`/
    /// `Rel_Back_Neighbor` reverse the DOT direction.
    #[test]
    fn emit_back_birel_color_order() {
        // After the frontend swaps `Rel_Back`/`Rel_Back_Neighbor` endpoints:
        // Rel_Back(alpha, beta) → from=beta to=alpha, BiRel(beta, gamma),
        // Rel_Back_Neighbor(gamma, alpha) → from=alpha to=gamma, Neighbor hint.
        let mut diagram = C4Diagram {
            elements: vec![
                element("alpha", C4ElementKind::System, None),
                element("beta", C4ElementKind::System, None),
                element("gamma", C4ElementKind::System, None),
            ],
            boundaries: Vec::new(),
            relations: Vec::new(),
            legend: false,
            hide_stereotype: false,
        };
        let mut back = relation(C4Endpoint::Element(1), C4Endpoint::Element(0));
        back.back = true;
        back.label = "Notifies".into();
        back.technology = Some("Webhook".into());
        let mut birel = relation(C4Endpoint::Element(1), C4Endpoint::Element(2));
        birel.bidirectional = true;
        birel.label = "Syncs".into();
        birel.technology = Some("gRPC".into());
        let mut neighbor = relation(C4Endpoint::Element(0), C4Endpoint::Element(2));
        neighbor.back = true;
        neighbor.hint = Some(crate::domain::c4::C4Direction::Neighbor);
        neighbor.label = "Polls".into();
        diagram.relations = vec![back, birel, neighbor];
        let dot = emit(&diagram, FONT_SIZE).unwrap();
        // The `minlen=0` edge (gamma→alpha, reversed) prints before the nodes.
        let header = "searchsize=500;\n";
        let after_header = &dot[dot.find(header).unwrap() + header.len()..];
        assert!(
            after_header.starts_with(
                "sh0008->sh0006[arrowtail=none,arrowhead=none,minlen=0,color=\"#000011\""
            ),
            "{dot}"
        );
        // Nodes in source order, then `minlen=1` edges in model order.
        let alpha = dot.find("sh0006 [shape=rect").expect("alpha node");
        let notifies = dot
            .find("sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000009\"")
            .expect("Notifies edge");
        let syncs = dot
            .find("sh0007->sh0008[arrowtail=none,arrowhead=none,minlen=1,color=\"#00000D\"")
            .expect("Syncs edge");
        assert!(alpha < notifies && notifies < syncs, "{dot}");
    }
}
