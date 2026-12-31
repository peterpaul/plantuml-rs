//! svek class-box DOT emission: reproduces the pinned reference jar's `svek.dot`
//! string for class diagrams so `graphviz-pure` yields PlantUML-exact geometry.
//!
//! Every formula in this module was probed against the pinned jar and recorded in
//! `tests/reference/dot-engine/EVIDENCE.md` ("Task 6 findings"). The emitter follows
//! the jar's structure exactly: root cluster color reservation, package cluster
//! allocation (cluster colors, direct leaves, nested packages), unpackaged root nodes,
//! then edges in `getOrderedLinks` order with four colors each.
//!
//! Known gaps (recorded in EVIDENCE.md): member-line URLs are stripped conservatively
//! (the full `UrlBuilder` grammar is not reproduced); guillemet normalization is
//! identity; only the default diagram font size (14) is reproduced — explicit
//! non-default sizes are rejected with `UnsupportedFeature` rather than emitted as a
//! silently different layout (see [`DEFAULT_FONT_SIZE`]).

use crate::domain::model::{ClassDiagram, ClassNode, ClassRelation, GraphDirection, RelationKind};
use crate::domain::scene::pt;
use crate::layout::geometry::{PlacedCluster, PlacedEdge, PlacedGraph, Route};
use crate::layout::{font_metrics, text};
use crate::{
    Bounds, Diagnostic, DiagnosticCode, EdgeEnd, Limits, Owner, Point, Primitive, Scene,
    TextMeasurer,
};

/// The only diagram font size this emitter reproduces, equal to the resolved default
/// (`Presentation::default().font_size`). The native width table is linear and calibrated
/// at 14; probed against the reference jar, its AWT rasterization deviates from that table
/// at other explicit sizes (±2 px node width at 13/14/20), so emitting any other size would
/// be a silently different layout. `emit` therefore rejects them (spec: a construct whose
/// DOT cannot be reproduced must raise `UnsupportedFeature`).
const DEFAULT_FONT_SIZE: f64 = 14.0;

/// Edge-label font size. The jar's arrow style carries an implicit `FontSize` default of
/// 13 that applies while the diagram font size is the default (14). Since `emit` rejects
/// non-default diagram font sizes (see [`DEFAULT_FONT_SIZE`]), 13 is the only label size
/// ever emitted; it matches the pinned corpus and the orthogonal layout's `role(13.0)`
/// convention.
const LABEL_SIZE: f64 = 13.0;

/// Line height in font units: logical-font clamped ascent 2059 + descent 450 + hhea
/// line gap 67 (`StringBounderEmbeddedFont.LOGICAL_MIN_ASCENT`/`LOGICAL_MIN_DESCENT`).
const LINE_HEIGHT_UNITS: f64 = 2576.0;
const UPEM: f64 = 2048.0;

/// Circled-character header block: 22-unit glyph, radius 11 (fixed `FontParam`
/// size 17/3+6), margins left 4, top/bottom 5.
const CIRCLED_CHARACTER_WIDTH: f64 = 26.0;
const CIRCLED_CHARACTER_HEIGHT: f64 = 32.0;
/// `HeaderLayout` name margin: `withMargin(name, 3, 3, 0, 0)`.
const NAME_MARGIN: f64 = 6.0;
/// Header height term `stereoDim + nameDim + 10` with an empty stereo block.
const NAME_STACK_GAP: f64 = 10.0;
/// `circledCharacterRadius + 3`, added once per compartment when any member carries a
/// visibility sign.
const SMALL_ICON: f64 = 14.0;
/// `BodyEnhanced1.getMarginX() = 6` on both sides.
const COMPARTMENT_MARGIN_X: f64 = 12.0;
/// Per-compartment bottom padding; applies even to empty compartments.
const COMPARTMENT_MARGIN_BOTTOM: f64 = 8.0;
/// Empty compartment width (padding only).
const EMPTY_COMPARTMENT_WIDTH: f64 = 12.0;
/// `SvekEdge` label margin; 6 when the edge is a self-loop.
const LABEL_MARGIN: f64 = 1.0;
const SELF_LABEL_MARGIN: f64 = 6.0;
/// Cluster title height = line height minus 5.
const CLUSTER_TITLE_HEIGHT: f64 = 5.0;
/// The root cluster consumes four colors (frame + note slots) but is never printed.
const ROOT_CLUSTER_COLORS: usize = 4;
/// Each package cluster allocates four colors: frame, title, and two note slots that
/// are never printed for class clusters.
const CLUSTER_COLORS: usize = 4;

/// A measured box in pixels.
#[derive(Clone, Copy)]
struct Dimensions {
    width: f64,
    height: f64,
}

/// One parsed member line: the display text without its visibility sign, and whether
/// the line carried a sign.
struct Member {
    display: String,
    signed: bool,
}

/// The four colors the jar allocates per edge, in allocation order.
struct EdgeColors {
    line: u32,
    label: u32,
    tail: u32,
    head: u32,
}

/// Per-package cluster colors (frame and title; the note slots are never printed).
#[derive(Clone, Copy)]
struct ClusterColors {
    frame: u32,
    title: u32,
}

/// Jar `ColorSequence`: starts at 1, first `value()` returns 2.
struct ColorCounter {
    next: u32,
}

impl ColorCounter {
    fn value(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
}

/// Color allocation results, indexed by node/package for emission.
struct Allocation {
    /// Node colors by node index (uid derives from the color as `sh{:04}`).
    node_colors: Vec<u32>,
    /// Cluster colors by package index.
    cluster_colors: Vec<ClusterColors>,
    /// Counter state after node/cluster allocation; edges continue from here.
    counter: ColorCounter,
}

/// Emits the svek DOT string for `model`.
///
/// `font_size` is the resolved class-diagram font size used for node text and cluster
/// titles (the model carries no font size; the caller passes
/// `Presentation::font_size`). Edge/cardinality labels use the fixed [`LABEL_SIZE`].
///
/// Returns `UnsupportedFeature` for note blocks (slice 8 of the spec), for explicit
/// stereotype captions (not implemented in the sizing path), and for any diagram font
/// size other than the default (see [`DEFAULT_FONT_SIZE`]).
pub(crate) fn emit(model: &ClassDiagram, font_size: f64) -> Result<String, Diagnostic> {
    if font_size != DEFAULT_FONT_SIZE {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "non-default diagram font sizes are not supported in dot-engine class output",
        ));
    }
    if !model.notes.is_empty() {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "note blocks are not supported in dot-engine class output",
        ));
    }
    if model.nodes.iter().any(|node| node.stereotype.is_some()) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "stereotype captions are not supported in dot-engine class output",
        ));
    }

    let line_h = line_height(font_size);
    let sizes: Vec<Dimensions> = model
        .nodes
        .iter()
        .map(|node| node_dimensions(node, font_size, line_h))
        .collect();
    let mut allocation = allocate(model);

    let mut out = String::new();
    out.push_str("digraph unix {\n");
    // nodesep = max(horizontal dzeta, 35) and ranksep = max(vertical dzeta, 60);
    // every class link is length 2 (non-horizontal) with single-line labels, so both
    // dzetas stay below the minimums (verified across the probe corpus).
    out.push_str("nodesep=0.486111;\n");
    out.push_str("ranksep=0.833333;\n");
    out.push_str("remincross=true;\n");
    out.push_str("searchsize=500;\n");
    if model.direction == GraphDirection::LeftToRight {
        out.push_str("rankdir=LR;\n");
    }

    // printCluster1 (inverted-link nodes) and lines0 (length-1 edges) are always
    // empty for class diagrams, so printCluster2 comes first: the root's own nodes in
    // declaration order, then top-level clusters.
    for (index, node) in model.nodes.iter().enumerate() {
        if node.package.is_none() {
            push_node_line(&mut out, &sizes[index], allocation.node_colors[index]);
        }
    }
    let (children, direct_nodes) = package_indices(model);
    push_clusters(
        &mut out,
        model,
        &allocation,
        &sizes,
        font_size,
        &children,
        &direct_nodes,
    );

    // lines1: edges after all clusters, in the jar's ordered-link sequence; colors are
    // allocated per edge in that same order (four slots each, label slots included even
    // when the text is absent).
    for relation_index in ordered_relation_indices(&model.relations) {
        let colors = EdgeColors {
            line: allocation.counter.value(),
            label: allocation.counter.value(),
            tail: allocation.counter.value(),
            head: allocation.counter.value(),
        };
        push_edge_line(
            &mut out,
            &model.relations[relation_index],
            &allocation,
            colors,
        );
    }

    out.push('\n');
    out.push('}');
    Ok(out)
}

fn allocate(model: &ClassDiagram) -> Allocation {
    let mut counter = ColorCounter { next: 1 };
    // The root cluster consumes four colors and is never printed.
    for _ in 0..ROOT_CLUSTER_COLORS {
        counter.value();
    }
    let mut node_colors = vec![0; model.nodes.len()];
    let mut cluster_colors = vec![ClusterColors { frame: 0, title: 0 }; model.packages.len()];
    let (children, direct_nodes) = package_indices(model);
    // Pre-order DFS with an explicit stack (mirrors `layout_grouped`): depth is
    // bounded only by the element budget, so recursion would overflow the stack
    // on deeply nested packages. Pushing children in reverse keeps declaration
    // order on pop, preserving the previous recursive allocation order.
    let mut stack: Vec<usize> = model
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| package.parent.is_none())
        .map(|(index, _)| index)
        .collect();
    stack.reverse();
    while let Some(index) = stack.pop() {
        cluster_colors[index].frame = counter.value();
        cluster_colors[index].title = counter.value();
        // Note slots: allocated but never printed for class clusters.
        for _ in 2..CLUSTER_COLORS {
            counter.value();
        }
        for &node_index in &direct_nodes[index] {
            node_colors[node_index] = counter.value();
        }
        stack.extend(children[index].iter().copied().rev());
    }
    // Unpackaged root nodes, allocated after all clusters but printed before them.
    for (index, node) in model.nodes.iter().enumerate() {
        if node.package.is_none() {
            node_colors[index] = counter.value();
        }
    }
    Allocation {
        node_colors,
        cluster_colors,
        counter,
    }
}

/// Parent→children package index and direct-node index, both in declaration
/// order. Built once per traversal so package walks are O(n) instead of
/// scanning every node/package at every level.
fn package_indices(model: &ClassDiagram) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let mut children = vec![Vec::new(); model.packages.len()];
    for (index, package) in model.packages.iter().enumerate() {
        if let Some(parent) = package.parent {
            children[parent].push(index);
        }
    }
    let mut direct_nodes = vec![Vec::new(); model.packages.len()];
    for (index, node) in model.nodes.iter().enumerate() {
        if let Some(package) = node.package {
            direct_nodes[package].push(index);
        }
    }
    (children, direct_nodes)
}

/// The jar's `getOrderedLinks`/`addLinkNew`: links sharing an unordered entity pair
/// group together; a new link is inserted directly after the contiguous run of its
/// group, or appended when the run reaches the end.
fn ordered_relation_indices(relations: &[ClassRelation]) -> Vec<usize> {
    let pair = |relation: &ClassRelation| {
        (
            relation.from.min(relation.to),
            relation.from.max(relation.to),
        )
    };
    let mut order: Vec<usize> = Vec::with_capacity(relations.len());
    for (index, relation) in relations.iter().enumerate() {
        let target = pair(relation);
        let mut placed = false;
        for (position, &other) in order.iter().enumerate() {
            if pair(&relations[other]) == target {
                let mut end = position;
                while end < order.len() && pair(&relations[order[end]]) == target {
                    end += 1;
                }
                order.insert(end, index);
                placed = true;
                break;
            }
        }
        if !placed {
            order.push(index);
        }
    }
    order
}

/// Emits top-level clusters and their nested packages in pre-order, using an
/// explicit enter/exit stack (mirrors `layout_grouped`): depth is bounded only
/// by the element budget, so recursion would overflow on deeply nested
/// packages. Children are pushed in reverse so they emit in declaration order,
/// and each `Exit` closes its cluster after its children, exactly as the
/// previous recursive `push_cluster` did.
fn push_clusters(
    out: &mut String,
    model: &ClassDiagram,
    allocation: &Allocation,
    sizes: &[Dimensions],
    font_size: f64,
    children: &[Vec<usize>],
    direct_nodes: &[Vec<usize>],
) {
    enum Frame {
        Enter(usize),
        Exit,
    }
    let mut stack: Vec<Frame> = model
        .packages
        .iter()
        .enumerate()
        .filter(|(_, package)| package.parent.is_none())
        .map(|(index, _)| Frame::Enter(index))
        .collect();
    stack.reverse();
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Exit => out.push_str("\n}}}\n"),
            Frame::Enter(index) => {
                let colors = allocation.cluster_colors[index];
                out.push_str(&format!(
                    "subgraph cluster{frame}p0 {{label=\"\";subgraph cluster{frame} {{style=solid;color=\"{color}\";labeljust=\"c\";label=<<TABLE BGCOLOR=\"{title}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>;\n",
                    frame = colors.frame,
                    color = hex_color(colors.frame),
                    title = hex_color(colors.title),
                    width = trunc(font_metrics::measure_bold(&model.packages[index].label, font_size).width),
                    height = trunc(line_height(font_size) - CLUSTER_TITLE_HEIGHT),
                ));
                out.push_str(&format!(
                    "subgraph cluster{}p1 {{label=\"\";\n",
                    colors.frame
                ));
                for &node_index in &direct_nodes[index] {
                    push_node_line(out, &sizes[node_index], allocation.node_colors[node_index]);
                }
                stack.push(Frame::Exit);
                stack.extend(children[index].iter().copied().rev().map(Frame::Enter));
            }
        }
    }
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

fn push_edge_line(
    out: &mut String,
    relation: &ClassRelation,
    allocation: &Allocation,
    colors: EdgeColors,
) {
    // DOT start = the written left-hand name: for a reversed arrow the model's `to`
    // is the written left-hand name; cardinalities follow the same sides.
    let (start, end) = if relation.reversed_arrow {
        (relation.to, relation.from)
    } else {
        (relation.from, relation.to)
    };
    let (tail, head) = if relation.reversed_arrow {
        (
            relation.to_cardinality.as_deref(),
            relation.from_cardinality.as_deref(),
        )
    } else {
        (
            relation.from_cardinality.as_deref(),
            relation.to_cardinality.as_deref(),
        )
    };
    out.push_str(&format!(
        "{start}->{end}[arrowtail=none,arrowhead=none,minlen=1,color=\"{color}\"",
        start = uid(allocation.node_colors[start]),
        end = uid(allocation.node_colors[end]),
        color = hex_color(colors.line),
    ));
    if !relation.label.is_empty() {
        let margin = if start == end {
            SELF_LABEL_MARGIN
        } else {
            LABEL_MARGIN
        };
        out.push_str(&format!(
            ",label=<<TABLE BGCOLOR=\"{color}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>",
            color = hex_color(colors.label),
            width = trunc(font_metrics::measure(&relation.label, LABEL_SIZE).width + 2.0 * margin),
            height = trunc(line_height(LABEL_SIZE) + 2.0 * margin),
        ));
    }
    if let Some(text) = tail.filter(|text| !text.is_empty()) {
        out.push_str(&format!(
            ",taillabel=<<TABLE BGCOLOR=\"{color}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>",
            color = hex_color(colors.tail),
            width = trunc(font_metrics::measure(text, LABEL_SIZE).width),
            height = trunc(line_height(LABEL_SIZE)),
        ));
    }
    if let Some(text) = head.filter(|text| !text.is_empty()) {
        out.push_str(&format!(
            ",headlabel=<<TABLE BGCOLOR=\"{color}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>",
            color = hex_color(colors.head),
            width = trunc(font_metrics::measure(text, LABEL_SIZE).width),
            height = trunc(line_height(LABEL_SIZE)),
        ));
    }
    out.push_str("];\n");
}

/// Node box geometry. [`ClassKind`] (class / abstract / enum / annotation) and the
/// `interface` flag are deliberately not consulted: probed against the reference jar,
/// every class kind yields byte-identical svek DOT geometry (a plain `shape=rect` box),
/// so the declaration keyword does not affect emission. (`annotation` never reaches here:
/// it carries an unimplemented `«annotation»` stereotype and is rejected by `emit`.)
fn node_dimensions(node: &ClassNode, font_size: f64, line_h: f64) -> Dimensions {
    let header_width =
        CIRCLED_CHARACTER_WIDTH + font_metrics::measure(&node.label, font_size).width + NAME_MARGIN;
    let header_height = CIRCLED_CHARACTER_HEIGHT.max(line_h + NAME_STACK_GAP);
    let (fields, methods) = split_members(&node.members);
    let fields_dim = compartment_dimensions(&fields, font_size, line_h);
    let methods_dim = compartment_dimensions(&methods, font_size, line_h);
    let body_width = fields_dim.width.max(methods_dim.width);
    let body_height = fields_dim.height + methods_dim.height;
    Dimensions {
        width: body_width.max(header_width),
        height: body_height + header_height,
    }
}

fn compartment_dimensions(members: &[Member], font_size: f64, line_h: f64) -> Dimensions {
    let mut width = EMPTY_COMPARTMENT_WIDTH;
    let mut signed = false;
    for member in members {
        width = width.max(font_metrics::measure(&member.display, font_size).width);
        signed |= member.signed;
    }
    if signed {
        width += SMALL_ICON;
    }
    width += COMPARTMENT_MARGIN_X;
    Dimensions {
        width,
        height: members.len() as f64 * line_h + COMPARTMENT_MARGIN_BOTTOM,
    }
}

fn line_height(size: f64) -> f64 {
    LINE_HEIGHT_UNITS / UPEM * size
}

/// `SvekUtils.pixelToInches`: fixed six decimals of `pixel / 72`.
fn inches(pixel: f64) -> String {
    format!("{:.6}", pixel / 72.0)
}

/// Java `(int)` cast semantics: truncate toward zero.
fn trunc(value: f64) -> i64 {
    value as i64
}

/// `XColor.toHexRGBColor`: `#%06X` of the low 24 bits.
fn hex_color(color: u32) -> String {
    format!("#{:06X}", color & 0xFFFFFF)
}

fn uid(color: u32) -> String {
    format!("sh{color:04}")
}

/// The jar's field/method split plus the `Member` display pipeline.
fn split_members(members: &[String]) -> (Vec<Member>, Vec<Member>) {
    let mut fields: Vec<Member> = Vec::new();
    for raw in members {
        if is_method(raw) {
            continue;
        }
        if raw.is_empty() && fields.is_empty() {
            continue;
        }
        fields.push(parse_member(raw));
    }
    remove_final_empty(&mut fields);

    let mut methods: Vec<Member> = Vec::new();
    for (index, raw) in members.iter().enumerate() {
        if !is_method_at(index, members, raw) {
            continue;
        }
        if raw.is_empty() && methods.is_empty() {
            continue;
        }
        methods.push(parse_member(raw));
    }
    remove_final_empty(&mut methods);

    (fields, methods)
}

/// `BodierLikeClassOrObject.isMethod(CharSequence)`: `{method}` tag wins, then
/// `{field}`, then any parenthesis. Case-sensitive, as in the jar.
fn is_method(raw: &str) -> bool {
    let purged = strip_url_suffix(raw);
    if purged.contains("{method}") {
        return true;
    }
    if purged.contains("{field}") {
        return false;
    }
    purged.contains('(') || purged.contains(')')
}

/// `isMethod(int, List)`: an empty line strictly between two method lines counts as a
/// method line.
fn is_method_at(index: usize, members: &[String], raw: &str) -> bool {
    if index > 0
        && index + 1 < members.len()
        && raw.is_empty()
        && is_method(&members[index - 1])
        && is_method(&members[index + 1])
    {
        return true;
    }
    is_method(raw)
}

/// `removeFinalEmptyMembers`: trailing members whose display trims to empty.
fn remove_final_empty(members: &mut Vec<Member>) {
    while members
        .last()
        .is_some_and(|member| member.display.trim().is_empty())
    {
        members.pop();
    }
}

/// `Member` display pipeline: strip `{method}`/`{field}` tags, strip the URL suffix,
/// strip `{static}`/`{classifier}`/`{abstract}` tags, trim, default empty to a single
/// space, and split the leading visibility sign.
fn parse_member(raw: &str) -> Member {
    let untagged = strip_tags(raw, &["method", "field"]);
    let text = strip_url_suffix(&untagged);
    let cleaned = strip_tags(text, &["static", "classifier", "abstract"]);
    let cleaned = cleaned.trim();
    let cleaned = if cleaned.is_empty() { " " } else { cleaned };
    let mut chars = cleaned.chars();
    match chars.next() {
        Some('+' | '-' | '#' | '~') => Member {
            display: chars.as_str().trim().to_string(),
            signed: true,
        },
        _ => Member {
            display: cleaned.to_string(),
            signed: false,
        },
    }
}

/// `(?i)\{(method|field)\}\s*` / `(?i)\{(static|classifier|abstract)\}\s*` replaceAll:
/// removes every occurrence of a tag (case-insensitive) plus trailing whitespace.
fn strip_tags(text: &str, tags: &[&str]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<char> = Vec::with_capacity(chars.len());
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '{' {
            let mut matched = None;
            for tag in tags {
                let pattern: Vec<char> = format!("{{{tag}}}").chars().collect();
                if index + pattern.len() <= chars.len()
                    && chars[index..index + pattern.len()]
                        .iter()
                        .zip(pattern.iter())
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
                {
                    matched = Some(pattern.len());
                    break;
                }
            }
            if let Some(length) = matched {
                index += length;
                while index < chars.len() && chars[index].is_whitespace() {
                    index += 1;
                }
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out.into_iter().collect()
}

/// Conservative URL-suffix strip: when the line ends with `]]` and contains `[[`,
/// everything from the first `[[` is the URL (the jar's full `UrlBuilder` grammar is
/// not reproduced; no acceptance fixture uses URLs).
fn strip_url_suffix(text: &str) -> &str {
    if !text.ends_with("]]") {
        return text;
    }
    match text.find("[[") {
        Some(start) => &text[..start],
        None => text,
    }
}

/// Top margin of the ink when a title is present (probed: the topmost ink always lands
/// at y = 45.609 in the reference SVGs).
const TITLED_TOP_MARGIN: f64 = 45.609;
/// Diagram title baseline (probed: 24.533 in every titled reference SVG; the ink
/// origin above reserves TITLED_TOP_MARGIN below it, so the title never overlaps).
const TITLE_BASELINE: f64 = 24.533;
/// Ink margin when the minimum is achieved by a node box; 6 when a spline control point
/// or a cluster frame achieves it (probed across all fixtures, see EVIDENCE.md).
const NODE_INK_MARGIN: f64 = 7.0;
const OTHER_INK_MARGIN: f64 = 6.0;
/// Node name baseline below the node top; header compartment height.
const NAME_BASELINE_OFFSET: f64 = 21.729;
const HEADER_HEIGHT: f64 = 32.0;
/// First member baseline below its compartment top.
const MEMBER_FIRST_BASELINE_OFFSET: f64 = 18.534;
/// Main edge label baseline below the label box centre.
const LABEL_BASELINE_OFFSET: f64 = 5.495;
/// Cardinality baseline below the (collision-resolved) TextBlock origin:
/// `AtomText.drawU` draws at `rectHeight - descent` with the logical clamps
/// (ascent 2059, descent 450, line gap 67), so `2576 - 450` over UPEM.
const CARDINALITY_BASELINE_OFFSET: f64 = (LINE_HEIGHT_UNITS - 450.0) / UPEM * LABEL_SIZE;
/// Node margin in `SvekEdge.manageCollision`: cardinality labels are pushed out
/// of node rectangles expanded by this on every side.
const CARDINALITY_NODE_MARGIN: f64 = 8.0;
/// Cluster title baseline below the frame top; header rule below the frame top.
const CLUSTER_TITLE_BASELINE_OFFSET: f64 = 16.533;
const CLUSTER_HEADER_HEIGHT: f64 = 23.609;
/// Reference arrowhead geometry (probed, differs from `layout::head`/`diamond`):
/// filled head base 9 back, half-width 4, dip 5 back; hollow head 18 back, half-width
/// 6; diamond far vertex 12 back, sides 6 back, half-width 4.
const FILLED_HEAD_LENGTH: f64 = 9.0;
const FILLED_HEAD_HALF_WIDTH: f64 = 4.0;
const FILLED_HEAD_DIP: f64 = 5.0;
const HOLLOW_HEAD_LENGTH: f64 = 18.0;
const HOLLOW_HEAD_HALF_WIDTH: f64 = 6.0;
const DIAMOND_LENGTH: f64 = 12.0;
const DIAMOND_HALF_WIDTH: f64 = 4.0;
const DIAMOND_SIDE: f64 = 6.0;

/// Lays a class diagram out with the dot engine: [`emit`] the svek DOT, run it through
/// `graphviz-pure` (parse, `dot` layout, JSON render), then map the JSON geometry onto
/// a [`Scene`].
///
/// Geometry source is `OutputFormat::Json`: it carries node positions/sizes, real
/// cluster frames, spline control points, and label box centres/sizes, none of which
/// `plain-ext` provides (see EVIDENCE.md). Limits: `graphviz-pure` has no limits API,
/// so only the existing [`Limits`] fields are mapped — the model element budget is
/// charged before emitting, and [`Scene::push`] enforces primitive/dimension limits.
/// No new public limits field is introduced.
pub(crate) fn layout<M: TextMeasurer>(
    model: &ClassDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let element_count = model.nodes.len()
        + model.relations.len()
        + model.nodes.iter().map(|n| n.members.len()).sum::<usize>();
    if element_count > limits.elements {
        return Err(Diagnostic::new(
            DiagnosticCode::ResourceLimit,
            "model element limit exceeded",
        ));
    }
    let font_size = m.presentation.font_size;
    let dot = emit(model, font_size)?;
    let mut graph = graphviz_pure::parse_dot(&dot)
        .map_err(map_graphviz_error)?
        .into_output();
    let _ = graphviz_pure::layout_graph(&mut graph, graphviz_pure::LayoutEngine::Dot)
        .map_err(map_graphviz_error)?;
    let json_text = graphviz_pure::render_graph(&graph, graphviz_pure::OutputFormat::Json)
        .map_err(map_graphviz_error)?
        .into_output();
    let value: serde_json::Value = serde_json::from_str(&json_text).map_err(|_| {
        Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "dot layout produced unparsable geometry",
        )
    })?;
    let placed = extract_placed(model, title, &value)?;
    render_placed(model, title, m, limits, placed)
}

fn map_graphviz_error(error: graphviz_pure::GraphvizError) -> Diagnostic {
    let code = match error.kind() {
        graphviz_pure::GraphvizErrorKind::Syntax => DiagnosticCode::Syntax,
        graphviz_pure::GraphvizErrorKind::Allocation => DiagnosticCode::ResourceLimit,
        _ => DiagnosticCode::UnsupportedFeature,
    };
    Diagnostic::new(code, error.to_string())
}

fn geometry_error() -> Diagnostic {
    Diagnostic::new(
        DiagnosticCode::UnsupportedFeature,
        "dot layout produced unexpected geometry",
    )
}

fn parse_pair(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn parse_quad(text: &str) -> Option<(f64, f64, f64, f64)> {
    let mut parts = text.split(',');
    Some((
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ))
}

fn table_dimensions(html: Option<&str>) -> Option<(f64, f64)> {
    let html = html?;
    let width = html
        .split("WIDTH=\"")
        .nth(1)?
        .split('"')
        .next()?
        .parse()
        .ok()?;
    let height = html
        .split("HEIGHT=\"")
        .nth(1)?
        .split('"')
        .next()?
        .parse()
        .ok()?;
    Some((width, height))
}

fn get_string<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

fn get_number(value: &serde_json::Value, key: &str) -> Option<f64> {
    let raw = value.get(key)?;
    raw.as_f64()
        .or_else(|| raw.as_str().and_then(|text| text.parse().ok()))
}

/// Extracts node bounds, cluster frames and spline edges from the graphviz JSON.
fn extract_placed(
    model: &ClassDiagram,
    title: Option<&str>,
    value: &serde_json::Value,
) -> Result<PlacedGraph, Diagnostic> {
    let Some((_bb_x1, bb_y1, _bb_x2, bb_y2)) = get_string(value, "bb").and_then(parse_quad) else {
        return Err(geometry_error());
    };
    let Some(objects) = value.get("objects").and_then(serde_json::Value::as_array) else {
        return Err(geometry_error());
    };
    let Some(json_edges) = value.get("edges").and_then(serde_json::Value::as_array) else {
        return Err(geometry_error());
    };
    let allocation = allocate(model);
    // uid (shNNNN) -> model node index; cluster frame color -> model package index.
    let mut node_by_uid: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for (index, &color) in allocation.node_colors.iter().enumerate() {
        node_by_uid.insert(uid(color), index);
    }
    let mut package_by_frame: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for (index, colors) in allocation.cluster_colors.iter().enumerate() {
        package_by_frame.insert(format!("cluster{}", colors.frame), index);
    }

    // Convert a dot-space point to scene coordinates under the translation, and
    // accumulate the ink minimum (node boxes, real cluster frames, spline points)
    // tracking whether a node box achieves each axis minimum.
    struct Ink {
        min_x: f64,
        min_top: f64,
        x_achiever: Achiever,
        top_achiever: Achiever,
    }
    let mut ink: Option<Ink> = None;
    let note = |ink: &mut Option<Ink>, x: f64, top: f64, achiever: Achiever| match ink.as_mut() {
        None => {
            *ink = Some(Ink {
                min_x: x,
                min_top: top,
                x_achiever: achiever,
                top_achiever: achiever,
            })
        }
        Some(current) => {
            if x < current.min_x {
                current.min_x = x;
                current.x_achiever = achiever;
            }
            if top < current.min_top {
                current.min_top = top;
                current.top_achiever = achiever;
            }
        }
    };

    let mut node_bounds: Vec<Option<Bounds>> = vec![None; model.nodes.len()];
    let mut cluster_bounds: Vec<Option<Bounds>> = vec![None; model.packages.len()];
    // First pass: raw dot-space extents (untranslated), then translate once the
    // offsets are known.
    struct RawNode {
        center_x: f64,
        center_y: f64,
        width: f64,
        height: f64,
    }
    let mut raw_nodes: Vec<Option<RawNode>> = std::iter::repeat_with(|| None)
        .take(model.nodes.len())
        .collect();
    struct RawCluster {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    }
    let mut raw_clusters: Vec<Option<RawCluster>> = std::iter::repeat_with(|| None)
        .take(model.packages.len())
        .collect();
    for object in objects {
        if let Some(name) = get_string(object, "name") {
            if let Some(&index) = node_by_uid.get(name) {
                let (Some((cx, cy)), Some(width), Some(height)) = (
                    get_string(object, "pos").and_then(parse_pair),
                    get_number(object, "width"),
                    get_number(object, "height"),
                ) else {
                    return Err(geometry_error());
                };
                let (w, h) = (width * 72.0, height * 72.0);
                note(
                    &mut ink,
                    cx - w / 2.0,
                    bb_y2 - (cy + h / 2.0),
                    Achiever::Node,
                );
                raw_nodes[index] = Some(RawNode {
                    center_x: cx,
                    center_y: cy,
                    width: w,
                    height: h,
                });
            } else if let Some(&index) = package_by_frame.get(name) {
                let Some((x1, y1, x2, y2)) = get_string(object, "bb").and_then(parse_quad) else {
                    return Err(geometry_error());
                };
                note(&mut ink, x1, bb_y2 - y2, Achiever::Other);
                raw_clusters[index] = Some(RawCluster { x1, y1, x2, y2 });
            }
        }
    }
    // Spline points feed the ink minimum too; collect raw point lists first.
    struct RawEdge {
        relation: usize,
        points: Vec<(f64, f64)>,
        label: Option<Bounds>,
        tail_label: Option<Bounds>,
        head_label: Option<Bounds>,
    }
    let order = ordered_relation_indices(&model.relations);
    let mut raw_edges: Vec<RawEdge> = Vec::with_capacity(json_edges.len());
    for (json_index, edge) in json_edges.iter().enumerate() {
        let Some(&relation) = order.get(json_index) else {
            return Err(geometry_error());
        };
        let relation_def = &model.relations[relation];
        let (dot_start, dot_end) = if relation_def.reversed_arrow {
            (relation_def.to, relation_def.from)
        } else {
            (relation_def.from, relation_def.to)
        };
        let (Some(tail), Some(head)) = (
            edge.get("tail").and_then(serde_json::Value::as_u64),
            edge.get("head").and_then(serde_json::Value::as_u64),
        ) else {
            return Err(geometry_error());
        };
        let tail_obj = objects
            .get(usize::try_from(tail).map_err(|_| geometry_error())?)
            .ok_or_else(geometry_error)?;
        let head_obj = objects
            .get(usize::try_from(head).map_err(|_| geometry_error())?)
            .ok_or_else(geometry_error)?;
        let tail_name = get_string(tail_obj, "name");
        let head_name = get_string(head_obj, "name");
        if node_by_uid.get(tail_name.unwrap_or_default()).copied() != Some(dot_start)
            || node_by_uid.get(head_name.unwrap_or_default()).copied() != Some(dot_end)
        {
            return Err(geometry_error());
        }
        let Some(pos_text) = get_string(edge, "pos") else {
            return Err(geometry_error());
        };
        let mut points: Vec<(f64, f64)> = Vec::new();
        for token in pos_text.split_whitespace() {
            let Some(point) = parse_pair(token) else {
                return Err(geometry_error());
            };
            note(&mut ink, point.0, bb_y2 - point.1, Achiever::Other);
            points.push(point);
        }
        let label_box = |lp_key: &str, html_key: &str| -> Option<Bounds> {
            let lp = get_string(edge, lp_key).and_then(parse_pair)?;
            let (width, height) = table_dimensions(get_string(edge, html_key))?;
            Some(Bounds {
                x: lp.0 - width / 2.0,
                y: lp.1 - height / 2.0,
                width,
                height,
            })
        };
        raw_edges.push(RawEdge {
            relation,
            points,
            label: label_box("lp", "label"),
            tail_label: label_box("tail_lp", "taillabel"),
            head_label: label_box("head_lp", "headlabel"),
        });
    }
    let Some(ink) = ink else {
        // No nodes, clusters or edges: an empty scene (title only).
        return Ok(PlacedGraph {
            nodes: Vec::new(),
            clusters: Vec::new(),
            edges: Vec::new(),
        });
    };
    let ox = ink_margin(ink.x_achiever) - ink.min_x;
    let oy = if title.is_some() {
        TITLED_TOP_MARGIN - ink.min_top
    } else {
        ink_margin(ink.top_achiever) - ink.min_top
    };
    let flip = |p: (f64, f64)| pt(p.0 + ox, bb_y2 - p.1 + oy - bb_y1);
    for (index, raw) in raw_nodes.iter().enumerate() {
        let Some(raw) = raw else {
            return Err(geometry_error());
        };
        let top_left = flip((
            raw.center_x - raw.width / 2.0,
            raw.center_y + raw.height / 2.0,
        ));
        node_bounds[index] = Some(Bounds {
            x: top_left.x,
            y: top_left.y,
            width: raw.width,
            height: raw.height,
        });
    }
    for (index, raw) in raw_clusters.iter().enumerate() {
        let Some(raw) = raw else {
            return Err(geometry_error());
        };
        let top_left = flip((raw.x1, raw.y2));
        cluster_bounds[index] = Some(Bounds {
            x: top_left.x,
            y: top_left.y,
            width: raw.x2 - raw.x1,
            height: raw.y2 - raw.y1,
        });
    }
    let convert_box = |b: Bounds| Bounds {
        x: b.x + ox,
        y: bb_y2 - (b.y + b.height) + oy - bb_y1,
        width: b.width,
        height: b.height,
    };
    // JSON edges follow emit order (ordered_relation_indices); restore model order
    // so render zips relations and edges correctly.
    let mut edges: Vec<Option<PlacedEdge>> = std::iter::repeat_with(|| None)
        .take(model.relations.len())
        .collect();
    for raw in raw_edges {
        if raw.points.len() < 4 || (raw.points.len() - 1) % 3 != 0 {
            return Err(geometry_error());
        }
        let converted: Vec<Point> = raw.points.iter().map(|&p| flip(p)).collect();
        let start = converted[0];
        let mut segments: Vec<[Point; 3]> = Vec::with_capacity(converted.len() / 3);
        for triple in converted[1..].as_chunks::<3>().0 {
            segments.push([triple[0], triple[1], triple[2]]);
        }
        let slot = edges.get_mut(raw.relation).ok_or_else(geometry_error)?;
        if slot.is_some() {
            return Err(geometry_error());
        }
        *slot = Some(PlacedEdge {
            route: Route::Spline { start, segments },
            label: raw.label.map(convert_box),
            from_label: raw.tail_label.map(convert_box),
            to_label: raw.head_label.map(convert_box),
        });
    }
    let edges: Vec<PlacedEdge> = edges
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(geometry_error)?;
    Ok(PlacedGraph {
        nodes: node_bounds
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(geometry_error)?,
        clusters: cluster_bounds
            .into_iter()
            .map(|bounds| {
                bounds.map(|bounds| PlacedCluster {
                    bounds,
                    header: Bounds {
                        x: bounds.x,
                        y: bounds.y,
                        width: 0.0,
                        height: CLUSTER_HEADER_HEIGHT,
                    },
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(geometry_error)?,
        edges,
    })
}

fn ink_margin(achiever: Achiever) -> f64 {
    match achiever {
        Achiever::Node => NODE_INK_MARGIN,
        Achiever::Other => OTHER_INK_MARGIN,
    }
}

/// Which kind of ink achieves an axis minimum (see [`NODE_INK_MARGIN`]).
#[derive(Clone, Copy, PartialEq)]
enum Achiever {
    Node,
    Other,
}

fn render_placed<M: TextMeasurer>(
    model: &ClassDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
    placed: PlacedGraph,
) -> Result<Scene, Diagnostic> {
    let mut scene = Scene::new(limits, m.presentation);
    if let Some(title) = title {
        // The jar fixes the title baseline; `draw_title` takes a top, so back the
        // ascent out of it. (The orthogonal path instead draws at a fixed top and
        // pushes the content down afterwards.)
        let first_line = title.split('\n').next().unwrap_or("");
        let top = TITLE_BASELINE - text::measure(&text::bold(m), first_line)?.ascent;
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, top)
        })?;
    }
    let font_size = m.presentation.font_size;
    for (index, (package, cluster)) in model.packages.iter().zip(&placed.clusters).enumerate() {
        let header_width = font_metrics::measure_bold(&package.label, font_size).width + 12.0;
        let header = Bounds {
            x: cluster.bounds.x,
            y: cluster.bounds.y,
            width: header_width,
            height: CLUSTER_HEADER_HEIGHT,
        };
        scene.with_owner(Owner::Group(index), |scene| {
            scene.package(cluster.bounds, header)?;
            let bold_m = text::bold(m);
            let baseline = cluster.bounds.y + CLUSTER_TITLE_BASELINE_OFFSET;
            let top = baseline - text::measure(&bold_m, &package.label)?.ascent;
            text::draw(scene, &bold_m, &package.label, cluster.bounds.x + 4.0, top)
        })?;
    }
    let label_m = m.role(LABEL_SIZE);
    for (edge_index, (relation, edge)) in model.relations.iter().zip(&placed.edges).enumerate() {
        let Route::Spline { start, segments } = &edge.route else {
            return Err(geometry_error());
        };
        if segments.is_empty() {
            return Err(geometry_error());
        }
        let dashed = matches!(
            relation.kind,
            RelationKind::Dependency | RelationKind::Realization | RelationKind::DashedUndirected
        );
        let last = segments.last().unwrap();
        let first = segments.first().unwrap();
        let end_tip = last[2];
        let start_tip = *start;
        let dir_end = unit(end_tip, last[1])?;
        let dir_start = unit(start_tip, first[0])?;
        let mut segments = segments.clone();
        // Trim the terminal ends by the marker geometry; markers themselves are
        // drawn at the untrimmed dot endpoints (the tips).
        // Trimming moves the endpoint and its adjacent control point by the same
        // vector (the reference spline keeps the remaining curve shape).
        let mut start = start_tip;
        match marker_at_start(relation) {
            Some(Marker::Diamond) => {
                let shift = pt(-dir_start.x * DIAMOND_LENGTH, -dir_start.y * DIAMOND_LENGTH);
                start = pt(start.x + shift.x, start.y + shift.y);
                segments.first_mut().unwrap()[0] =
                    pt(segments[0][0].x + shift.x, segments[0][0].y + shift.y);
            }
            Some(Marker::HollowHead) => {
                let shift = pt(
                    -dir_start.x * HOLLOW_HEAD_LENGTH,
                    -dir_start.y * HOLLOW_HEAD_LENGTH,
                );
                start = pt(start.x + shift.x, start.y + shift.y);
                segments.first_mut().unwrap()[0] =
                    pt(segments[0][0].x + shift.x, segments[0][0].y + shift.y);
            }
            _ => {}
        }
        let mut end = end_tip;
        match marker_at_end(relation) {
            Some(Marker::FilledHead) => {
                let shift = pt(-dir_end.x * FILLED_HEAD_DIP, -dir_end.y * FILLED_HEAD_DIP);
                end = pt(end.x + shift.x, end.y + shift.y);
                segments.last_mut().unwrap()[1] = pt(
                    segments.last().unwrap()[1].x + shift.x,
                    segments.last().unwrap()[1].y + shift.y,
                );
                segments.last_mut().unwrap()[2] = end;
            }
            Some(Marker::HollowHead) => {
                let shift = pt(
                    -dir_end.x * HOLLOW_HEAD_LENGTH,
                    -dir_end.y * HOLLOW_HEAD_LENGTH,
                );
                end = pt(end.x + shift.x, end.y + shift.y);
                segments.last_mut().unwrap()[1] = pt(
                    segments.last().unwrap()[1].x + shift.x,
                    segments.last().unwrap()[1].y + shift.y,
                );
                segments.last_mut().unwrap()[2] = end;
            }
            _ => {}
        }
        scene.with_owner(Owner::Edge(edge_index), |scene| {
            scene.push(Primitive::Bezier {
                start,
                segments,
                dashed,
            })?;
            if let Some(Marker::Diamond) = marker_at_start(relation) {
                diamond_ref(scene, start_tip, dir_start, true)?;
            }
            if let Some(Marker::HollowHead) = marker_at_start(relation) {
                hollow_head(scene, start_tip, dir_start)?;
            }
            if let Some(Marker::FilledHead) = marker_at_end(relation) {
                filled_head(scene, end_tip, dir_end)?;
            }
            if let Some(Marker::HollowHead) = marker_at_end(relation) {
                hollow_head(scene, end_tip, dir_end)?;
            }
            Ok(())
        })?;
        if let Some(rect) = edge.label {
            let text = relation.label.as_str();
            if !text.is_empty() {
                let margin = if relation.from == relation.to {
                    SELF_LABEL_MARGIN
                } else {
                    LABEL_MARGIN
                };
                scene.with_owner(Owner::EdgeLabel(edge_index), |scene| {
                    let baseline = rect.y + rect.height / 2.0 + LABEL_BASELINE_OFFSET;
                    let top = baseline - text::measure(&label_m, text)?.ascent;
                    text::draw(scene, &label_m, text, rect.x + margin, top)
                })?;
            }
        }
        for (text, rect, owner) in [
            (
                if relation.reversed_arrow {
                    relation.to_cardinality.as_deref()
                } else {
                    relation.from_cardinality.as_deref()
                },
                edge.from_label,
                Owner::EndpointLabel {
                    edge: edge_index,
                    end: if relation.reversed_arrow {
                        EdgeEnd::Target
                    } else {
                        EdgeEnd::Source
                    },
                    node: Some(if relation.reversed_arrow {
                        relation.to
                    } else {
                        relation.from
                    }),
                },
            ),
            (
                if relation.reversed_arrow {
                    relation.from_cardinality.as_deref()
                } else {
                    relation.to_cardinality.as_deref()
                },
                edge.to_label,
                Owner::EndpointLabel {
                    edge: edge_index,
                    end: if relation.reversed_arrow {
                        EdgeEnd::Source
                    } else {
                        EdgeEnd::Target
                    },
                    node: Some(if relation.reversed_arrow {
                        relation.from
                    } else {
                        relation.to
                    }),
                },
            ),
        ] {
            if let (Some(text), Some(rect)) = (text, rect)
                && !text.is_empty()
            {
                // `SvekEdge.manageCollision`: the label starts at the dot label
                // box top-left (the min of the first `points=` after the label
                // color in dot's SVG), then is pushed out of every node
                // rectangle expanded by `CARDINALITY_NODE_MARGIN`, in node order.
                let metrics = text::measure(&label_m, text)?;
                let block = Bounds {
                    x: rect.x,
                    y: rect.y,
                    width: metrics.width,
                    height: line_height(LABEL_SIZE).max(10.0),
                };
                let origin = resolve_cardinality_origin(block, &placed.nodes);
                scene.with_owner(owner, |scene| {
                    let baseline = origin.y + CARDINALITY_BASELINE_OFFSET;
                    let top = baseline - metrics.ascent;
                    text::draw(scene, &label_m, text, origin.x, top)
                })?;
            }
        }
    }
    let line_h = line_height(font_size);
    for (index, node) in model.nodes.iter().enumerate() {
        let bounds = placed.nodes[index];
        scene.with_owner(Owner::Node(index), |scene| {
            scene.node(bounds, "class")?;
            let (fields, methods) = split_members(&node.members);
            let fields_height = fields.len() as f64 * line_h + COMPARTMENT_MARGIN_BOTTOM;
            let header_bottom = bounds.y + HEADER_HEIGHT;
            let fields_bottom = header_bottom + fields_height;
            scene.line(
                vec![
                    pt(bounds.x, header_bottom),
                    pt(bounds.x + bounds.width, header_bottom),
                ],
                false,
            )?;
            scene.line(
                vec![
                    pt(bounds.x, fields_bottom),
                    pt(bounds.x + bounds.width, fields_bottom),
                ],
                false,
            )?;
            let header_width =
                CIRCLED_CHARACTER_WIDTH + text::measure(m, &node.label)?.width + NAME_MARGIN;
            let name_x = bounds.x + 0.55 * (bounds.width - header_width) + 29.0;
            let name_baseline = bounds.y + NAME_BASELINE_OFFSET;
            let name_top = name_baseline - text::measure(m, &node.label)?.ascent;
            text::draw(scene, m, &node.label, name_x, name_top)?;
            for (compartment, top) in [(&fields, header_bottom), (&methods, fields_bottom)] {
                for (row, member) in compartment.iter().enumerate() {
                    let baseline = top + MEMBER_FIRST_BASELINE_OFFSET + row as f64 * line_h;
                    let member_top = baseline - text::measure(m, &member.display)?.ascent;
                    text::draw(scene, m, &member.display, bounds.x + 20.0, member_top)?;
                }
            }
            Ok(())
        })?;
    }
    Ok(scene)
}

#[derive(Clone, Copy, PartialEq)]
enum Marker {
    FilledHead,
    HollowHead,
    Diamond,
}

fn marker_at_start(relation: &ClassRelation) -> Option<Marker> {
    match relation.kind {
        RelationKind::Composition | RelationKind::Aggregation => Some(Marker::Diamond),
        RelationKind::Inheritance | RelationKind::Realization if relation.reversed_arrow => {
            Some(Marker::HollowHead)
        }
        _ => None,
    }
}

fn marker_at_end(relation: &ClassRelation) -> Option<Marker> {
    match relation.kind {
        RelationKind::Inheritance | RelationKind::Realization if !relation.reversed_arrow => {
            Some(Marker::HollowHead)
        }
        RelationKind::Undirected | RelationKind::DashedUndirected => None,
        RelationKind::Composition | RelationKind::Aggregation => None,
        // Reversed inheritance/realization draws its hollow head at the start.
        RelationKind::Inheritance | RelationKind::Realization => None,
        _ => Some(Marker::FilledHead),
    }
}

/// Strict rectangle overlap, mirroring `XRectangle2D.intersects`.
fn rects_intersect(a: Bounds, b: Bounds) -> bool {
    a.width > 0.0
        && a.height > 0.0
        && b.width > 0.0
        && b.height > 0.0
        && b.x < a.x + a.width
        && b.x + b.width > a.x
        && b.y < a.y + a.height
        && b.y + b.height > a.y
}

/// `PositionableUtils.moveAwayFrom`: slide `label` along the vector from the
/// (margin-expanded) node's centre to the label's centre by the smallest factor
/// found with `max` doubling from 0.1 and exactly five bisection steps, so the
/// label just clears the node. `node` must already carry the margin.
fn move_away_from(node: Bounds, label: Bounds) -> Bounds {
    let delta_x = label.x + label.width / 2.0 - (node.x + node.width / 2.0);
    let delta_y = label.y + label.height / 2.0 - (node.y + node.height / 2.0);
    if delta_x == 0.0 && delta_y == 0.0 {
        // Coincident centres: the jar's search never terminates; keep the label
        // rather than hang.
        return label;
    }
    let shifted = |factor: f64| Bounds {
        x: label.x + delta_x * factor,
        y: label.y + delta_y * factor,
        width: label.width,
        height: label.height,
    };
    let mut max = 0.1;
    while rects_intersect(node, shifted(max)) {
        max *= 2.0;
    }
    let mut min = 0.0;
    for _ in 0..5 {
        let candidate = (min + max) / 2.0;
        if rects_intersect(node, shifted(candidate)) {
            min = candidate;
        } else {
            max = candidate;
        }
    }
    shifted((min + max) / 2.0)
}

/// Resolve a cardinality label's origin against every node, in node order,
/// mirroring `SvekEdge.manageCollision`.
fn resolve_cardinality_origin(block: Bounds, nodes: &[Bounds]) -> Point {
    let mut current = block;
    for node in nodes {
        let expanded = Bounds {
            x: node.x - CARDINALITY_NODE_MARGIN,
            y: node.y - CARDINALITY_NODE_MARGIN,
            width: node.width + 2.0 * CARDINALITY_NODE_MARGIN,
            height: node.height + 2.0 * CARDINALITY_NODE_MARGIN,
        };
        if rects_intersect(expanded, current) {
            current = move_away_from(expanded, current);
        }
    }
    pt(current.x, current.y)
}

/// Unit vector from `from` to `to`; an error when the two coincide.
fn unit(to: Point, from: Point) -> Result<Point, Diagnostic> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = (dx * dx + dy * dy).sqrt();
    if !(length.is_finite() && length > 1e-9) {
        return Err(geometry_error());
    }
    Ok(pt(dx / length, dy / length))
}

fn filled_head(scene: &mut Scene, tip: Point, dir: Point) -> Result<(), Diagnostic> {
    let perp = pt(-dir.y, dir.x);
    let at = |along: f64, across: f64| {
        pt(
            tip.x - dir.x * along + perp.x * across,
            tip.y - dir.y * along + perp.y * across,
        )
    };
    scene.push(Primitive::Polygon {
        points: vec![
            tip,
            at(FILLED_HEAD_LENGTH, FILLED_HEAD_HALF_WIDTH),
            at(FILLED_HEAD_DIP, 0.0),
            at(FILLED_HEAD_LENGTH, -FILLED_HEAD_HALF_WIDTH),
        ],
        fill: scene.presentation().line_color.clone(),
    })
}

fn hollow_head(scene: &mut Scene, tip: Point, dir: Point) -> Result<(), Diagnostic> {
    let perp = pt(-dir.y, dir.x);
    let at = |along: f64, across: f64| {
        pt(
            tip.x - dir.x * along + perp.x * across,
            tip.y - dir.y * along + perp.y * across,
        )
    };
    scene.push(Primitive::Polygon {
        points: vec![
            tip,
            at(HOLLOW_HEAD_LENGTH, HOLLOW_HEAD_HALF_WIDTH),
            at(HOLLOW_HEAD_LENGTH, -HOLLOW_HEAD_HALF_WIDTH),
        ],
        fill: scene.presentation().background_color.clone(),
    })
}

fn diamond_ref(scene: &mut Scene, tip: Point, dir: Point, filled: bool) -> Result<(), Diagnostic> {
    let perp = pt(-dir.y, dir.x);
    let at = |along: f64, across: f64| {
        pt(
            tip.x - dir.x * along + perp.x * across,
            tip.y - dir.y * along + perp.y * across,
        )
    };
    scene.push(Primitive::Polygon {
        points: vec![
            tip,
            at(DIAMOND_SIDE, DIAMOND_HALF_WIDTH),
            at(DIAMOND_LENGTH, 0.0),
            at(DIAMOND_SIDE, -DIAMOND_HALF_WIDTH),
        ],
        fill: if filled {
            scene.presentation().line_color.clone()
        } else {
            scene.presentation().background_color.clone()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::emit;
    use crate::DiagnosticCode;
    use crate::domain::model::{
        ClassDiagram, ClassKind, ClassNode, ClassPackage, ClassRelation, GraphDirection, GraphNote,
        GraphNoteSide, RelationKind,
    };
    use crate::domain::source::SourceSpan;

    const FONT_SIZE: f64 = 14.0;

    fn node(label: &str, members: &[&str], package: Option<usize>) -> ClassNode {
        ClassNode {
            alias: label.to_string(),
            label: label.to_string(),
            interface: false,
            stereotype: None,
            members: members.iter().map(|m| m.to_string()).collect(),
            kind: ClassKind::Class,
            package,
        }
    }

    fn relation(
        from: usize,
        to: usize,
        kind: RelationKind,
        label: &str,
        reversed: bool,
    ) -> ClassRelation {
        ClassRelation {
            from_cardinality: None,
            to_cardinality: None,
            from,
            to,
            kind,
            label: label.to_string(),
            reversed_arrow: reversed,
        }
    }

    fn package(alias: &str, label: &str, parent: Option<usize>) -> ClassPackage {
        ClassPackage {
            alias: alias.to_string(),
            label: label.to_string(),
            parent,
            span: SourceSpan {
                source: String::new(),
                start: 0,
                end: 0,
                line: 1,
                column: 1,
            },
            context: Vec::new(),
        }
    }

    /// Pinned from the reference jar for `class Alpha { +name: String } class Beta
    /// Alpha --> Beta` (probe `testmodel1.dot`): Alpha's compartment is 105.372070 ×
    /// 65.609375 px, Beta is header-only at 60.799824 × 48 px, colors 6/7 for nodes
    /// and 8 for the edge line.
    #[test]
    fn emit_two_class_model_matches_pinned_dot() {
        let model = ClassDiagram {
            nodes: vec![
                node("Alpha", &["+name: String"], None),
                node("Beta", &[], None),
            ],
            relations: vec![relation(0, 1, RelationKind::Association, "", false)],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        assert_eq!(
            dot,
            "digraph unix {\n\
             nodesep=0.486111;\n\
             ranksep=0.833333;\n\
             remincross=true;\n\
             searchsize=500;\n\
             sh0006 [shape=rect,label=\"\",width=1.463501,height=0.911241,color=\"#000006\"];\n\
             sh0007 [shape=rect,label=\"\",width=0.844442,height=0.666667,color=\"#000007\"];\n\
             sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000008\"];\n\
             \n\
             }"
        );
        // The spec's negative assertions: no newrank, no arrowhead attributes, no
        // label tables on an unlabeled edge.
        assert!(!dot.contains("newrank"));
        assert!(!dot.contains("arrowhead=\"") && !dot.contains("tailport"));
        assert!(!dot.contains("label=<<TABLE"));
    }

    /// Pinned from the reference jar for `package "Core" { class User { +name: String
    /// } }` (probe `testmodel2.dot`): cluster id/color 6, title color 7, bold "Core"
    /// width 31, User color 10, p0/p1 protection wrappers.
    #[test]
    fn emit_package_emits_subgraph_cluster() {
        let model = ClassDiagram {
            nodes: vec![node("User", &["+name: String"], Some(0))],
            relations: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages: vec![package("core", "Core", None)],
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        assert_eq!(
            dot,
            "digraph unix {\n\
             nodesep=0.486111;\n\
             ranksep=0.833333;\n\
             remincross=true;\n\
             searchsize=500;\n\
             subgraph cluster6p0 {label=\"\";subgraph cluster6 {style=solid;color=\"#000006\";labeljust=\"c\";label=<<TABLE BGCOLOR=\"#000007\" FIXEDSIZE=\"TRUE\" WIDTH=\"31\" HEIGHT=\"12\"><TR><TD></TD></TR></TABLE>>;\n\
             subgraph cluster6p1 {label=\"\";\n\
             sh0010 [shape=rect,label=\"\",width=1.463501,height=0.911241,color=\"#00000A\"];\n\
             \n\
             }}}\n\
             \n\
             }"
        );
    }

    #[test]
    fn emit_left_to_right_emits_rankdir() {
        let model = ClassDiagram {
            nodes: vec![node("A", &[], None), node("B", &[], None)],
            relations: vec![relation(0, 1, RelationKind::Association, "", false)],
            direction: GraphDirection::LeftToRight,
            notes: Vec::new(),
            packages: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        assert!(dot.contains("searchsize=500;\nrankdir=LR;\n"));
    }

    #[test]
    fn emit_note_is_unsupported() {
        let model = ClassDiagram {
            nodes: vec![node("A", &[], None)],
            relations: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: vec![GraphNote {
                target: 0,
                side: GraphNoteSide::Right,
                text: "a note".to_string(),
                span: SourceSpan {
                    source: String::new(),
                    start: 0,
                    end: 0,
                    line: 1,
                    column: 1,
                },
                context: Vec::new(),
            }],
            packages: Vec::new(),
        };
        let error = emit(&model, FONT_SIZE).expect_err("notes must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
    }

    #[test]
    fn emit_stereotype_is_unsupported() {
        let mut model = ClassDiagram {
            nodes: vec![node("A", &[], None)],
            relations: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages: Vec::new(),
        };
        model.nodes[0].stereotype = Some("interface".to_string());
        let error = emit(&model, FONT_SIZE).expect_err("stereotypes must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
    }

    /// Finding 1: explicit non-default diagram font sizes cannot be reproduced with the
    /// native linear font table (the reference jar's AWT rasterization deviates from it at
    /// other sizes), so `emit` rejects them with `UnsupportedFeature` instead of emitting a
    /// silently different layout. The default size (14) remains accepted.
    #[test]
    fn emit_rejects_non_default_font_size() {
        let model = ClassDiagram {
            nodes: vec![node("A", &[], None)],
            relations: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages: Vec::new(),
        };
        for font_size in [13.0, 15.0, 16.0, 20.0] {
            let error =
                emit(&model, font_size).expect_err("non-default font sizes must be rejected");
            assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
        }
        assert!(
            emit(&model, FONT_SIZE).is_ok(),
            "default size must be accepted"
        );
    }

    /// Finding 3 (probe-confirmed): the reference jar produces byte-identical svek DOT
    /// geometry for `class`, `abstract class`, `enum` and `interface` declarations with
    /// the same label/members, so `emit` correctly ignores `ClassKind` and the
    /// `interface` flag — every kind is a plain `shape=rect` box with no caption block.
    #[test]
    fn emit_class_kind_is_geometry_invariant() {
        let build = |kind: ClassKind, interface: bool| {
            let mut node = node("Entity", &["+id: int"], None);
            node.kind = kind;
            node.interface = interface;
            ClassDiagram {
                nodes: vec![node],
                relations: Vec::new(),
                direction: GraphDirection::TopToBottom,
                notes: Vec::new(),
                packages: Vec::new(),
            }
        };
        let baseline = emit(&build(ClassKind::Class, false), FONT_SIZE).expect("emit");
        for (kind, interface) in [
            (ClassKind::AbstractClass, false),
            (ClassKind::Enum, false),
            (ClassKind::Class, true),
        ] {
            let dot = emit(&build(kind, interface), FONT_SIZE).expect("emit");
            assert_eq!(dot, baseline, "kind {kind:?} must not change the DOT");
        }
        assert!(baseline.contains("shape=rect"));
        assert!(!baseline.contains("label=<<TABLE"));
    }

    /// `getOrderedLinks` reordering: relation 2 (`B->A`) shares the unordered pair of
    /// relation 0 (`A->B`), so it is inserted directly after relation 0's contiguous
    /// run; colors follow the emission order (line colors 9, 13, 17).
    #[test]
    fn emit_groups_same_connection_edges() {
        let model = ClassDiagram {
            nodes: vec![
                node("A", &[], None),
                node("B", &[], None),
                node("C", &[], None),
            ],
            relations: vec![
                relation(0, 1, RelationKind::Association, "", false),
                relation(2, 1, RelationKind::Association, "", false),
                relation(1, 0, RelationKind::Association, "", false),
            ],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        let edges: Vec<&str> = dot
            .lines()
            .filter(|line| line.contains("arrowtail=none"))
            .collect();
        assert_eq!(edges.len(), 3);
        assert!(edges[0].starts_with("sh0006->sh0007["));
        assert!(edges[1].starts_with("sh0007->sh0006["));
        assert!(edges[2].starts_with("sh0008->sh0007["));
        // nodes take 6-8, so edge line colors are 9, 13, 17 in emission order
        assert!(edges[0].contains("color=\"#000009\""));
        assert!(edges[1].contains("color=\"#00000D\""));
        assert!(edges[2].contains("color=\"#000011\""));
    }

    /// A self-loop label uses margin 6 (69×28 for "self check" in the routing probe);
    /// cardinalities render without margins (7×16 for "1", 31×16 for "many"); the
    /// reversed arrow swaps which end is the DOT start.
    #[test]
    fn emit_self_loop_and_cardinality_geometry() {
        let model = ClassDiagram {
            nodes: vec![node("A", &[], None), node("B", &[], None)],
            relations: vec![
                ClassRelation {
                    from_cardinality: None,
                    to_cardinality: None,
                    from: 0,
                    to: 0,
                    kind: RelationKind::Association,
                    label: "self check".to_string(),
                    reversed_arrow: false,
                },
                ClassRelation {
                    from_cardinality: Some("1".to_string()),
                    to_cardinality: Some("many".to_string()),
                    from: 0,
                    to: 1,
                    kind: RelationKind::Composition,
                    label: "records".to_string(),
                    reversed_arrow: false,
                },
                ClassRelation {
                    from_cardinality: None,
                    to_cardinality: None,
                    from: 1,
                    to: 0,
                    kind: RelationKind::Inheritance,
                    label: "".to_string(),
                    reversed_arrow: true,
                },
            ],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        // Nodes take colors 6-7, so the self-loop edge line is 8 and its label 9.
        // Self-loop margin 6 → WIDTH 69, HEIGHT 28.
        assert!(dot.contains(
            "sh0006->sh0006[arrowtail=none,arrowhead=none,minlen=1,color=\"#000008\",label=<<TABLE BGCOLOR=\"#000009\" FIXEDSIZE=\"TRUE\" WIDTH=\"69\" HEIGHT=\"28\">"
        ));
        // records edge: line 12, label 13, taillabel (from "1") 14, headlabel (to "many") 15.
        // Label 45×18; cardinalities render without margins: "1" 7×16, "many" 31×16.
        assert!(dot.contains("WIDTH=\"45\" HEIGHT=\"18\""));
        assert!(dot.contains(
            "taillabel=<<TABLE BGCOLOR=\"#00000E\" FIXEDSIZE=\"TRUE\" WIDTH=\"7\" HEIGHT=\"16\""
        ));
        assert!(dot.contains(
            "headlabel=<<TABLE BGCOLOR=\"#00000F\" FIXEDSIZE=\"TRUE\" WIDTH=\"31\" HEIGHT=\"16\""
        ));
        // reversed inheritance: model from=B(1) to=A(0) reversed → start A(0), end B(1);
        // no cardinalities, so the line is bare with color 16.
        assert!(
            dot.contains(
                "sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000010\"]"
            )
        );
    }

    /// Member display pipeline: `{method}`/`{field}` tags strip case-insensitively,
    /// an empty line between two method lines counts as a method row, trailing empty
    /// lines drop, and a signed field keeps its sign for the compartment icon.
    #[test]
    fn emit_member_tags_and_empty_lines() {
        let model = ClassDiagram {
            nodes: vec![node(
                "M",
                &["+a()", "", "+b()", "", "{field}+c: int", "d()"],
                None,
            )],
            relations: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        // Methods: a(), "" (empty line between two method lines), b(), d() → 4 rows;
        // fields: "{field}+c: int" → display "c: int" (signed) → 1 row.
        // Body = (1×17.609375+8) + (4×17.609375+8) = 104.046875; node H = 136.046875.
        assert!(dot.contains("height=1.889540,"));
        // Widths: fields compW = 29.565430+14+12 = 55.565430 dominates methods
        // (17.110352+14+12 = 43.110352) and the header (43.662109).
        assert!(dot.contains("width=0.771742,"));
    }

    /// Every acceptance fixture's emitted DOT, after `normalize_dot`, must be
    /// byte-for-byte identical to the pinned reference `.dot` (which has no trailing
    /// newline, matching `emit`).

    #[test]
    fn fixture_dot_equality() {
        use crate::adapters::memory::DenyIncludes;
        use crate::layout::dot_engine::normalize_dot;
        use crate::{Diagram, Options, Pipeline, SourceDocument};
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/dot-engine");
        for name in [
            "class-classes",
            "class-class-packages",
            "class-class-routing",
            "class-cyclic-classes",
            "class-accents",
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
            let Diagram::Class(model) = &validated.diagrams()[0].model else {
                panic!("{name} is not a class diagram");
            };
            let expected = std::fs::read_to_string(format!("{dir}/{name}.dot")).unwrap();
            assert_eq!(
                normalize_dot(&emit(model, FONT_SIZE).unwrap()),
                normalize_dot(&expected),
                "{name}: emitted DOT differs from reference"
            );
        }
    }

    #[test]
    fn emit_deeply_nested_packages_is_iterative() {
        // A small stack makes any recursion over the 10,000-level package tree
        // overflow (allocation and cluster emission both used to recurse per
        // level). The element budget admits 10,000 packages plus a node each,
        // so emission must traverse iteratively. Color order pins the
        // pre-order traversal: package k takes frame 6+5k and its node 10+5k.
        let worker = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let depth: usize = 10_000;
                let model = ClassDiagram {
                    nodes: (0..depth)
                        .map(|k| node(&format!("C{k}"), &[], Some(k)))
                        .collect(),
                    packages: (0..depth)
                        .map(|k| package(&format!("P{k}"), &format!("P{k}"), k.checked_sub(1)))
                        .collect(),
                    relations: Vec::new(),
                    direction: GraphDirection::TopToBottom,
                    notes: Vec::new(),
                };
                let dot = emit(&model, FONT_SIZE).unwrap();
                assert_eq!(
                    dot.matches("subgraph cluster").count(),
                    3 * depth,
                    "each package emits p0, inner and p1 subgraphs"
                );
                assert!(
                    dot.contains("sh50005 [shape=rect"),
                    "innermost node must carry color 10 + 5*9999"
                );
                assert!(dot.ends_with("\n}"));
            })
            .unwrap();
        worker.join().expect("no stack overflow");
    }
}
