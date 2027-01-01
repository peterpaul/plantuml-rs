//! svek state-machine DOT emission: reproduces the pinned reference jar's `svek.dot`
//! string for state diagrams so `graphviz-pure` yields PlantUML-exact geometry.
//!
//! Every formula in this module was probed against the pinned jar and recorded in
//! `tests/reference/dot-engine/EVIDENCE.md` ("State-diagram probes"). The emitter
//! follows the jar's structure: root cluster color reservation, composite cluster
//! allocation (frame/title/two reserved colors, then direct nodes, pre-order DFS),
//! block-level nodes after all clusters, then edges — colors in `getOrderedLinks`
//! order with four slots each, emission split by arrow token into `->` (lines0,
//! `minlen=0`) before the node block and `-->` (lines1, `minlen=1`) after the
//! clusters.
//!
//! Node order follows the jar's two-pass rule (probes p-order1–p-order5, recorded
//! in EVIDENCE.md): explicit declarations — `state ...`, `<<choice>>`/`<<fork>>`/
//! `<<join>>`/`<<end>>` declarations and `Id : description` statements — first, in
//! declaration-statement order (`StateNode::declaration`); implicit nodes (first
//! mentioned by a transition, including `[*]` pseudostates) after, in first-mention
//! (model index) order. Only the default diagram font size (14) is reproduced;
//! other sizes are rejected with `UnsupportedFeature` (same convention as the
//! class backend).
//!
//! The family-agnostic half of the pipeline — graphviz JSON extraction, ink origin/flip,
//! spline trimming, marker/label geometry, and the shared scene rendering of
//! title/clusters/edges — lives in [`super::common`]. This module keeps the state-specific
//! `emit`, color allocation, node-box scene mapping, and pseudostate glyphs.

use super::common::{
    self, ColorCounter, LABEL_MARGIN, LABEL_SIZE, Marker, SELF_LABEL_MARGIN, hex_color, inches,
    line_height, trunc, uid,
};
use crate::domain::model::{StateDiagram, StateNode, StateNodeKind, StateTransition};
use crate::domain::scene::{Bounds, pt};
use crate::layout::geometry::PlacedGraph;
use crate::layout::{font_metrics, text};
use crate::{
    Diagnostic, DiagnosticCode, GraphDirection, Limits, Owner, Primitive, Scene, StateArrow,
    TextMeasurer,
};

/// The only diagram font size this emitter reproduces, equal to the resolved default
/// (`Presentation::default().font_size`); same rationale as the class backend.
const DEFAULT_FONT_SIZE: f64 = 14.0;

/// The root cluster consumes four colors but is never printed.
const ROOT_CLUSTER_COLORS: usize = 4;
/// Each composite cluster allocates frame, title, and two reserved colors before its
/// direct nodes.
const CLUSTER_RESERVED_COLORS: usize = 2;
/// Cluster title height = line height minus 5 (probed: `HEIGHT="12"` at size 14).
const CLUSTER_TITLE_HEIGHT: f64 = 5.0;

/// Minimum simple-state box side (probed: a one-line state is 50×50).
const NODE_MIN: f64 = 50.0;
/// Simple-state box height base: `37.609375 + (total_lines - 1) × line_height(14)`
/// (probed: 1 label line → 50 via the minimum, 2 → 55.21875, 3 → 72.828125).
const NODE_BASE_HEIGHT: f64 = 37.609375;
/// Simple-state box width base: `max_line_width + 20`, floored at [`NODE_MIN`].
const NODE_WIDTH_PAD: f64 = 20.0;
/// First label-line baseline below the node top (probed: rect.y + 19.534).
const NODE_LABEL_BASELINE: f64 = 19.534;
/// Separator rule below the node top for a one-line label: `27.609375 +
/// (label_lines - 1) × line_height(14)` (probed: 183.829 for a 156.22 box top).
const NODE_SEPARATOR_OFFSET: f64 = 27.609375;
/// Description text left inset from the node box (probed: rect.x + 5).
const DESCRIPTION_LEFT: f64 = 5.0;
/// Corner radius shared by simple-state boxes and composite frames (probed: rx=12.5).
const STATE_RADIUS: f64 = 12.5;
/// Inner-ring inset of the final/end double ellipse (probed: outer r=11, inner r=6).
const END_RING_INSET: f64 = 5.0;

/// Pseudostate dot sizes in points (probed; `inches` converts to DOT inches):
/// initial circle 20pt, final/end circle 22pt, choice diamond 24pt, fork/join bar
/// 80×8pt.
const INITIAL_DOT: f64 = 20.0;
const END_DOT: f64 = 22.0;
const CHOICE_DOT: f64 = 24.0;
const BAR_WIDTH: f64 = 80.0;
const BAR_HEIGHT: f64 = 8.0;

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

/// Per-composite cluster colors (frame and title; the reserved slots are never
/// printed).
#[derive(Clone, Copy)]
struct ClusterColors {
    frame: u32,
    title: u32,
}

/// Color allocation results, indexed by node/composite for emission.
struct Allocation {
    /// Node colors by node index (uid derives from the color as `sh{:04}`).
    node_colors: Vec<u32>,
    /// Cluster colors by composite index.
    cluster_colors: Vec<ClusterColors>,
    /// Note colors by note index, allocated after all nodes.
    note_colors: Vec<u32>,
    /// Counter state after node/cluster/note allocation; edges continue from here.
    counter: ColorCounter,
}

/// Emits the svek DOT string for `model`.
///
/// `font_size` is the resolved state-diagram font size used for node text and cluster
/// titles; edge labels use the fixed [`LABEL_SIZE`]. Returns `UnsupportedFeature` for
/// any diagram font size other than the default (see [`DEFAULT_FONT_SIZE`]). Graph
/// notes are emitted by [`super::notes`].
pub(crate) fn emit(model: &StateDiagram, font_size: f64) -> Result<String, Diagnostic> {
    if font_size != DEFAULT_FONT_SIZE {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "non-default diagram font sizes are not supported in dot-engine state output",
        ));
    }
    // The jar emits a dot cluster for a composite only when a transition
    // crosses its boundary — exactly one endpoint inside the composite
    // (descendant) and the other outside. A composite whose transitions are
    // all internal (or which has none) collapses in the reference DOT to a
    // single frame node with no cluster, children or edges, while this
    // emitter would lay out a real cluster. Probes (2026-12-31, EVIDENCE.md):
    // `state L { state A / state B / A --> B }` collapses, as do the
    // transition-first `[*] --> A` and case-B `state A / A --> B` shapes,
    // whereas entry/exit transitions cluster. First-mention is not the
    // discriminator (case B collapses; crossing shapes first-mention too),
    // so gate on boundary-crossing and reject rather than diverge silently.
    // One pass over transitions: the composites crossed by a transition are
    // the symmetric difference of its endpoints' composite-ancestor chains.
    let mut crossed = vec![false; model.composites.len()];
    for transition in &model.transitions {
        let chain = |index: usize| -> Vec<usize> {
            let mut chain = Vec::new();
            let mut current = model.nodes[index].composite;
            while let Some(composite) = current {
                chain.push(composite);
                current = model.composites[composite].parent;
            }
            chain
        };
        let from_chain = chain(transition.from);
        let to_chain = chain(transition.to);
        // Chains are descending (a parent always has a smaller index than
        // its child), so the symmetric difference is a two-pointer merge.
        let (mut i, mut j) = (0, 0);
        while i < from_chain.len() || j < to_chain.len() {
            let composite = match (from_chain.get(i), to_chain.get(j)) {
                (Some(&a), Some(&b)) if a == b => {
                    i += 1;
                    j += 1;
                    continue;
                }
                (Some(&a), Some(&b)) => {
                    if a > b {
                        i += 1;
                    } else {
                        j += 1;
                    }
                    Some(a.max(b))
                }
                (Some(&a), None) => {
                    i += 1;
                    Some(a)
                }
                (None, Some(&b)) => {
                    j += 1;
                    Some(b)
                }
                (None, None) => unreachable!("loop guard"),
            };
            if let Some(composite) = composite {
                crossed[composite] = true;
            }
        }
    }
    if crossed.iter().any(|&crosses| !crosses) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "a composite state with no transition crossing its boundary is not supported in dot-engine state output",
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

    // Edge colors are allocated once, in the jar's ordered-link sequence over ALL
    // transitions (probes p2/p3/p10: the pair grouping and the color run follow the
    // global order even though emission splits by arrow token); emission then prints
    // the `->` edges (lines0, `minlen=0`) before the node block and the `-->` edges
    // (lines1, `minlen=1`) after the clusters, each group keeping its relative order.
    let order = ordered_edges(model);
    let mut edge_colors = vec![
        EdgeColors {
            line: 0,
            label: 0,
            tail: 0,
            head: 0,
        };
        model.transitions.len()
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
    // Note connector colors follow the transition colors, in note order.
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
    for &index in order
        .iter()
        .filter(|&&i| model.transitions[i].arrow == StateArrow::Direct)
    {
        push_edge_line(
            &mut out,
            &model.transitions[index],
            &allocation,
            edge_colors[index],
        );
    }
    // Horizontal (left/right) note connectors print in lines0, after the
    // Direct edges, in note order.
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

    // Block-level nodes in the jar's two-pass order (explicit declarations
    // first, then implicit nodes in first-mention order), then note nodes.
    for index in two_pass_order(&block_level_indices(model), model) {
        push_node_line(
            &mut out,
            &model.nodes[index],
            &sizes[index],
            allocation.node_colors[index],
        );
    }
    for (index, note) in model.notes.iter().enumerate() {
        super::notes::note_node(&mut out, note, allocation.note_colors[index]);
    }
    let (children, direct_nodes) = composite_indices(model);
    push_clusters(
        &mut out,
        model,
        &allocation,
        &sizes,
        font_size,
        &children,
        &direct_nodes,
    );

    for &index in order
        .iter()
        .filter(|&&i| model.transitions[i].arrow == StateArrow::Standard)
    {
        push_edge_line(
            &mut out,
            &model.transitions[index],
            &allocation,
            edge_colors[index],
        );
    }
    // Vertical (top/bottom) note connectors print in lines1, after the
    // Standard edges, in note order.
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

/// Allocates node and cluster colors: root reservation, then composite clusters in
/// pre-order DFS (frame, title, two reserved colors, direct nodes in two-pass
/// order), then block-level nodes in two-pass order. Edges continue from
/// [`Allocation::counter`].
fn allocate(model: &StateDiagram) -> Allocation {
    let mut counter = ColorCounter::new();
    for _ in 0..ROOT_CLUSTER_COLORS {
        counter.value();
    }
    let mut node_colors = vec![0; model.nodes.len()];
    let mut cluster_colors = vec![ClusterColors { frame: 0, title: 0 }; model.composites.len()];
    let (children, direct_nodes) = composite_indices(model);
    // Pre-order DFS with an explicit stack: the parser bounds composite depth at 16,
    // but emission must stay iterative like the class backend's package walk.
    let mut stack: Vec<usize> = model
        .composites
        .iter()
        .enumerate()
        .filter(|(_, composite)| composite.parent.is_none())
        .map(|(index, _)| index)
        .collect();
    stack.reverse();
    while let Some(index) = stack.pop() {
        cluster_colors[index].frame = counter.value();
        cluster_colors[index].title = counter.value();
        // Reserved slots: allocated but never printed for state clusters.
        for _ in 0..CLUSTER_RESERVED_COLORS {
            counter.value();
        }
        for &node_index in &direct_nodes[index] {
            node_colors[node_index] = counter.value();
        }
        stack.extend(children[index].iter().copied().rev());
    }
    // Block-level nodes, allocated after all clusters in two-pass order
    // (probed: state-composites colors — clusters 6..0x76, block nodes
    // 0x77..0x7D, edges from 0x7E).
    for index in two_pass_order(&block_level_indices(model), model) {
        node_colors[index] = counter.value();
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

/// Composite→children index (declaration order) and composite→direct-node index
/// in the jar's two-pass order (explicit declarations first, then implicit
/// nodes in first-mention order; mirrors the class backend's `package_indices`).
fn composite_indices(model: &StateDiagram) -> (Vec<Vec<usize>>, Vec<Vec<usize>>) {
    let mut children = vec![Vec::new(); model.composites.len()];
    for (index, composite) in model.composites.iter().enumerate() {
        if let Some(parent) = composite.parent {
            children[parent].push(index);
        }
    }
    let mut direct_nodes = vec![Vec::new(); model.composites.len()];
    for (index, node) in model.nodes.iter().enumerate() {
        if let Some(composite) = node.composite {
            direct_nodes[composite].push(index);
        }
    }
    for nodes in &mut direct_nodes {
        *nodes = two_pass_order(nodes, model);
    }
    (children, direct_nodes)
}

/// Indices of the block-level nodes (no enclosing composite), in model order.
fn block_level_indices(model: &StateDiagram) -> Vec<usize> {
    model
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.composite.is_none())
        .map(|(index, _)| index)
        .collect()
}

/// The jar's two-pass node order over `indices`: explicit declarations first,
/// in declaration-statement order (`StateNode::declaration`), then implicit
/// nodes in their given (first-mention) order. Nodes whose `declaration` is
/// `None` — transition-only mentions and `[*]` pseudostates — are implicit.
fn two_pass_order(indices: &[usize], model: &StateDiagram) -> Vec<usize> {
    let mut explicit: Vec<usize> = indices
        .iter()
        .copied()
        .filter(|&index| model.nodes[index].declaration.is_some())
        .collect();
    explicit.sort_by_key(|&index| model.nodes[index].declaration.unwrap_or(usize::MAX));
    explicit.extend(
        indices
            .iter()
            .copied()
            .filter(|&index| model.nodes[index].declaration.is_none()),
    );
    explicit
}

/// The jar's `getOrderedLinks`/`addLinkNew` order over the transitions (shared
/// unordered pairs group; see [`common::ordered_link_indices`]).
fn ordered_edges(model: &StateDiagram) -> Vec<usize> {
    common::ordered_link_indices(&model.transitions, |transition| {
        (
            transition.from.min(transition.to),
            transition.from.max(transition.to),
        )
    })
}

/// The dot node box for `node`: simple states are rounded rects sized from their
/// text; pseudostates are fixed-size shapes (probed against the reference DOT).
fn node_dimensions(node: &StateNode, font_size: f64, line_h: f64) -> Dimensions {
    match &node.kind {
        StateNodeKind::Simple {
            label,
            descriptions,
        } => {
            let mut max_width: f64 = 0.0;
            let mut total_lines = 0usize;
            for text in
                std::iter::once(label.as_str()).chain(descriptions.iter().map(|d| d.text.as_str()))
            {
                for line in text.split('\n') {
                    max_width = max_width.max(font_metrics::measure(line, font_size).width);
                    total_lines += 1;
                }
            }
            Dimensions {
                width: (max_width + NODE_WIDTH_PAD).max(NODE_MIN),
                height: (NODE_BASE_HEIGHT + (total_lines - 1) as f64 * line_h).max(NODE_MIN),
            }
        }
        StateNodeKind::Initial => Dimensions {
            width: INITIAL_DOT,
            height: INITIAL_DOT,
        },
        StateNodeKind::Final | StateNodeKind::End => Dimensions {
            width: END_DOT,
            height: END_DOT,
        },
        StateNodeKind::Choice => Dimensions {
            width: CHOICE_DOT,
            height: CHOICE_DOT,
        },
        StateNodeKind::Fork | StateNodeKind::Join => Dimensions {
            width: BAR_WIDTH,
            height: BAR_HEIGHT,
        },
    }
}

fn push_node_line(out: &mut String, node: &StateNode, dimensions: &Dimensions, color: u32) {
    // Probed shapes: simple `rect,style=rounded`; initial/final/end `circle`;
    // choice `diamond`; fork/join plain `rect` (no rounded style) 80×8pt.
    let (shape, style) = match node.kind {
        StateNodeKind::Simple { .. } => ("rect", ",style=rounded"),
        StateNodeKind::Initial | StateNodeKind::Final | StateNodeKind::End => ("circle", ""),
        StateNodeKind::Choice => ("diamond", ""),
        StateNodeKind::Fork | StateNodeKind::Join => ("rect", ""),
    };
    out.push_str(&format!(
        "{uid} [shape={shape}{style},label=\"\",width={width},height={height},color=\"{color}\"];\n",
        uid = uid(color),
        width = inches(dimensions.width),
        height = inches(dimensions.height),
        color = hex_color(color),
    ));
}

/// Emits top-level clusters and their nested composites in pre-order with an explicit
/// enter/exit stack (mirrors the class backend's `push_clusters`); each `Exit` closes
/// its cluster after its children.
fn push_clusters(
    out: &mut String,
    model: &StateDiagram,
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
        .composites
        .iter()
        .enumerate()
        .filter(|(_, composite)| composite.parent.is_none())
        .map(|(index, _)| Frame::Enter(index))
        .collect();
    stack.reverse();
    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Exit => out.push_str("\n}}}\n"),
            Frame::Enter(index) => {
                let colors = allocation.cluster_colors[index];
                // Cluster title table: regular (not bold) width, no margin; height =
                // line height minus 5 (probed: WIDTH="15" for "L1", HEIGHT="12").
                out.push_str(&format!(
                    "subgraph cluster{frame}p0 {{label=\"\";subgraph cluster{frame} {{style=solid;color=\"{color}\";labeljust=\"c\";label=<<TABLE BGCOLOR=\"{title}\" FIXEDSIZE=\"TRUE\" WIDTH=\"{width}\" HEIGHT=\"{height}\"><TR><TD></TD></TR></TABLE>>;\n",
                    frame = colors.frame,
                    color = hex_color(colors.frame),
                    title = hex_color(colors.title),
                    width = trunc(font_metrics::measure(&model.composites[index].label, font_size).width),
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
                stack.push(Frame::Exit);
                stack.extend(children[index].iter().copied().rev().map(Frame::Enter));
            }
        }
    }
}

fn push_edge_line(
    out: &mut String,
    transition: &StateTransition,
    allocation: &Allocation,
    colors: EdgeColors,
) {
    // State transitions are never reversed: the DOT start is always the model `from`
    // end. The arrow token only changes the rank hint (probed: `->` → minlen=0 in
    // lines0, `-->` → minlen=1 in lines1).
    out.push_str(&format!(
        "{start}->{end}[arrowtail=none,arrowhead=none,minlen={minlen},color=\"{color}\"",
        start = uid(allocation.node_colors[transition.from]),
        end = uid(allocation.node_colors[transition.to]),
        minlen = if transition.arrow == StateArrow::Direct {
            0
        } else {
            1
        },
        color = hex_color(colors.line),
    ));
    if !transition.label.is_empty() {
        // Multi-line labels: width from the widest line, height from the line count
        // (probed: "event\nsecond" → 43×34; the 6-unit self-loop margin → 36×61).
        let margin = if transition.from == transition.to {
            SELF_LABEL_MARGIN
        } else {
            LABEL_MARGIN
        };
        let lines: Vec<&str> = transition.label.split('\n').collect();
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

/// Lays a state diagram out with the dot engine: [`emit`] the svek DOT, run it through
/// `graphviz-pure` (parse, `dot` layout, JSON render), then map the JSON geometry onto
/// a [`Scene`]. Limits and error mapping follow the class backend (see
/// [`super::class::layout`]).
pub(crate) fn layout<M: TextMeasurer>(
    model: &StateDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let element_count = model.nodes.len()
        + model.transitions.len()
        + model.notes.len()
        + model
            .nodes
            .iter()
            .map(|n| match &n.kind {
                StateNodeKind::Simple { descriptions, .. } => descriptions.len(),
                _ => 0,
            })
            .sum::<usize>();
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
    // Family identity map for the shared extractor. `edge_order` is the JSON edge
    // position → relation index: the DOT prints lines0 (`->`) then lines1 (`-->`),
    // each in ordered-link order.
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
    // Pseudostates are drawn as glyphs, not node boxes: their ink counts toward the
    // margin as "other" ink (probed: titled state fixtures pin the topmost ink at
    // 44.609 = TITLE_BLOCK_HEIGHT + 6).
    let mut node_glyphs: Vec<bool> = model
        .nodes
        .iter()
        .map(|node| !matches!(node.kind, StateNodeKind::Simple { .. }))
        .collect();
    node_glyphs.resize(node_glyphs.len() + model.notes.len(), true);
    let cluster_frames: Vec<String> = allocation
        .cluster_colors
        .iter()
        .map(|colors| format!("cluster{}", colors.frame))
        .collect();
    let order = ordered_edges(model);
    // Combined edge-slot space: transitions first, then note connectors.
    // JSON edge order is the print order: Direct transitions, horizontal
    // note connectors, Standard transitions, vertical note connectors.
    let (horizontal, vertical) = super::notes::note_slots(&model.notes, model.transitions.len());
    let mut edge_order: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&i| model.transitions[i].arrow == StateArrow::Direct)
        .collect();
    edge_order.extend(horizontal);
    edge_order.extend(
        order
            .iter()
            .copied()
            .filter(|&i| model.transitions[i].arrow == StateArrow::Standard),
    );
    edge_order.extend(vertical);
    let mut edge_endpoints: Vec<(usize, usize)> = model
        .transitions
        .iter()
        .map(|transition| (transition.from, transition.to))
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
            // State composite frames count as node-box ink (margin 7).
            cluster_node_ink: true,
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

/// Renders the placed state geometry onto a [`Scene`]: the family-agnostic title,
/// composite bands/frames/titles and edge splines/markers/labels come from
/// [`common::render_placed_common`] (state style); the state node boxes, separator
/// rules, labels, descriptions and pseudostate glyphs are drawn here, last, so they
/// sit above edges and clusters as in the reference.
fn render_placed<M: TextMeasurer>(
    model: &StateDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    limits: &Limits,
    placed: PlacedGraph,
) -> Result<Scene, Diagnostic> {
    let mut scene = Scene::new(limits, m.presentation);
    let clusters: Vec<common::CommonCluster> = model
        .composites
        .iter()
        .map(|composite| common::CommonCluster {
            label: &composite.label,
        })
        .collect();
    let mut edges: Vec<common::CommonEdge> = model
        .transitions
        .iter()
        .map(|transition| common::CommonEdge {
            label: &transition.label,
            from_cardinality: None,
            to_cardinality: None,
            reversed: false,
            from_node: transition.from,
            to_node: transition.to,
            dashed: false,
            start_marker: None,
            // Every state transition carries the reference's filled head (probed:
            // all seven state-basic links end in one filled triangle).
            end_marker: Some(Marker::FilledHead),
            note_index: None,
        })
        .collect();
    // Note connectors follow the transitions in placed order: dashed splines
    // with no markers or labels.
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
        common::FamilyStyle::State,
    )?;
    let line_h = line_height(m.presentation.font_size);
    for (index, node) in model.nodes.iter().enumerate() {
        let bounds = placed.nodes[index];
        scene.with_owner(Owner::Node(index), |scene| {
            match &node.kind {
                StateNodeKind::Simple {
                    label,
                    descriptions,
                } => {
                    scene.push(Primitive::RoundedRect {
                        bounds,
                        fill: scene.presentation().node_fill.clone(),
                        role: "state".into(),
                        radius: STATE_RADIUS,
                    })?;
                    // Label block: centred as a block (left-aligned lines inside it),
                    // baselines one line height apart (probed: rect.y + 19.534 +
                    // i × 17.609375; Multi's "Two"/"Lines" share x = 50.180).
                    let label_lines: Vec<&str> = label.split('\n').collect();
                    let max_width = label_lines
                        .iter()
                        .map(|line| text::measure(m, line))
                        .collect::<Result<Vec<_>, _>>()?
                        .iter()
                        .map(|metrics| metrics.width)
                        .fold(0.0, f64::max);
                    let block_x = bounds.x + (bounds.width - max_width) / 2.0;
                    // The separator rule is always drawn, even without descriptions
                    // (probed: ent0007 carries it at rect.y + 27.609).
                    let separator_y =
                        bounds.y + NODE_SEPARATOR_OFFSET + (label_lines.len() - 1) as f64 * line_h;
                    scene.line(
                        vec![
                            pt(bounds.x, separator_y),
                            pt(bounds.x + bounds.width, separator_y),
                        ],
                        false,
                    )?;
                    for (line_index, line) in label_lines.iter().enumerate() {
                        let baseline = bounds.y + NODE_LABEL_BASELINE + line_index as f64 * line_h;
                        let top = baseline - text::measure(m, line)?.ascent;
                        text::draw(scene, m, line, block_x, top)?;
                    }
                    // Descriptions: left-aligned at rect.x + 5, first baseline one
                    // label baseline below the separator, stepping one line height
                    // per line (probed: separator 153.219 → first description
                    // baseline 172.752 = +19.534; second 323.581 = +17.609).
                    let mut line_index = 0usize;
                    for description in descriptions {
                        for line in description.text.split('\n') {
                            let baseline =
                                separator_y + NODE_LABEL_BASELINE + line_index as f64 * line_h;
                            line_index += 1;
                            let top = baseline - text::measure(m, line)?.ascent;
                            text::draw(scene, m, line, bounds.x + DESCRIPTION_LEFT, top)?;
                        }
                    }
                }
                StateNodeKind::Initial => {
                    scene.push(Primitive::Ellipse {
                        bounds,
                        fill: scene.presentation().line_color.clone(),
                    })?;
                }
                StateNodeKind::Final | StateNodeKind::End => {
                    scene.push(Primitive::Ellipse {
                        bounds,
                        fill: scene.presentation().background_color.clone(),
                    })?;
                    scene.push(Primitive::Ellipse {
                        bounds: Bounds {
                            x: bounds.x + END_RING_INSET,
                            y: bounds.y + END_RING_INSET,
                            width: bounds.width - 2.0 * END_RING_INSET,
                            height: bounds.height - 2.0 * END_RING_INSET,
                        },
                        fill: scene.presentation().line_color.clone(),
                    })?;
                }
                StateNodeKind::Choice => {
                    scene.push(Primitive::Polygon {
                        points: vec![
                            pt(bounds.x + bounds.width / 2.0, bounds.y),
                            pt(bounds.x + bounds.width, bounds.y + bounds.height / 2.0),
                            pt(bounds.x + bounds.width / 2.0, bounds.y + bounds.height),
                            pt(bounds.x, bounds.y + bounds.height / 2.0),
                        ],
                        fill: scene.presentation().node_fill.clone(),
                    })?;
                }
                StateNodeKind::Fork | StateNodeKind::Join => {
                    scene.push(Primitive::Rect {
                        bounds,
                        fill: scene.presentation().line_color.clone(),
                        role: "state-bar".into(),
                    })?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::model::StateDescription;
    use crate::{SourceSpan, StateComposite};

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

    fn simple(label: &str, descriptions: &[&str], composite: Option<usize>) -> StateNode {
        StateNode {
            alias: Some(label.to_string()),
            kind: StateNodeKind::Simple {
                label: label.to_string(),
                descriptions: descriptions
                    .iter()
                    .map(|text| StateDescription {
                        text: text.to_string(),
                        span: span(),
                        context: Vec::new(),
                    })
                    .collect(),
            },
            composite,
            declaration: None,
            span: span(),
            context: Vec::new(),
        }
    }

    fn pseudo(kind: StateNodeKind) -> StateNode {
        StateNode {
            alias: None,
            kind,
            composite: None,
            declaration: None,
            span: span(),
            context: Vec::new(),
        }
    }

    fn transition(from: usize, to: usize, arrow: StateArrow, label: &str) -> StateTransition {
        StateTransition {
            from,
            to,
            arrow,
            label: label.to_string(),
            span: span(),
            context: Vec::new(),
        }
    }

    fn composite(alias: &str, parent: Option<usize>) -> StateComposite {
        StateComposite {
            alias: alias.to_string(),
            label: alias.to_string(),
            parent,
            span: span(),
            context: Vec::new(),
        }
    }

    /// Pinned from probe `p1-arrow` (`state A / state B / A --> B : one / A -> B :
    /// two`, see EVIDENCE.md): the two transitions share the unordered pair (0,1),
    /// so ordered-link grouping keeps model order; the Direct edge prints first
    /// (lines0, `minlen=0`) with the later color run (12–15), the Standard edge
    /// after the node block (lines1, `minlen=1`, colors 8–11). Label widths come
    /// from the same font table `emit` measures with (byte parity against the jar
    /// is pinned by `fixture_dot_equality`).
    #[test]
    fn emit_groups_shared_pair_edges() {
        let model = StateDiagram {
            nodes: vec![simple("A", &[], None), simple("B", &[], None)],
            transitions: vec![
                transition(0, 1, StateArrow::Standard, "one"),
                transition(0, 1, StateArrow::Direct, "two"),
            ],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        let width = |label: &str| {
            trunc(font_metrics::measure(label, LABEL_SIZE).width + 2.0 * LABEL_MARGIN)
        };
        assert!(dot.contains(&format!(
            "sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=0,color=\"#00000C\",label=<<TABLE BGCOLOR=\"#00000D\" FIXEDSIZE=\"TRUE\" WIDTH=\"{}\" HEIGHT=\"18\"><TR><TD></TD></TR></TABLE>>];\n",
            width("two")
        )), "{dot}");
        assert!(dot.contains(&format!(
            "sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#000008\",label=<<TABLE BGCOLOR=\"#000009\" FIXEDSIZE=\"TRUE\" WIDTH=\"{}\" HEIGHT=\"18\"><TR><TD></TD></TR></TABLE>>];\n",
            width("one")
        )), "{dot}");
        assert!(dot.contains(
            "sh0006 [shape=rect,style=rounded,label=\"\",width=0.694444,height=0.694444,color=\"#000006\"];\n"
        ), "{dot}");
        let pos_direct = dot.find("minlen=0").expect("lines0");
        let pos_nodes = dot.find("sh0006 [shape=rect").expect("node block");
        let pos_standard = dot.find("minlen=1").expect("lines1");
        assert!(pos_direct < pos_nodes && pos_nodes < pos_standard, "{dot}");
        assert!(dot.ends_with("\n\n}"), "{dot}");
    }

    /// The jar's two-pass order (probed: p-order1c/p-order5, pinned by the
    /// `state-declaration-order` fixture): explicit declarations first, in
    /// declaration-statement order — including a node made explicit only by
    /// an `Id : description` — then implicit nodes in first-mention order.
    /// Model index order alone would emit the initial pseudostate first.
    #[test]
    fn emit_two_pass_declaration_order() {
        let mut initial = pseudo(StateNodeKind::Initial);
        initial.declaration = None;
        let mut a = simple("A", &[], None);
        a.declaration = None;
        let mut b = simple("B", &["a description"], None);
        b.declaration = Some(2);
        let mut c = simple("C", &[], None);
        c.declaration = Some(0);
        let mut d = simple("D", &[], None);
        d.declaration = Some(1);
        let model = StateDiagram {
            // First-mention (model) order: initial, A, B, C, D — the order the
            // frontend inserts nodes for `[*] --> A`, `A --> B`, `state C`, …
            nodes: vec![initial, a, b, c, d],
            transitions: vec![
                transition(0, 1, StateArrow::Standard, ""),
                transition(1, 2, StateArrow::Standard, ""),
                transition(3, 2, StateArrow::Standard, ""),
                transition(1, 3, StateArrow::Standard, ""),
            ],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        let positions: Vec<usize> = ["sh0006", "sh0007", "sh0008", "sh0009", "sh0010"]
            .iter()
            .map(|uid| dot.find(&format!("{uid} [")).expect(uid))
            .collect();
        assert!(
            positions.windows(2).all(|w| w[0] < w[1]),
            "node lines must print C, D, B, initial, A (two-pass), got:\n{dot}"
        );
        // C takes color 6, D 7, B 8 (height from its description), initial 9,
        // A 10 — the same allocation as the reference DOT.
        assert!(dot.contains("sh0008 [shape=rect,style=rounded,label=\"\",width=1.380263,height=0.766927,color=\"#000008\"];"), "{dot}");
        assert!(
            dot.contains(
                "sh0009 [shape=circle,label=\"\",width=0.277778,height=0.277778,color=\"#000009\"];"
            ),
            "{dot}"
        );
        assert!(dot.contains("sh0010 [shape=rect,style=rounded,label=\"\",width=0.694444,height=0.694444,color=\"#00000A\"];"), "{dot}");
    }

    /// Mirrors the `state-pseudostates` fixture: `->` edges print before the node
    /// block with `minlen=0`; `-->` edges print after with `minlen=1`. Colors follow
    /// the global ordered-link order, not the emission order: the Standard edge
    /// (model 0) takes line color 10 even though the Direct edges (models 1/4)
    /// print first (probed: the reference DOT starts its lines0 with color `#00000E`).
    #[test]
    fn emit_splits_edges_by_arrow_token() {
        let model = StateDiagram {
            nodes: vec![
                pseudo(StateNodeKind::Initial),
                simple("Ready", &[], None),
                simple("Busy", &[], None),
                pseudo(StateNodeKind::Final),
            ],
            transitions: vec![
                transition(0, 1, StateArrow::Standard, ""),
                transition(0, 2, StateArrow::Direct, "direct"),
                transition(1, 2, StateArrow::Standard, "go"),
                transition(2, 3, StateArrow::Standard, ""),
                transition(1, 3, StateArrow::Direct, "cancel"),
            ],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: Vec::new(),
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        let direct_width = trunc(font_metrics::measure("direct", LABEL_SIZE).width + 2.0);
        let lines0 = format!(
            "sh0006->sh0008[arrowtail=none,arrowhead=none,minlen=0,color=\"#00000E\",label=<<TABLE BGCOLOR=\"#00000F\" FIXEDSIZE=\"TRUE\" WIDTH=\"{direct_width}\" HEIGHT=\"18\"><TR><TD></TD></TR></TABLE>>];\n"
        );
        let lines1_first =
            "sh0006->sh0007[arrowtail=none,arrowhead=none,minlen=1,color=\"#00000A\"];\n";
        assert!(dot.contains(&lines0), "{dot}");
        assert!(dot.contains(lines1_first), "{dot}");
        // The second Direct edge (Ready->Final "cancel") keeps the global ordered-link
        // color run (line 26 = `#00001A`) despite printing after the first.
        assert!(
            dot.contains("sh0007->sh0009[arrowtail=none,arrowhead=none,minlen=0,color=\"#00001A\""),
            "{dot}"
        );
        let pos0 = dot.find(&lines0).expect("lines0");
        let pos1 = dot.find(lines1_first).expect("lines1");
        let pos_nodes = dot.find("sh0006 [shape=circle").expect("node block");
        assert!(pos0 < pos_nodes && pos_nodes < pos1, "{dot}");
    }

    /// Probed (state-composites): clusters allocate frame/title/two reserved colors
    /// then their direct nodes in pre-order; block nodes follow all clusters; the
    /// title table uses the regular width with no margin.
    #[test]
    fn emit_cluster_colors_precede_block_nodes() {
        let model = StateDiagram {
            // Crossing transition (Inner -> Outer) so the composite clusters
            // in the jar; a self-contained composite is rejected (see
            // emit_rejects_self_contained_composite).
            nodes: vec![
                pseudo(StateNodeKind::Choice),
                simple("Inner", &[], Some(0)),
                simple("Outer", &[], None),
            ],
            transitions: vec![transition(1, 2, StateArrow::Standard, "")],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: vec![composite("L1", None)],
        };
        let dot = emit(&model, FONT_SIZE).expect("emit");
        // Cluster L1: frame 6, title 7, reserved 8/9, node 10; block node 11.
        assert!(dot.contains("subgraph cluster6p0"), "{dot}");
        assert!(dot.contains("color=\"#000006\""), "{dot}");
        assert!(dot.contains("BGCOLOR=\"#000007\""), "{dot}");
        assert!(dot.contains("sh0010 [shape=rect,style=rounded"), "{dot}");
        assert!(dot.contains("sh0011 [shape=diamond"), "{dot}");
        let width = trunc(font_metrics::measure("L1", FONT_SIZE).width);
        assert!(
            dot.contains(&format!("WIDTH=\"{width}\" HEIGHT=\"12\"")),
            "{dot}"
        );
    }

    #[test]
    fn emit_note_emits_note_node_and_connector() {
        // Pinned against the jar (see EVIDENCE.md, graph-notes probes): the
        // note takes the next color after the family nodes and its
        // horizontal connector (minlen=0) prints in lines0, before the node
        // block, note->target for a left note.
        let mut model = StateDiagram {
            nodes: vec![simple("A", &[], None)],
            transitions: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: Vec::new(),
        };
        model.notes.push(crate::GraphNote {
            target: 0,
            side: crate::GraphNoteSide::Left,
            text: "note".to_string(),
            span: span(),
            context: Vec::new(),
        });
        let dot = emit(&model, FONT_SIZE).expect("notes must emit");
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

    fn span_at(start: usize, end: usize) -> SourceSpan {
        SourceSpan {
            source: String::new(),
            start,
            end,
            line: 1,
            column: 1,
        }
    }

    /// The jar emits a dot cluster for a composite only when a transition
    /// crosses its boundary (probed 2026-12-31, EVIDENCE.md): composites
    /// whose transitions are all internal collapse to a single frame node
    /// in the reference DOT, so dot emission rejects them regardless of
    /// statement order or first-mention. A transition crossing the boundary
    /// clusters — even as the first child and even when it first-mentions a
    /// child (the `state A / state L { A --> B }` shape).
    #[test]
    fn emit_rejects_self_contained_composite() {
        // Declared first, internal transition only: collapses in the jar.
        let model = StateDiagram {
            nodes: vec![simple("A", &[], Some(0)), simple("B", &[], Some(0))],
            transitions: vec![transition(0, 1, StateArrow::Standard, "")],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: vec![composite("L", None)],
        };
        let error = emit(&model, FONT_SIZE).expect_err("self-contained composite must be rejected");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);

        // Transition first, first-mentioning A: also collapses.
        let mut a = simple("A", &[], Some(0));
        a.span = span_at(10, 20);
        let mut b = simple("B", &[], Some(0));
        b.span = span_at(30, 40);
        let mut tr = transition(0, 1, StateArrow::Standard, "");
        tr.span = span_at(10, 20);
        let model = StateDiagram {
            nodes: vec![a, b],
            transitions: vec![tr],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: vec![composite("L", None)],
        };
        assert_eq!(
            emit(&model, FONT_SIZE)
                .expect_err("internal transition must be rejected")
                .code,
            DiagnosticCode::UnsupportedFeature
        );

        // No transitions at all: collapses too.
        let model = StateDiagram {
            nodes: vec![simple("A", &[], Some(0))],
            transitions: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: vec![composite("L", None)],
        };
        assert_eq!(
            emit(&model, FONT_SIZE)
                .expect_err("transitionless composite must be rejected")
                .code,
            DiagnosticCode::UnsupportedFeature
        );
    }

    #[test]
    fn emit_allows_composite_with_crossing_transition() {
        // First-child transition from an outside state, first-mentioning B:
        // the jar clusters this shape.
        let mut b = simple("B", &[], Some(0));
        b.span = span_at(10, 20);
        let mut tr = transition(0, 1, StateArrow::Standard, "");
        tr.span = span_at(10, 20);
        let model = StateDiagram {
            nodes: vec![simple("A", &[], None), b],
            transitions: vec![tr],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: vec![composite("L", None)],
        };
        assert!(emit(&model, FONT_SIZE).is_ok());

        // Exit-only crossing (B inside, C outside) also clusters.
        let model = StateDiagram {
            nodes: vec![
                simple("A", &[], Some(0)),
                simple("B", &[], Some(0)),
                simple("C", &[], None),
            ],
            transitions: vec![
                transition(0, 1, StateArrow::Standard, ""),
                transition(1, 2, StateArrow::Standard, ""),
            ],
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: vec![composite("L", None)],
        };
        assert!(emit(&model, FONT_SIZE).is_ok());
    }

    #[test]
    fn emit_rejects_non_default_font_size() {
        let model = StateDiagram {
            nodes: vec![simple("A", &[], None)],
            transitions: Vec::new(),
            direction: GraphDirection::TopToBottom,
            notes: Vec::new(),
            composites: Vec::new(),
        };
        for font_size in [13.0, 15.0, 16.0, 20.0] {
            let error =
                emit(&model, font_size).expect_err("non-default font sizes must be rejected");
            assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
        }
        assert!(emit(&model, FONT_SIZE).is_ok());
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
            "state-basic",
            "state-lr",
            "state-topology",
            "state-self-parallel",
            "state-labels",
            "state-pseudostates",
            "state-composites",
            "state-composite-entry",
            "state-composite-exit",
            "state-declaration-order",
            "state-notes",
            "state-note-left",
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
            let Diagram::State(model) = &validated.diagrams()[0].model else {
                panic!("{name} is not a state diagram");
            };
            let expected = std::fs::read_to_string(format!("{dir}/{name}.dot")).unwrap();
            assert_eq!(
                normalize_dot(&emit(model, FONT_SIZE).unwrap()),
                normalize_dot(&expected),
                "{name}: emitted DOT differs from reference"
            );
        }
    }

    /// Allocation and cluster emission must traverse composites with an explicit
    /// stack: a 256 KB stack must not overflow on a deep composite tree (the parser
    /// bounds real diagrams at 16 levels, but `emit` sees the validated model and
    /// must stay iterative like the class backend's package walk).
    #[test]
    fn emit_deeply_nested_composites_is_iterative() {
        let worker = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let depth: usize = 10_000;
                // A crossing transition per composite (each C{k} -> Outside)
                // so every composite clusters; a self-contained composite is
                // rejected by the boundary gate.
                let mut nodes: Vec<StateNode> = (0..depth)
                    .map(|k| simple(&format!("C{k}"), &[], Some(k)))
                    .collect();
                nodes.push(simple("Outside", &[], None));
                let model = StateDiagram {
                    nodes,
                    composites: (0..depth)
                        .map(|k| composite(&format!("L{k}"), k.checked_sub(1)))
                        .collect(),
                    transitions: (0..depth)
                        .map(|k| transition(k, depth, StateArrow::Standard, ""))
                        .collect(),
                    direction: GraphDirection::TopToBottom,
                    notes: Vec::new(),
                };
                let dot = emit(&model, FONT_SIZE).unwrap();
                assert_eq!(
                    dot.matches("subgraph cluster").count(),
                    3 * depth,
                    "each composite emits p0, inner and p1 subgraphs"
                );
                // Cluster k takes frame 6+5k (frame/title/2 reserved/1 node); the
                // innermost node carries 6+5·9999+4 = 50005.
                assert!(dot.contains("sh50005 [shape=rect,style=rounded"), "{dot}");
                assert!(dot.ends_with("\n}"));
            })
            .unwrap();
        worker.join().expect("no stack overflow");
    }
}
