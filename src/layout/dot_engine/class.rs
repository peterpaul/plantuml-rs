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
//!
//! The family-agnostic half of the pipeline — graphviz JSON extraction, ink origin/flip,
//! spline trimming, marker/cardinality/label geometry, and the shared scene rendering of
//! title/clusters/edges — lives in [`super::common`]. This module keeps the class-specific
//! `emit`, color allocation, member parsing, node-box scene mapping, and the marker
//! *selection* for class relation kinds.

use super::common::{
    self, ColorCounter, LABEL_MARGIN, LABEL_SIZE, Marker, SELF_LABEL_MARGIN, hex_color, inches,
    line_height, trunc, uid,
};
use crate::domain::model::{
    ClassDiagram, ClassNode, ClassRelation, GraphDirection, GraphNoteSide, RelationKind,
};
use crate::domain::scene::pt;
use crate::layout::geometry::PlacedGraph;
use crate::layout::{font_metrics, text};
use crate::{Diagnostic, DiagnosticCode, Limits, Owner, Scene, TextMeasurer};

/// The only diagram font size this emitter reproduces, equal to the resolved default
/// (`Presentation::default().font_size`). The native width table is linear and calibrated
/// at 14; probed against the reference jar, its AWT rasterization deviates from that table
/// at other explicit sizes (±2 px node width at 13/14/20), so emitting any other size would
/// be a silently different layout. `emit` therefore rejects them (spec: a construct whose
/// DOT cannot be reproduced must raise `UnsupportedFeature`).
const DEFAULT_FONT_SIZE: f64 = 14.0;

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
#[derive(Clone, Copy)]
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

/// Color allocation results, indexed by node/package for emission.
struct Allocation {
    /// Node colors by node index (uid derives from the color as `sh{:04}`).
    node_colors: Vec<u32>,
    /// Cluster colors by package index.
    cluster_colors: Vec<ClusterColors>,
    /// Note colors by note index, allocated after all nodes.
    note_colors: Vec<u32>,
    /// Counter state after node/cluster/note allocation; edges continue from here.
    counter: ColorCounter,
}

/// Emits the svek DOT string for `model`.
///
/// `font_size` is the resolved class-diagram font size used for node text and cluster
/// titles (the model carries no font size; the caller passes
/// `Presentation::font_size`). Edge/cardinality labels use the fixed [`LABEL_SIZE`].
///
/// Returns `UnsupportedFeature` for explicit stereotype captions (not implemented
/// in the sizing path) and for any diagram font size other than the default (see
/// [`DEFAULT_FONT_SIZE`]). Graph notes are emitted by [`super::notes`].
pub(crate) fn emit(model: &ClassDiagram, font_size: f64) -> Result<String, Diagnostic> {
    if font_size != DEFAULT_FONT_SIZE {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "non-default diagram font sizes are not supported in dot-engine class output",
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
    let allocation = allocate(model);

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

    // Edge colors are allocated once: family edges first, in the jar's
    // ordered-link sequence, then note connectors in note order (four slots
    // each, label slots included even when the text is absent) — even though
    // the horizontal connectors print first, in lines0.
    let order = ordered_relation_indices(&model.relations);
    let mut edge_colors = vec![
        EdgeColors {
            line: 0,
            label: 0,
            tail: 0,
            head: 0
        };
        model.relations.len()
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
        if matches!(note.side, GraphNoteSide::Left | GraphNoteSide::Right) {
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
    // printCluster1 (inverted-link nodes) and lines0 family edges are always
    // empty for class diagrams, so printCluster2 comes first: the root's own nodes in
    // declaration order, then note nodes, then top-level clusters.
    for (index, node) in model.nodes.iter().enumerate() {
        if node.package.is_none() {
            push_node_line(&mut out, &sizes[index], allocation.node_colors[index]);
        }
    }
    for (index, note) in model.notes.iter().enumerate() {
        super::notes::note_node(&mut out, note, allocation.note_colors[index]);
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

    // lines1: family edges after all clusters, in the jar's ordered-link
    // sequence, then vertical (top/bottom) note connectors in note order.
    for relation_index in order {
        push_edge_line(
            &mut out,
            &model.relations[relation_index],
            &allocation,
            edge_colors[relation_index],
        );
    }
    for (index, note) in model.notes.iter().enumerate() {
        if matches!(note.side, GraphNoteSide::Top | GraphNoteSide::Bottom) {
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

fn allocate(model: &ClassDiagram) -> Allocation {
    let mut counter = ColorCounter::new();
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

/// Node name baseline below the node top; header compartment height.
const NAME_BASELINE_OFFSET: f64 = 21.729;
const HEADER_HEIGHT: f64 = 32.0;
/// First member baseline below its compartment top.
const MEMBER_FIRST_BASELINE_OFFSET: f64 = 18.534;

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
        + model.notes.len()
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
    // Family identity map for the shared extractor: node uid -> index, cluster frame
    // -> index, emit-order edge position -> relation index, and the DOT endpoints each
    // relation must connect. Recomputes the same deterministic allocation `emit` used.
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
    let mut node_glyphs = vec![false; model.nodes.len()];
    node_glyphs.resize(node_glyphs.len() + model.notes.len(), true);
    let cluster_frames: Vec<String> = allocation
        .cluster_colors
        .iter()
        .map(|colors| format!("cluster{}", colors.frame))
        .collect();
    // Combined edge-slot space: family relations first, then note connectors.
    // JSON edge order is the print order: horizontal note connectors
    // (lines0), family edges (lines1), vertical note connectors (lines1).
    let (horizontal, vertical) = super::notes::note_slots(&model.notes, model.relations.len());
    let mut edge_order: Vec<usize> = horizontal;
    edge_order.extend(ordered_relation_indices(&model.relations));
    edge_order.extend(vertical);
    let mut edge_endpoints: Vec<(usize, usize)> = model
        .relations
        .iter()
        .map(|relation| {
            if relation.reversed_arrow {
                (relation.to, relation.from)
            } else {
                (relation.from, relation.to)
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
    let placed = common::extract_placed(
        common::PlacedIdentity {
            node_uids: &node_uids,
            node_glyphs: &node_glyphs,
            cluster_frames: &cluster_frames,
            // Class package frames are other ink (margin 6).
            cluster_node_ink: false,
            rect_ink_inset: false,
            node_rect_ink: &[],
            edge_order: &edge_order,
            edge_endpoints: &edge_endpoints,
        },
        title,
        &value,
    )?;
    render_placed(model, title, m, limits, placed)
}

/// Renders the placed class geometry onto a [`Scene`]: the family-agnostic title, cluster
/// frames/titles, edge splines, markers, labels and cardinality labels come from
/// [`common::render_placed_common`]; the class node boxes (header rule, member compartments,
/// name) are drawn here, last, so they sit above edges and clusters as in the reference.
fn render_placed<M: TextMeasurer>(
    model: &ClassDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
    placed: PlacedGraph,
) -> Result<Scene, Diagnostic> {
    let mut scene = Scene::new(limits, m.presentation);
    let clusters: Vec<common::CommonCluster> = model
        .packages
        .iter()
        .map(|package| common::CommonCluster {
            label: &package.label,
        })
        .collect();
    let mut edges: Vec<common::CommonEdge> = model
        .relations
        .iter()
        .map(|relation| common::CommonEdge {
            label: &relation.label,
            from_cardinality: relation.from_cardinality.as_deref(),
            to_cardinality: relation.to_cardinality.as_deref(),
            reversed: relation.reversed_arrow,
            from_node: relation.from,
            to_node: relation.to,
            dashed: matches!(
                relation.kind,
                RelationKind::Dependency
                    | RelationKind::Realization
                    | RelationKind::DashedUndirected
            ),
            start_marker: marker_at_start(relation),
            end_marker: marker_at_end(relation),
            note_index: None,
        })
        .collect();
    // Note connectors follow the family edges in placed order: dashed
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
        common::FamilyStyle::Class,
    )?;
    let font_size = m.presentation.font_size;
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
    // Note boxes sit above their connectors, after the family nodes.
    super::notes::draw(
        &mut scene,
        m,
        &model.notes,
        &placed.nodes[model.nodes.len()..],
    )?;
    Ok(scene)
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
    fn emit_note_emits_note_node_and_connector() {
        // Pinned against the jar (see EVIDENCE.md, graph-notes probes): the note
        // takes the next color after the family nodes, prints as a plain rect
        // after them, and its horizontal connector (minlen=0) prints in
        // lines0, before the node block, in the note->target direction.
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
        let dot = emit(&model, FONT_SIZE).expect("notes must emit");
        assert!(
            dot.starts_with(
                "digraph unix {\nnodesep=0.486111;\nranksep=0.833333;\nremincross=true;\nsearchsize=500;\nsh0006->sh0007[arrowtail=none,arrowhead=none,minlen=0,color=\"#000008\"];\n"
            ),
            "right-note connector must lead the DOT: {dot}"
        );
        use crate::layout::dot_engine::common::{LABEL_SIZE, inches};
        use crate::layout::font_metrics;
        let width = inches(font_metrics::measure("a note", LABEL_SIZE).width + 21.0);
        assert!(
            dot.contains(&format!(
                "sh0007 [shape=rect,label=\"\",width={width},height=0.365994,color=\"#000007\"];"
            )),
            "note node line missing: {dot}"
        );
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
            "class-lr",
            "class-notes",
            "class-note-right",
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
