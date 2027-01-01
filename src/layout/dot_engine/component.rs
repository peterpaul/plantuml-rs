//! svek component DOT emission: reproduces the pinned reference jar's `svek.dot`
//! string for component diagrams so `graphviz-pure` yields PlantUML-exact geometry.
//!
//! Every formula in this module was probed against the pinned jar and recorded in
//! `tests/reference/dot-engine/EVIDENCE.md` ("Component-diagram probes"). The emitter
//! follows the jar's structure: root cluster color reservation, package clusters in
//! declaration order (frame/title/two reserved colors, then direct nodes), unpackaged
//! root nodes, then edges in `getOrderedLinks` order with four colors each. Unlike
//! state diagrams, node order is first-mention (model) order throughout — probes
//! `q-order-bracket`/`q-order-bracket2` show explicit declarations do *not* move
//! ahead of implicit bracket nodes. DOT start is the written left-hand name
//! (`ComponentLink::reversed_arrow`), so a reversed arrow draws its filled head at
//! the DOT start. Lollipop interfaces are `shape=plaintext` tables whose circle
//! cell carries `PORT="h"`; every incident edge uses the `:h` port on that end.
//! Only the default diagram font size (14) is reproduced; other sizes,
//! stereotypes, and interface self-loops/parallel links (probed jar quirks that
//! switch interfaces to an 18×18 rect or class box) are rejected with
//! `UnsupportedFeature` (see [`emit`]).
//!
//! The family-agnostic half of the pipeline — graphviz JSON extraction, ink origin/flip,
//! spline trimming, marker/label geometry, and the shared scene rendering of
//! title/clusters/edges — lives in [`super::common`]. This module keeps the
//! component-specific `emit`, color allocation, node-box scene mapping, and marker
//! selection for link kinds.

use super::common::{
    self, ColorCounter, LABEL_MARGIN, LABEL_SIZE, Marker, SELF_LABEL_MARGIN, hex_color, inches,
    line_height, trunc, uid,
};
use crate::domain::component::{
    ComponentDiagram, ComponentLink, ComponentLinkKind, ComponentNodeKind,
};
use crate::layout::geometry::PlacedGraph;
use crate::layout::{font_metrics, text};
use crate::{
    Diagnostic, DiagnosticCode, GraphDirection, Limits, Owner, Primitive, Scene, TextMeasurer,
};

/// The only diagram font size this emitter reproduces, equal to the resolved default
/// (`Presentation::default().font_size`); same rationale as the class backend.
const DEFAULT_FONT_SIZE: f64 = 14.0;

/// The root cluster consumes four colors but is never printed.
const ROOT_CLUSTER_COLORS: usize = 4;
/// Each package cluster allocates frame, title, and two reserved colors before its
/// direct nodes.
const CLUSTER_RESERVED_COLORS: usize = 2;
/// Cluster title height = line height minus 5 (probed: `HEIGHT="12"` at size 14).
const CLUSTER_TITLE_HEIGHT: f64 = 5.0;

/// Component box width = widest label line + 40 (probed: "Public API" 64.586 → 104.586).
const NODE_WIDTH_PAD: f64 = 40.0;
/// Component box height base: `30 + lines × line_height(14)` (probed: one line →
/// 47.609375, two lines → 65.21875).
const NODE_HEIGHT_BASE: f64 = 30.0;
/// First label-line baseline below the node top (probed: rect.y + 34.534).
const NODE_LABEL_BASELINE: f64 = 34.534;
/// Label left inset from the node box (probed: rect.x + 15).
const NODE_LABEL_LEFT: f64 = 15.0;
/// Header-icon body: 15×10 at (right − 20, top + 5), with two 4×2 tabs at
/// (body.x − 2, body.y + 2) and (body.x − 2, body.y + 6).
const ICON_WIDTH: f64 = 15.0;
const ICON_HEIGHT: f64 = 10.0;
const ICON_RIGHT_MARGIN: f64 = 20.0;
const ICON_TOP_OFFSET: f64 = 5.0;
const ICON_TAB_WIDTH: f64 = 4.0;
const ICON_TAB_HEIGHT: f64 = 2.0;
const ICON_TAB_LEFT_OFFSET: f64 = 2.0;
/// Interface circle diameter; the 18×18 table cell centres a 16px ellipse.
const INTERFACE_DIAMETER: f64 = 16.0;
const INTERFACE_CELL: f64 = 18.0;
/// Interface label baseline below the ellipse centre (probed: 31.533).
const INTERFACE_LABEL_BASELINE: f64 = 31.533;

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
    #[allow(dead_code)]
    tail: u32,
    #[allow(dead_code)]
    head: u32,
}

/// Per-package cluster colors (frame and title; the reserved slots are never printed).
#[derive(Clone, Copy)]
struct ClusterColors {
    frame: u32,
    title: u32,
}

/// Color allocation results, indexed by node/package for emission.
struct Allocation {
    node_colors: Vec<u32>,
    cluster_colors: Vec<ClusterColors>,
    note_colors: Vec<u32>,
    counter: ColorCounter,
}

/// Emits the svek DOT string for `model`.
///
/// Returns `UnsupportedFeature` for stereotypes, multi-line interface labels,
/// interface self-loops and parallel links to an interface, and for any diagram
/// font size other than the default. Interface bodies, ports and sockets are
/// rejected earlier by the frontend, which has no model for them. Graph notes
/// are emitted by [`super::notes`].
pub(crate) fn emit(model: &ComponentDiagram, font_size: f64) -> Result<String, Diagnostic> {
    if font_size != DEFAULT_FONT_SIZE {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "non-default diagram font sizes are not supported in dot-engine component output",
        ));
    }
    if model.nodes.iter().any(|node| node.stereotype.is_some()) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "stereotype captions are not supported in dot-engine component output",
        ));
    }
    if model
        .nodes
        .iter()
        .any(|node| node.kind == ComponentNodeKind::Interface && node.label.contains('\n'))
    {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "multi-line interface labels are not supported in dot-engine component output",
        ));
    }
    // Probed jar quirks (see EVIDENCE.md): an interface on a self-loop alone becomes
    // a class box, and parallel links between one unordered pair switch the
    // interface to an 18×18 rect without `:h` ports. Both are gated rather than
    // reproduced from an incompletely probed trigger.
    for link in &model.links {
        if link.from == link.to
            && model
                .nodes
                .get(link.from)
                .is_some_and(|node| node.kind == ComponentNodeKind::Interface)
        {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "self-loops on interfaces are not supported in dot-engine component output",
            ));
        }
    }
    for (index, link) in model.links.iter().enumerate() {
        let pair = (link.from.min(link.to), link.from.max(link.to));
        if !model
            .nodes
            .get(pair.0)
            .is_some_and(|node| node.kind == ComponentNodeKind::Interface)
            && !model
                .nodes
                .get(pair.1)
                .is_some_and(|node| node.kind == ComponentNodeKind::Interface)
        {
            continue;
        }
        if model.links[..index]
            .iter()
            .any(|other| (other.from.min(other.to), other.from.max(other.to)) == pair)
        {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "parallel links to an interface are not supported in dot-engine component output",
            ));
        }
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
    // Unpackaged root nodes print first, in model order (allocated after
    // clusters), then note nodes, then the package clusters.
    for (index, node) in model.nodes.iter().enumerate() {
        if node.package.is_none() {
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
    let direct_nodes = package_indices(model);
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
            model,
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

fn allocate(model: &ComponentDiagram) -> Allocation {
    let mut counter = ColorCounter::new();
    for _ in 0..ROOT_CLUSTER_COLORS {
        counter.value();
    }
    let mut node_colors = vec![0; model.nodes.len()];
    let mut cluster_colors = vec![ClusterColors { frame: 0, title: 0 }; model.packages.len()];
    let direct_nodes = package_indices(model);
    // Packages are flat (no parent field); iterating in declaration order is
    // inherently iterative — there is no tree to recurse over.
    for (index, _package) in model.packages.iter().enumerate() {
        cluster_colors[index].frame = counter.value();
        cluster_colors[index].title = counter.value();
        for _ in 0..CLUSTER_RESERVED_COLORS {
            counter.value();
        }
        for &node_index in &direct_nodes[index] {
            node_colors[node_index] = counter.value();
        }
    }
    // Unpackaged root nodes, allocated after all clusters but printed before them
    // (probed: component-packages Driver takes color 18, after both packages).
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

/// Direct-node index per package, in model (first-mention) order.
fn package_indices(model: &ComponentDiagram) -> Vec<Vec<usize>> {
    let mut direct_nodes = vec![Vec::new(); model.packages.len()];
    for (index, node) in model.nodes.iter().enumerate() {
        if let Some(package) = node.package {
            direct_nodes[package].push(index);
        }
    }
    direct_nodes
}

/// The jar's `getOrderedLinks` order over the links (shared unordered pairs group;
/// see [`common::ordered_link_indices`]).
fn ordered_link_indices(links: &[ComponentLink]) -> Vec<usize> {
    common::ordered_link_indices(links, |link| {
        (link.from.min(link.to), link.from.max(link.to))
    })
}

/// The dot node box for a component: a plain `shape=rect` sized from its label.
/// Interfaces are emitted as `shape=plaintext` tables instead; their dimensions
/// are the table's, so [`node_dimensions`] is only called for components.
fn node_dimensions(
    node: &crate::domain::component::ComponentNode,
    font_size: f64,
    line_h: f64,
) -> Dimensions {
    let mut max_width: f64 = 0.0;
    let mut lines = 0usize;
    for line in node.label.split('\n') {
        max_width = max_width.max(font_metrics::measure(line, font_size).width);
        lines += 1;
    }
    Dimensions {
        width: max_width + NODE_WIDTH_PAD,
        height: NODE_HEIGHT_BASE + lines as f64 * line_h,
    }
}

fn push_node_line(
    out: &mut String,
    node: &crate::domain::component::ComponentNode,
    dimensions: &Dimensions,
    color: u32,
) {
    match node.kind {
        ComponentNodeKind::Component => {
            out.push_str(&format!(
                "{uid} [shape=rect,label=\"\",width={width},height={height},color=\"{color}\"];\n",
                uid = uid(color),
                width = inches(dimensions.width),
                height = inches(dimensions.height),
                color = hex_color(color),
            ));
        }
        ComponentNodeKind::Interface => {
            // The 3×3 table reserves one line height above and below an 18×18
            // circle cell; the side cells fill the label width equally (floored
            // at 0.5 for short labels). The extra blank line after the node is
            // part of the reference DOT text.
            let side = ((font_metrics::measure(&node.label, DEFAULT_FONT_SIZE).width
                - INTERFACE_CELL)
                / 2.0)
                .max(0.5);
            out.push_str(&format!(
                "{uid} [shape=plaintext,label=<<TABLE BORDER=\"0\" CELLBORDER=\"0\" CELLSPACING=\"0\" CELLPADDING=\"0\"><TR><TD></TD><TD FIXEDSIZE=\"TRUE\" WIDTH=\"1.0\" HEIGHT=\"17.609375\"></TD><TD></TD></TR><TR><TD FIXEDSIZE=\"TRUE\" WIDTH=\"{side}\" HEIGHT=\"1.0\"></TD><TD BGCOLOR=\"{color}\" FIXEDSIZE=\"TRUE\" WIDTH=\"18.0\" HEIGHT=\"18.0\" PORT=\"h\"></TD><TD FIXEDSIZE=\"TRUE\" WIDTH=\"{side}\" HEIGHT=\"1.0\"></TD></TR><TR><TD></TD><TD FIXEDSIZE=\"TRUE\" WIDTH=\"1.0\" HEIGHT=\"17.609375\"></TD><TD></TD></TR></TABLE>>];\n\n",
                uid = uid(color),
                side = side,
                color = hex_color(color),
            ));
        }
    }
}

/// Emits package clusters in declaration order, each with the class `p0`/`p1`
/// protection wrappers and its direct nodes in model order.
fn push_clusters(
    out: &mut String,
    model: &ComponentDiagram,
    allocation: &Allocation,
    sizes: &[Dimensions],
    font_size: f64,
    direct_nodes: &[Vec<usize>],
) {
    for (index, _package) in model.packages.iter().enumerate() {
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
    model: &ComponentDiagram,
    link: &ComponentLink,
    allocation: &Allocation,
    colors: EdgeColors,
) {
    // DOT start = the written left-hand name: for a reversed arrow the model's
    // `to` is the written left-hand name. Interface ends carry the `:h` port.
    let (dot_start, dot_end) = if link.reversed_arrow {
        (link.to, link.from)
    } else {
        (link.from, link.to)
    };
    let endpoint = |index: usize| {
        let mut text = uid(allocation.node_colors[index]);
        if model
            .nodes
            .get(index)
            .is_some_and(|node| node.kind == ComponentNodeKind::Interface)
        {
            text.push_str(":h");
        }
        text
    };
    let start = endpoint(dot_start);
    let end = endpoint(dot_end);
    out.push_str(&format!(
        "{start}->{end}[arrowtail=none,arrowhead=none,minlen=1,color=\"{color}\"",
        start = start,
        end = end,
        color = hex_color(colors.line),
    ));
    if !link.label.is_empty() {
        let margin = if dot_start == dot_end {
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

/// Lays a component diagram out with the dot engine: [`emit`] the svek DOT, run it
/// through `graphviz-pure` (parse, `dot` layout, JSON render), then map the JSON
/// geometry onto a [`Scene`]. Limits and error mapping follow the class backend.
pub(crate) fn layout<M: TextMeasurer>(
    model: &ComponentDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let element_count =
        model.nodes.len() + model.links.len() + model.notes.len() + model.packages.len();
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
    // Interfaces are glyphs (a circle in a plaintext table), not node boxes:
    // their ink counts toward the margin as "other" ink.
    let mut node_glyphs: Vec<bool> = model
        .nodes
        .iter()
        .map(|node| node.kind == ComponentNodeKind::Interface)
        .collect();
    node_glyphs.resize(node_glyphs.len() + model.notes.len(), true);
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
    let placed = common::extract_placed(
        common::PlacedIdentity {
            node_uids: &node_uids,
            node_glyphs: &node_glyphs,
            cluster_frames: &cluster_frames,
            // Component package frames are other ink (margin 6), like class.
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

/// Renders the placed component geometry onto a [`Scene`]: the family-agnostic
/// title, package frames/titles, edge splines, markers and labels come from
/// [`common::render_placed_common`] (component style); the component boxes,
/// header icons and interface circles are drawn here, last, so they sit above
/// edges and clusters as in the reference.
fn render_placed<M: TextMeasurer>(
    model: &ComponentDiagram,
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
                ComponentLinkKind::Dependency | ComponentLinkKind::DashedUndirected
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
        common::FamilyStyle::Component,
    )?;
    let line_h = line_height(m.presentation.font_size);
    for (index, node) in model.nodes.iter().enumerate() {
        let bounds = placed.nodes[index];
        scene.with_owner(Owner::Node(index), |scene| {
            match node.kind {
                ComponentNodeKind::Component => {
                    scene.node(bounds, "component")?;
                    // Header icon: body plus two tabs, in the reserved corner.
                    let icon_x = bounds.x + bounds.width - ICON_RIGHT_MARGIN;
                    let icon_y = bounds.y + ICON_TOP_OFFSET;
                    let fill = scene.presentation().node_fill.clone();
                    scene.rect(
                        crate::domain::scene::Bounds {
                            x: icon_x,
                            y: icon_y,
                            width: ICON_WIDTH,
                            height: ICON_HEIGHT,
                        },
                        &fill,
                        "component-icon",
                    )?;
                    for offset in [2.0, 6.0] {
                        scene.rect(
                            crate::domain::scene::Bounds {
                                x: icon_x - ICON_TAB_LEFT_OFFSET,
                                y: icon_y + offset,
                                width: ICON_TAB_WIDTH,
                                height: ICON_TAB_HEIGHT,
                            },
                            &fill,
                            "component-icon",
                        )?;
                    }
                    for (line_index, line) in node.label.split('\n').enumerate() {
                        let baseline = bounds.y + NODE_LABEL_BASELINE + line_index as f64 * line_h;
                        let top = baseline - text::measure(m, line)?.ascent;
                        text::draw(scene, m, line, bounds.x + NODE_LABEL_LEFT, top)?;
                    }
                }
                ComponentNodeKind::Interface => {
                    let centre_x = bounds.x + bounds.width / 2.0;
                    let centre_y = bounds.y + bounds.height / 2.0;
                    scene.push(Primitive::Ellipse {
                        bounds: crate::domain::scene::Bounds {
                            x: centre_x - INTERFACE_DIAMETER / 2.0,
                            y: centre_y - INTERFACE_DIAMETER / 2.0,
                            width: INTERFACE_DIAMETER,
                            height: INTERFACE_DIAMETER,
                        },
                        fill: scene.presentation().node_fill.clone(),
                    })?;
                    let metrics = text::measure(m, &node.label)?;
                    let baseline = centre_y + INTERFACE_LABEL_BASELINE;
                    let top = baseline - metrics.ascent;
                    text::draw(scene, m, &node.label, centre_x - metrics.width / 2.0, top)?;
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

fn marker_at_start(link: &ComponentLink) -> Option<Marker> {
    match link.kind {
        ComponentLinkKind::Directed | ComponentLinkKind::Dependency if link.reversed_arrow => {
            Some(Marker::FilledHead)
        }
        _ => None,
    }
}

fn marker_at_end(link: &ComponentLink) -> Option<Marker> {
    match link.kind {
        ComponentLinkKind::Directed | ComponentLinkKind::Dependency if !link.reversed_arrow => {
            Some(Marker::FilledHead)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::component::{ComponentNode, ComponentPackage};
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

    fn component(label: &str, package: Option<usize>) -> ComponentNode {
        ComponentNode {
            alias: label.to_string(),
            label: label.to_string(),
            stereotype: None,
            kind: ComponentNodeKind::Component,
            package,
            span: span(),
            context: Vec::new(),
        }
    }

    fn interface(label: &str, package: Option<usize>) -> ComponentNode {
        ComponentNode {
            alias: label.to_string(),
            label: label.to_string(),
            stereotype: None,
            kind: ComponentNodeKind::Interface,
            package,
            span: span(),
            context: Vec::new(),
        }
    }

    fn link(
        from: usize,
        to: usize,
        kind: ComponentLinkKind,
        label: &str,
        reversed: bool,
    ) -> ComponentLink {
        ComponentLink {
            from,
            to,
            kind,
            label: label.to_string(),
            reversed_arrow: reversed,
            span: span(),
            context: Vec::new(),
        }
    }

    fn package(alias: &str, label: &str) -> ComponentPackage {
        ComponentPackage {
            alias: alias.to_string(),
            label: label.to_string(),
            span: span(),
            context: Vec::new(),
        }
    }

    fn model(
        nodes: Vec<ComponentNode>,
        links: Vec<ComponentLink>,
        packages: Vec<ComponentPackage>,
    ) -> ComponentDiagram {
        ComponentDiagram {
            nodes,
            links,
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            packages,
        }
    }

    /// Pinned from the reference DOT for `component "Public API" as API /
    /// [Worker] as W / API --> W : submit`: nodes 6/7, edge line color 8 with
    /// label color 9, width `trunc(measure("submit", 13) + 2)`.
    #[test]
    fn emit_two_component_model_matches_pinned_dot() {
        let diagram = model(
            vec![component("Public API", None), component("Worker", None)],
            vec![link(0, 1, ComponentLinkKind::Directed, "submit", false)],
            Vec::new(),
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        let width = trunc(font_metrics::measure("submit", LABEL_SIZE).width + 2.0 * LABEL_MARGIN);
        assert_eq!(
            dot,
            format!(
                "digraph unix {{\nnodesep=0.486111;\nranksep=0.833333;\nremincross=true;\nsearchsize=500;\nsh0006 [shape=rect,label=\"\",width=1.452582,height=0.661241,color=\"#000006\"];\nsh0007 [shape=rect,label=\"\",width=1.182088,height=0.661241,color=\"#000007\"];\nsh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000008\",label=<<TABLE BGCOLOR=\"#000009\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"18\"><TR><TD></TD></TR></TABLE>>];\n\n}}"
            )
        );
    }

    /// A reversed arrow emits the written left-hand name as the DOT start, so
    /// the filled head lands at the DOT start (probed: component-reverse).
    #[test]
    fn emit_reversed_arrow_uses_written_left_as_start() {
        let diagram = model(
            vec![component("Client", None), component("Server", None)],
            vec![link(1, 0, ComponentLinkKind::Directed, "response", true)],
            Vec::new(),
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        assert!(
            dot.contains("sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000008\""),
            "{dot}"
        );
    }

    /// Interfaces emit the plaintext table and `:h` ports on either end
    /// (probed: q-iface-first / q-iface-second).
    #[test]
    fn emit_interface_plaintext_and_ports() {
        let diagram = model(
            vec![interface("Source API", None), component("P", None)],
            vec![link(0, 1, ComponentLinkKind::Undirected, "", false)],
            Vec::new(),
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        assert!(
            dot.contains("sh0006 [shape=plaintext,label=<<TABLE BORDER=\"0\""),
            "{dot}"
        );
        assert!(
            dot.contains("WIDTH=\"26.40673828125\" HEIGHT=\"1.0\""),
            "{dot}"
        );
        assert!(
            dot.contains(
                "BGCOLOR=\"#000006\" FIXEDSIZE=\"TRUE\" WIDTH=\"18.0\" HEIGHT=\"18.0\" PORT=\"h\""
            ),
            "{dot}"
        );
        assert!(dot.contains("sh0006:h->sh0007["), "{dot}");
        // Plaintext nodes carry an extra blank line after them.
        assert!(dot.contains(">>];\n\nsh0007 [shape=rect"), "{dot}");
    }

    /// Package clusters allocate frame/title/two reserved colors then direct
    /// nodes; unpackaged nodes allocate after all clusters but print first
    /// (probed: component-packages Driver color 18).
    #[test]
    fn emit_package_cluster_colors_precede_unpackaged_nodes() {
        let diagram = model(
            vec![
                component("Parser", Some(0)),
                interface("Source API", Some(0)),
                component("Driver", None),
            ],
            vec![link(1, 0, ComponentLinkKind::Undirected, "", false)],
            vec![package("Frontend", "Frontend")],
        );
        let dot = emit(&diagram, FONT_SIZE).expect("emit");
        assert!(dot.contains("sh0011:h->sh0010["), "{dot}");
        assert!(dot.contains("subgraph cluster6p0"), "{dot}");
        assert!(dot.contains("sh0012 [shape=rect"), "{dot}");
        let pos_driver = dot.find("sh0012 [shape=rect").expect("driver");
        let pos_cluster = dot.find("subgraph cluster6p0").expect("cluster");
        assert!(pos_driver < pos_cluster, "{dot}");
        let width = trunc(font_metrics::measure_bold("Frontend", FONT_SIZE).width);
        assert!(
            dot.contains(&format!("WIDTH=\"{width}\" HEIGHT=\"12\"")),
            "{dot}"
        );
    }

    #[test]
    fn emit_note_emits_note_node_and_connector() {
        let mut diagram = model(vec![component("A", None)], Vec::new(), Vec::new());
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
    fn emit_stereotype_is_unsupported() {
        let mut diagram = model(vec![component("A", None)], Vec::new(), Vec::new());
        diagram.nodes[0].stereotype = Some("stereo".to_string());
        let error = emit(&diagram, FONT_SIZE).expect_err("stereotypes must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
    }

    #[test]
    fn emit_interface_parallel_and_self_loop_are_unsupported() {
        let parallel = model(
            vec![interface("Api", None), component("P", None)],
            vec![
                link(0, 1, ComponentLinkKind::Undirected, "", false),
                link(0, 1, ComponentLinkKind::Directed, "", false),
            ],
            Vec::new(),
        );
        assert_eq!(
            emit(&parallel, FONT_SIZE).unwrap_err().code,
            DiagnosticCode::UnsupportedFeature
        );
        let self_loop = model(
            vec![interface("Api", None)],
            vec![link(0, 0, ComponentLinkKind::Undirected, "", false)],
            Vec::new(),
        );
        assert_eq!(
            emit(&self_loop, FONT_SIZE).unwrap_err().code,
            DiagnosticCode::UnsupportedFeature
        );
    }

    #[test]
    fn emit_rejects_non_default_font_size() {
        let diagram = model(vec![component("A", None)], Vec::new(), Vec::new());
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
    fn component_fixture_dot_equality() {
        use crate::adapters::memory::DenyIncludes;
        use crate::layout::dot_engine::normalize_dot;
        use crate::{Diagram, Options, Pipeline, SourceDocument};
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/reference/dot-engine");
        for name in [
            "component-basic",
            "component-lr",
            "component-packages",
            "component-topology",
            "component-aliases",
            "component-labels",
            "component-reverse",
            "component-self-parallel",
            "component-notes",
            "component-note-top",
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
            let Diagram::Component(model) = &validated.diagrams()[0].model else {
                panic!("{name} is not a component diagram");
            };
            let expected = std::fs::read_to_string(format!("{dir}/{name}.dot")).unwrap();
            assert_eq!(
                normalize_dot(&emit(model, FONT_SIZE).unwrap()),
                normalize_dot(&expected),
                "{name}: emitted DOT differs from reference"
            );
        }
    }

    /// Allocation and cluster emission iterate packages and nodes with plain
    /// loops (packages are flat), so a 256 KB stack handles a 10,000-package
    /// model without overflow.
    #[test]
    fn emit_many_packages_is_iterative() {
        let worker = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let depth: usize = 10_000;
                let diagram = model(
                    (0..depth)
                        .map(|k| component(&format!("C{k}"), Some(k)))
                        .collect(),
                    Vec::new(),
                    (0..depth)
                        .map(|k| package(&format!("P{k}"), &format!("P{k}")))
                        .collect(),
                );
                let dot = emit(&diagram, FONT_SIZE).unwrap();
                assert_eq!(
                    dot.matches("subgraph cluster").count(),
                    3 * depth,
                    "each package emits p0, inner and p1 subgraphs"
                );
                // Package k takes frame 6+5k and its node 10+5k; innermost
                // node is 10 + 5*9999 = 50005.
                assert!(dot.contains("sh50005 [shape=rect"), "{dot}");
                assert!(dot.ends_with("\n}"));
            })
            .unwrap();
        worker.join().expect("no stack overflow");
    }
}
