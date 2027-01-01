//! svek object-box DOT emission: reproduces the pinned reference jar's `svek.dot`
//! string for object diagrams so `graphviz-pure` yields PlantUML-exact geometry.
//!
//! Every formula in this module was probed against the pinned jar and recorded in
//! `tests/reference/dot-engine/EVIDENCE.md` ("Object-diagram probes"). The emitter
//! follows the jar's structure: the root cluster color reservation, root nodes in
//! declaration order (object diagrams have no clusters), then edges in
//! `getOrderedLinks` order with four colors each. DOT start is the written
//! left-hand name (`ObjectLink::reversed_arrow`), so a reversed arrow draws its
//! filled head — or its owner-side diamond, which the parser normalizes onto
//! `from` — at the DOT start. Object nodes are plain `shape=rect` boxes: svek
//! draws all node text itself, so the DOT carries only dimensions and the scene
//! mapping reproduces the centred underlined name block and the left-aligned
//! fields. Only the default diagram font size (14) is reproduced; other sizes,
//! stereotype captions and `map` nodes (probed: graphviz inflates
//! svek's plaintext table boxes, which graphviz-pure extraction cannot
//! reproduce) are rejected with `UnsupportedFeature` (see [`emit`]).
//!
//! The family-agnostic half of the pipeline — graphviz JSON extraction, ink origin/flip,
//! spline trimming, marker/label geometry, and the shared scene rendering of
//! title/clusters/edges — lives in [`super::common`]. This module keeps the
//! object-specific `emit`, color allocation, node-box scene mapping, and marker
//! selection for link kinds.

use super::common::{
    self, ColorCounter, LABEL_MARGIN, LABEL_SIZE, Marker, SELF_LABEL_MARGIN, hex_color, inches,
    line_height, trunc, uid,
};
use crate::domain::object::{
    ObjectDiagram, ObjectLink, ObjectLinkKind, ObjectNode, ObjectNodeKind,
};
use crate::domain::scene::pt;
use crate::layout::geometry::PlacedGraph;
use crate::layout::{font_metrics, text};
use crate::{Diagnostic, DiagnosticCode, GraphDirection, Limits, Owner, Scene, TextMeasurer};

/// The only diagram font size this emitter reproduces, equal to the resolved default
/// (`Presentation::default().font_size`); same rationale as the class backend.
const DEFAULT_FONT_SIZE: f64 = 14.0;

/// The root cluster consumes four colors but is never printed (same reservation as
/// class/component: the first node color is 6).
const ROOT_CLUSTER_COLORS: usize = 4;

/// Name header padding: 7 per side (the box width term is `name + 14`).
const NAME_SIDE_PADDING: f64 = 7.0;
/// The name block is one line height plus 4 above the first baseline term.
const NAME_BLOCK_PADDING: f64 = 4.0;
/// First name baseline below the node top (probed: 16.534 in every reference;
/// the underline sits [`UNDERLINE_OFFSET`] below the last name baseline, so the
/// underline lands exactly on the name-block bottom).
const NAME_BASELINE_OFFSET: f64 = 16.534;
const UNDERLINE_OFFSET: f64 = 5.076;
/// Fields are left-aligned 6 below the node left edge; the box width term is
/// `field + 12` (6 per side).
const FIELD_SIDE_PADDING: f64 = 6.0;
/// First field baseline below the name-block bottom (same `AtomText` term as the
/// class member compartments).
const FIELD_FIRST_BASELINE_OFFSET: f64 = 18.534;
/// Bottom padding below a fields block; a node without fields reserves 16.
const FIELD_BLOCK_BOTTOM: f64 = 8.0;
const NO_FIELDS_BOTTOM: f64 = 16.0;

/// A measured box in pixels.
#[derive(Clone, Copy)]
struct Dimensions {
    width: f64,
    height: f64,
}

/// The four colors the jar allocates per edge, in allocation order.
#[derive(Clone, Copy)]
struct EdgeColors {
    line: u32,
    label: u32,
    tail: u32,
    head: u32,
}

/// Color allocation results, indexed by node for emission.
struct Allocation {
    /// Node colors by node index (uid derives from the color as `sh{:04}`).
    node_colors: Vec<u32>,
    /// Note colors by note index, allocated after all nodes.
    note_colors: Vec<u32>,
    /// Counter state after node/note allocation; edges continue from here.
    counter: ColorCounter,
}

/// Emits the svek DOT string for `model`.
///
/// `font_size` is the resolved object-diagram font size used for node text (the
/// model carries no font size; the caller passes `Presentation::font_size`).
/// Edge/cardinality labels use the fixed [`LABEL_SIZE`].
///
/// Returns `UnsupportedFeature` for stereotype captions, `map` nodes, and any
/// diagram font size other than the default (see [`DEFAULT_FONT_SIZE`]). Graph
/// notes are emitted by [`super::notes`].
pub(crate) fn emit(model: &ObjectDiagram, font_size: f64) -> Result<String, Diagnostic> {
    if font_size != DEFAULT_FONT_SIZE {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "non-default diagram font sizes are not supported in dot-engine object output",
        ));
    }
    if model.nodes.iter().any(|node| node.stereotype.is_some()) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "stereotype captions are not supported in dot-engine object output",
        ));
    }
    if model
        .nodes
        .iter()
        .any(|node| node.kind == ObjectNodeKind::Map)
    {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "map nodes are not supported in dot-engine object output",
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
    // Same fixed separators as class/component: every object link is length 2
    // (non-horizontal) with single-line labels, so both dzetas stay below the
    // minimums (verified across the probe corpus).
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
    // printCluster1/printCluster2 emit no clusters for object diagrams: the
    // root nodes print first, in declaration order, then note nodes.
    for index in 0..model.nodes.len() {
        push_node_line(&mut out, &sizes[index], allocation.node_colors[index]);
    }
    for (index, note) in model.notes.iter().enumerate() {
        super::notes::note_node(&mut out, note, allocation.note_colors[index]);
    }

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

fn allocate(model: &ObjectDiagram) -> Allocation {
    let mut counter = ColorCounter::new();
    // The root cluster consumes four colors and is never printed.
    for _ in 0..ROOT_CLUSTER_COLORS {
        counter.value();
    }
    let node_colors = model.nodes.iter().map(|_| counter.value()).collect();
    // Note nodes, allocated after all family nodes (probed: note colors
    // follow the last family node, before any edge color).
    let note_colors: Vec<u32> = model.notes.iter().map(|_| counter.value()).collect();
    Allocation {
        node_colors,
        note_colors,
        counter,
    }
}

/// The jar's `getOrderedLinks`/`addLinkNew` order over the links (shared
/// unordered pairs group; see [`common::ordered_link_indices`]).
fn ordered_link_indices(links: &[ObjectLink]) -> Vec<usize> {
    common::ordered_link_indices(links, |link| {
        (link.from.min(link.to), link.from.max(link.to))
    })
}

/// Node box geometry. The name block is centered per line with 7 per side; the
/// fields compartment is left-aligned with 6 per side. The width is the larger
/// of the two terms (a fields-only node still reserves the name padding, and an
/// empty name falls back to the padding); the height stacks the name block, the
/// fields compartment, or the no-fields bottom reserve.
fn node_dimensions(node: &ObjectNode, font_size: f64, line_h: f64) -> Dimensions {
    let name_lines = node.label.split('\n').count();
    let name_width = node
        .label
        .split('\n')
        .map(|line| font_metrics::measure(line, font_size).width)
        .fold(0.0, f64::max);
    let header_width = name_width + 2.0 * NAME_SIDE_PADDING;
    let name_block_height = name_lines as f64 * line_h + NAME_BLOCK_PADDING;
    if node.fields.is_empty() {
        return Dimensions {
            width: header_width,
            height: name_block_height + NO_FIELDS_BOTTOM,
        };
    }
    let field_width = node
        .fields
        .iter()
        .map(|field| font_metrics::measure(&field.text, font_size).width)
        .fold(0.0, f64::max);
    let body_width = field_width + 2.0 * FIELD_SIDE_PADDING;
    Dimensions {
        width: header_width.max(body_width),
        height: name_block_height + node.fields.len() as f64 * line_h + FIELD_BLOCK_BOTTOM,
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
    link: &ObjectLink,
    allocation: &Allocation,
    colors: EdgeColors,
) {
    // DOT start = the written left-hand name: for a reversed arrow the model's
    // `to` is the written left-hand name; cardinalities follow the same sides.
    let (start, end) = if link.reversed_arrow {
        (link.to, link.from)
    } else {
        (link.from, link.to)
    };
    let (tail, head) = if link.reversed_arrow {
        (
            link.to_cardinality.as_deref(),
            link.from_cardinality.as_deref(),
        )
    } else {
        (
            link.from_cardinality.as_deref(),
            link.to_cardinality.as_deref(),
        )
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
        // Multi-line labels: the table reserves the widest line and one line
        // height per line (probed: a three-line label emits WIDTH = widest + 2,
        // HEIGHT = 3 × line_height + 2).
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

/// Lays an object diagram out with the dot engine: [`emit`] the svek DOT, run it
/// through `graphviz-pure` (parse, `dot` layout, JSON render), then map the JSON
/// geometry onto a [`Scene`]. Limits and error mapping follow the class backend.
pub(crate) fn layout<M: TextMeasurer>(
    model: &ObjectDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let element_count = model.nodes.len()
        + model.links.len()
        + model.notes.len()
        + model.nodes.iter().map(|n| n.fields.len()).sum::<usize>();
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
    // Family identity map for the shared extractor: node uid -> index, emit-order
    // edge position -> link index, and the DOT endpoints each link must connect.
    // Recomputes the same deterministic allocation `emit` used.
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
    // Object nodes are all node boxes; no pseudostate glyphs.
    let mut node_glyphs = vec![false; model.nodes.len()];
    node_glyphs.resize(node_glyphs.len() + model.notes.len(), true);
    // Object diagrams emit no clusters.
    let cluster_frames: Vec<String> = Vec::new();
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
    let placed = common::extract_placed(
        common::PlacedIdentity {
            node_uids: &node_uids,
            node_glyphs: &node_glyphs,
            cluster_frames: &cluster_frames,
            // No clusters; the flag is inert.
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

/// Renders the placed object geometry onto a [`Scene`]: the family-agnostic
/// title, edge splines, markers, labels and cardinality labels come from
/// [`common::render_placed_common`] (object style); the object boxes (centered
/// underlined name block, left-aligned fields) are drawn here, last, so they sit
/// above edges as in the reference.
fn render_placed<M: TextMeasurer>(
    model: &ObjectDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
    placed: PlacedGraph,
) -> Result<Scene, Diagnostic> {
    let mut scene = Scene::new(limits, m.presentation);
    let clusters: Vec<common::CommonCluster> = Vec::new();
    let mut edges: Vec<common::CommonEdge> = model
        .links
        .iter()
        .map(|link| common::CommonEdge {
            label: &link.label,
            from_cardinality: link.from_cardinality.as_deref(),
            to_cardinality: link.to_cardinality.as_deref(),
            reversed: link.reversed_arrow,
            from_node: link.from,
            to_node: link.to,
            dashed: matches!(
                link.kind,
                ObjectLinkKind::Dependency | ObjectLinkKind::DashedAssociation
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
        common::FamilyStyle::Object,
    )?;
    let line_h = line_height(m.presentation.font_size);
    for (index, node) in model.nodes.iter().enumerate() {
        let bounds = placed.nodes[index];
        scene.with_owner(Owner::Node(index), |scene| {
            scene.node(bounds, "object")?;
            // Name block: each line centered in the box, one underline across the
            // full inner width at the block bottom (last baseline + 5.076).
            let name_lines: Vec<&str> = node.label.split('\n').collect();
            let mut last_baseline = bounds.y + NAME_BASELINE_OFFSET;
            for (line_index, line) in name_lines.iter().enumerate() {
                let metrics = text::measure(m, line)?;
                let baseline = bounds.y + NAME_BASELINE_OFFSET + line_index as f64 * line_h;
                last_baseline = baseline;
                let x = bounds.x + (bounds.width - metrics.width) / 2.0;
                text::draw(scene, m, line, x, baseline - metrics.ascent)?;
            }
            let underline_y = last_baseline + UNDERLINE_OFFSET;
            scene.line(
                vec![
                    pt(bounds.x + 1.0, underline_y),
                    pt(bounds.x + bounds.width - 1.0, underline_y),
                ],
                false,
            )?;
            // Fields compartment: left-aligned below the name block, one line
            // height per field.
            let block_bottom = bounds.y + name_lines.len() as f64 * line_h + NAME_BLOCK_PADDING;
            for (field_index, field) in node.fields.iter().enumerate() {
                let metrics = text::measure(m, &field.text)?;
                let baseline =
                    block_bottom + FIELD_FIRST_BASELINE_OFFSET + field_index as f64 * line_h;
                text::draw(
                    scene,
                    m,
                    &field.text,
                    bounds.x + FIELD_SIDE_PADDING,
                    baseline - metrics.ascent,
                )?;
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

/// The owner-side diamonds sit at the model `from` end, which is the DOT start
/// when the arrow is written in model direction and the DOT end when reversed;
/// the filled heads sit at the model `to` end on the opposite sides.
fn marker_at_start(link: &ObjectLink) -> Option<Marker> {
    match link.kind {
        ObjectLinkKind::Aggregation if !link.reversed_arrow => Some(Marker::HollowDiamond),
        ObjectLinkKind::Composition if !link.reversed_arrow => Some(Marker::Diamond),
        ObjectLinkKind::Directed | ObjectLinkKind::Dependency if link.reversed_arrow => {
            Some(Marker::FilledHead)
        }
        _ => None,
    }
}

fn marker_at_end(link: &ObjectLink) -> Option<Marker> {
    match link.kind {
        ObjectLinkKind::Aggregation if link.reversed_arrow => Some(Marker::HollowDiamond),
        ObjectLinkKind::Composition if link.reversed_arrow => Some(Marker::Diamond),
        ObjectLinkKind::Directed | ObjectLinkKind::Dependency if !link.reversed_arrow => {
            Some(Marker::FilledHead)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::{GraphNote, GraphNoteSide};
    use crate::domain::object::ObjectField;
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

    fn object(label: &str, fields: Vec<ObjectField>) -> ObjectNode {
        ObjectNode {
            alias: label.to_string(),
            label: label.to_string(),
            stereotype: None,
            kind: ObjectNodeKind::Object,
            fields,
            entries: Vec::new(),
            span: span(),
            context: Vec::new(),
        }
    }

    fn field(text: &str) -> ObjectField {
        ObjectField {
            text: text.to_string(),
            span: span(),
            context: Vec::new(),
        }
    }

    fn link(
        from: usize,
        to: usize,
        kind: ObjectLinkKind,
        label: &str,
        reversed: bool,
    ) -> ObjectLink {
        ObjectLink {
            from,
            to,
            kind,
            label: label.to_string(),
            from_cardinality: None,
            to_cardinality: None,
            span: span(),
            context: Vec::new(),
            reversed_arrow: reversed,
        }
    }

    fn model(nodes: Vec<ObjectNode>, links: Vec<ObjectLink>) -> ObjectDiagram {
        ObjectDiagram {
            nodes,
            links,
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
        }
    }

    /// Pinned from the reference DOT for `object A / object B / A --> B : link`:
    /// nodes 6/7 (a single-line name reserves `name + 14` width and
    /// `line_height + 4 + 16` height), edge line color 8 with label color 9,
    /// width `trunc(measure("link", 13) + 2)`.
    #[test]
    fn emit_two_object_model_matches_pinned_dot() {
        let diagram = model(
            vec![object("A", Vec::new()), object("B", Vec::new())],
            vec![link(0, 1, ObjectLinkKind::Directed, "link", false)],
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        let width = inches(font_metrics::measure("A", FONT_SIZE).width + 2.0 * NAME_SIDE_PADDING);
        let height = inches(line_height(FONT_SIZE) + NAME_BLOCK_PADDING + NO_FIELDS_BOTTOM);
        let label_width =
            trunc(font_metrics::measure("link", LABEL_SIZE).width + 2.0 * LABEL_MARGIN);
        assert_eq!(
            dot,
            format!(
                "digraph unix {{\nnodesep=0.486111;\nranksep=0.833333;\nremincross=true;\nsearchsize=500;\nsh0006 [shape=rect,label=\"\",width={width},height={height},color=\"#000006\"];\nsh0007 [shape=rect,label=\"\",width={width},height={height},color=\"#000007\"];\nsh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000008\",label=<<TABLE BGCOLOR=\"#000009\" FIXEDSIZE=\"TRUE\" WIDTH=\"{label_width}\" HEIGHT=\"18\"><TR><TD></TD></TR></TABLE>>];\n\n}}"
            )
        );
    }

    /// A fields block reserves `fields × line_height + 8` below the name block;
    /// the width takes the larger of the name (`+14`) and field (`+12`) terms —
    /// pinned by object-fields: `order : Order` with `status = "open"` is
    /// 106.391 wide (the field term wins).
    #[test]
    fn emit_fields_block_dimensions() {
        let diagram = model(
            vec![object("order : Order", vec![field("status = \"open\"")])],
            Vec::new(),
        );
        let line_h = line_height(FONT_SIZE);
        let sizes = node_dimensions(&diagram.nodes[0], FONT_SIZE, line_h);
        let name_width =
            font_metrics::measure("order : Order", FONT_SIZE).width + 2.0 * NAME_SIDE_PADDING;
        let field_width =
            font_metrics::measure("status = \"open\"", FONT_SIZE).width + 2.0 * FIELD_SIDE_PADDING;
        assert!(
            name_width < field_width,
            "test data must let the field term win"
        );
        assert_eq!(sizes.width, field_width);
        // Height: one name line + one field row.
        assert_eq!(
            sizes.height,
            line_h + NAME_BLOCK_PADDING + line_h + FIELD_BLOCK_BOTTOM
        );
    }

    /// A reversed arrow emits the written left-hand name as the DOT start, so the
    /// owner-side diamond (normalized onto `from`) lands at the DOT end
    /// (probed: `A --* B`).
    #[test]
    fn emit_reversed_arrow_uses_written_left_as_start() {
        // `A --* B` normalizes to from = B (owner), to = A, reversed = true.
        let diagram = model(
            vec![object("A", Vec::new()), object("B", Vec::new())],
            vec![link(1, 0, ObjectLinkKind::Composition, "powers", true)],
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        assert!(
            dot.contains("sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000008\""),
            "{dot}"
        );
        let reversed = &diagram.links[0];
        assert_eq!(marker_at_start(reversed), None);
        assert_eq!(marker_at_end(reversed), Some(Marker::Diamond));
    }

    /// Cardinality tables follow the DOT sides: on a reversed arrow the model
    /// `to`-end cardinality is the DOT tail label.
    #[test]
    fn emit_reversed_arrow_swaps_cardinality_sides() {
        let mut diagram = model(
            vec![object("A", Vec::new()), object("B", Vec::new())],
            vec![link(1, 0, ObjectLinkKind::Directed, "", true)],
        );
        diagram.links[0].from_cardinality = Some("1".to_string());
        diagram.links[0].to_cardinality = Some("many".to_string());
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        // DOT start = to (A, sh0006): its cardinality ("many") is the tail label.
        // Edge color slots after nodes 6/7: line 8, label 9, tail 10, head 11.
        let tail_width = trunc(font_metrics::measure("many", LABEL_SIZE).width);
        let head_width = trunc(font_metrics::measure("1", LABEL_SIZE).width);
        assert!(
            dot.contains(&format!(
                "taillabel=<<TABLE BGCOLOR=\"#00000A\" FIXEDSIZE=\"TRUE\" WIDTH=\"{tail_width}\" HEIGHT=\"16\">"
            )) && dot.contains(&format!(
                "headlabel=<<TABLE BGCOLOR=\"#00000B\" FIXEDSIZE=\"TRUE\" WIDTH=\"{head_width}\" HEIGHT=\"16\">"
            )),
            "{dot}"
        );
    }

    /// Marker selection per link kind: diamonds at the model `from` (owner) end,
    /// filled heads at the model `to` end, both flipping sides on reversed arrows.
    #[test]
    fn marker_selection_per_link_kind() {
        let cases = [
            (ObjectLinkKind::Association, false, None, None),
            (ObjectLinkKind::DashedAssociation, false, None, None),
            (
                ObjectLinkKind::Directed,
                false,
                None,
                Some(Marker::FilledHead),
            ),
            (
                ObjectLinkKind::Dependency,
                false,
                None,
                Some(Marker::FilledHead),
            ),
            (
                ObjectLinkKind::Aggregation,
                false,
                Some(Marker::HollowDiamond),
                None,
            ),
            (
                ObjectLinkKind::Composition,
                false,
                Some(Marker::Diamond),
                None,
            ),
            (
                ObjectLinkKind::Directed,
                true,
                Some(Marker::FilledHead),
                None,
            ),
            (
                ObjectLinkKind::Dependency,
                true,
                Some(Marker::FilledHead),
                None,
            ),
            (
                ObjectLinkKind::Aggregation,
                true,
                None,
                Some(Marker::HollowDiamond),
            ),
            (
                ObjectLinkKind::Composition,
                true,
                None,
                Some(Marker::Diamond),
            ),
        ];
        for (kind, reversed, start, end) in cases {
            let link = link(0, 1, kind, "", reversed);
            assert_eq!(
                marker_at_start(&link),
                start,
                "{kind:?} reversed={reversed}"
            );
            assert_eq!(marker_at_end(&link), end, "{kind:?} reversed={reversed}");
        }
    }

    #[test]
    fn emit_note_emits_note_node_and_connector() {
        let mut diagram = model(vec![object("A", Vec::new())], Vec::new());
        diagram.notes.push(GraphNote {
            target: 0,
            side: GraphNoteSide::Left,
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
    fn emit_rejects_stereotypes() {
        let mut diagram = model(vec![object("A", Vec::new())], Vec::new());
        diagram.nodes[0].stereotype = Some("entity".to_string());
        let error = emit(&diagram, FONT_SIZE).expect_err("stereotypes must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
    }

    #[test]
    fn emit_rejects_maps() {
        let mut diagram = model(vec![object("A", Vec::new())], Vec::new());
        diagram.nodes[0].kind = ObjectNodeKind::Map;
        let error = emit(&diagram, FONT_SIZE).expect_err("maps must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
    }

    #[test]
    fn emit_rejects_non_default_font_size() {
        let diagram = model(vec![object("A", Vec::new())], Vec::new());
        for font_size in [13.0, 15.0, 16.0, 20.0] {
            let error =
                emit(&diagram, font_size).expect_err("non-default font sizes must be rejected");
            assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
        }
        assert!(emit(&diagram, FONT_SIZE).is_ok());
    }

    /// Every acceptance fixture's emitted DOT, after `normalize_dot`, must be
    /// byte-for-byte identical to the pinned reference `.dot` (which has no
    /// trailing newline, matching `emit`).
    #[test]
    fn object_fixture_dot_equality() {
        use crate::adapters::memory::DenyIncludes;
        use crate::layout::dot_engine::normalize_dot;
        use crate::{Diagram, Options, Pipeline, SourceDocument};
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/dot-engine");
        for name in [
            "object-basic",
            "object-lr",
            "object-fields",
            "object-ownership",
            "object-self-parallel",
            "object-topology",
            "object-aliases",
            "object-escapes",
            "object-notes",
            "object-note-bottom",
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
            let Diagram::Object(model) = &validated.diagrams()[0].model else {
                panic!("{name} is not an object diagram");
            };
            let expected = std::fs::read_to_string(format!("{dir}/{name}.dot")).unwrap();
            assert_eq!(
                normalize_dot(&emit(model, FONT_SIZE).unwrap()),
                normalize_dot(&expected),
                "{name}: emitted DOT differs from reference"
            );
        }
    }
}
