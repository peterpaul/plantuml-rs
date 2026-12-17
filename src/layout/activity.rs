use super::{head, text};
use crate::domain::scene::pt;
use crate::{
    Activity, ActivityNode, ActivityNodeKind as Kind, Bounds, Diagnostic, DiagnosticCode, Limits,
    NoteSide, Owner, Primitive, Scene, TextMeasurer,
};
use std::collections::{BTreeSet, VecDeque};
fn label(kind: &Kind) -> &str {
    match kind {
        Kind::Action(s) | Kind::Decision(s) => s,
        _ => "",
    }
}
/// Horizontal space between an attached note and its target node.
const NOTE_GAP: f64 = 20.0;
/// Smallest width of a decision's top edge and smallest decision height, as PlantUML sizes a
/// short label: `Q?` is 48 x 24 at a 14 px activity font.
const DECISION_MIN: f64 = 24.0;
/// Horizontal inset of a decision's side corners from its top and bottom edges. PlantUML uses
/// 12 at every label size, so the corners sit at the mid-height of the box.
const DECISION_CORNER_INSET: f64 = 12.0;
/// Thickness of a fork or join bar.
const FORK_BAR_HEIGHT: f64 = 6.0;
/// Horizontal overhang of a bar beyond the outermost branch centers.
const FORK_BAR_OVERHANG: f64 = 12.0;
/// Horizontal offset within which a bar's sole edge drops straight onto the bar at its partner's
/// centre. Equal to the bar's overhang: a smaller offset is a knick, not a branch.
const BAR_PORT_LIMIT: f64 = FORK_BAR_OVERHANG;
/// Horizontal padding on each side of a swimlane header label.
const LANE_HEADER_PADDING: f64 = 12.0;
/// Vertical padding above and below a swimlane header label.
const LANE_HEADER_VERTICAL_PADDING: f64 = 6.0;
/// Horizontal spacing between the back-edge loops of one swimlane.
const LANE_LOOP_SPACING: f64 = 25.0;
/// Margin between a lane's nodes and its first loop, and after its last loop.
const LANE_LOOP_MARGIN: f64 = 12.0;
/// Vertical run of a side route between a corner and the branch it drops into. PlantUML leaves
/// a decision from its corner, turns down by about this much, and enters a merge the same way.
const SIDE_DROP: f64 = 20.0;
/// Shortest level run of a side route. A branch centred nearly under its corner keeps the
/// vertical route, which would otherwise show as a knick.
const SIDE_MIN_RUN: f64 = 16.0;

/// Shared inputs of the side-route placement for one diagram.
struct SideCtx<'a> {
    a: &'a Activity,
    /// Edges whose route is not a plain single-rank drop (back edges and bypasses).
    plain: Vec<bool>,
    ranks: &'a [usize],
    rows: &'a [Vec<usize>],
    gap: f64,
}

/// The top of one row and the side routes it uses: `(edge, left)` pairs, where `left` names the
/// corner of the decision (exits) or merge (entries) the edge uses.
#[derive(Default)]
struct SideRow {
    top: f64,
    exits: Vec<(usize, bool)>,
    entries: Vec<(usize, bool)>,
}

impl SideCtx<'_> {
    /// Places `row_index` no lower than its side routes need, and falls back to `default_top`
    /// for any node without one. `boxes` holds the x of this row and the y of the row above.
    fn row(&self, row_index: usize, boxes: &[Bounds], default_top: f64) -> SideRow {
        let mut out = SideRow {
            top: default_top,
            ..SideRow::default()
        };
        if row_index == 0 {
            return out;
        }
        let row = &self.rows[row_index];
        let prev = &self.rows[row_index - 1];
        let is_prev = |id: usize| prev.contains(&id);
        let mut top = f64::NEG_INFINITY;
        for &c in row {
            let incoming: Vec<usize> = (0..self.a.edges.len())
                .filter(|&i| {
                    self.plain[i] && self.a.edges[i].to == c && is_prev(self.a.edges[i].from)
                })
                .collect();
            let cb = boxes[c];
            let mut cand = default_top;
            match incoming[..] {
                [e] if matches!(self.a.nodes[self.a.edges[e].from].kind, Kind::Decision(_)) => {
                    let d = self.a.edges[e].from;
                    if let Some(cand_top) = self.decision_branch(row_index, d, c, boxes) {
                        cand = cand_top;
                        out.exits
                            .push((e, boxes[c].x + boxes[c].width / 2.0 < boxes[d].x));
                    }
                }
                _ if matches!(self.a.nodes[c].kind, Kind::Merge) && row.len() == 1 => {
                    if let Some((top_merge, routes)) = self.merge_inputs(row_index, c, boxes) {
                        cand = top_merge;
                        out.entries.extend(routes);
                    }
                }
                _ => {}
            }
            // Any previous-row node above this one keeps its gap, except the decision it leaves.
            for &b in prev {
                let is_source = incoming.iter().any(|&e| self.a.edges[e].from == b);
                let bb = boxes[b];
                let overlaps = bb.x < cb.x + cb.width && cb.x < bb.x + bb.width;
                if overlaps && !is_source {
                    cand = cand.max(bb.y + bb.height + self.gap);
                }
            }
            top = top.max(cand);
        }
        if top.is_finite() {
            out.top = top;
        }
        out
    }

    /// The top y of branch `c` when decision `d` (on the row above) sends its branches out of
    /// its left and right corners. `None` when the decision's branches do not split cleanly.
    fn decision_branch(
        &self,
        row_index: usize,
        d: usize,
        c: usize,
        boxes: &[Bounds],
    ) -> Option<f64> {
        let db = boxes[d];
        let mid = db.y + db.height / 2.0;
        let outs: Vec<usize> = (0..self.a.edges.len())
            .filter(|&i| self.plain[i] && self.a.edges[i].from == d)
            .collect();
        if !(1..=2).contains(&outs.len()) {
            return None;
        }
        let mut sides = Vec::with_capacity(outs.len());
        for &e in &outs {
            let t = boxes.get(self.a.edges[e].to)?;
            if self.ranks[self.a.edges[e].to] != row_index {
                return None;
            }
            let cx = t.x + t.width / 2.0;
            sides.push(if cx < db.x {
                true
            } else if cx > db.x + db.width {
                false
            } else {
                return None;
            });
        }
        if sides.len() == 2 && sides[0] == sides[1] {
            return None;
        }
        let cb = boxes[c];
        let cx = cb.x + cb.width / 2.0;
        let corner = if cx < db.x { db.x } else { db.x + db.width };
        // The horizontal run at the decision's middle must not meet another node of its row.
        let (lo, hi) = (corner.min(cx), corner.max(cx));
        if hi - lo < SIDE_MIN_RUN {
            return None;
        }
        let blocked = self.rows[row_index - 1].iter().any(|&b| {
            b != d && {
                let bb = boxes[b];
                bb.x < hi && lo < bb.x + bb.width
            }
        });
        (!blocked).then_some(mid + SIDE_DROP)
    }

    /// The top of a merge that takes its two inputs at its left and right corners, and the
    /// routes of those inputs. `None` unless the inputs are the bottom-most nodes of the row above.
    fn merge_inputs(
        &self,
        row_index: usize,
        m: usize,
        boxes: &[Bounds],
    ) -> Option<(f64, Vec<(usize, bool)>)> {
        let mb = boxes[m];
        let mcx = mb.x + mb.width / 2.0;
        let inputs: Vec<usize> = (0..self.a.edges.len())
            .filter(|&i| self.plain[i] && self.a.edges[i].to == m)
            .collect();
        let [first, second] = inputs[..] else {
            return None;
        };
        let mut routes = Vec::with_capacity(2);
        let mut bottom = f64::NEG_INFINITY;
        let mut lowest = f64::INFINITY;
        for e in [first, second] {
            let src = self.a.edges[e].from;
            if self.ranks[src] + 1 != row_index
                || matches!(self.a.nodes[src].kind, Kind::Decision(_))
            {
                return None;
            }
            let sb = boxes[src];
            let scx = sb.x + sb.width / 2.0;
            routes.push((e, scx < mcx));
            bottom = bottom.max(sb.y + sb.height);
            lowest = lowest.min(sb.y + sb.height);
        }
        if routes[0].1 == routes[1].1 {
            return None;
        }
        // The horizontal run at the merge's middle must lie below every other node of the row above.
        let below_all = self.rows[row_index - 1]
            .iter()
            .all(|&b| boxes[b].y + boxes[b].height <= lowest + 1e-9);
        if !below_all {
            return None;
        }
        Some((bottom + SIDE_DROP - mb.height / 2.0, routes))
    }
}

pub(crate) fn layout(
    a: &Activity,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    // PlantUML's activity roles: actions 12, decisions and branch labels 11, notes 13.
    let action_m = m.role(12.0);
    let branch_m = m.role(11.0);
    let note_m = m.role(13.0);
    let n = a.nodes.len();
    // Notes sit outside control flow: they have no edges and no rank or row.
    let is_flow = |i: usize| !matches!(a.nodes[i].kind, Kind::Note { .. });
    let flow_count = (0..n).filter(|i| is_flow(*i)).count();
    let mut adj = vec![Vec::new(); n];
    let mut indegree = vec![0usize; n];
    for e in &a.edges {
        if !e.back_edge {
            adj[e.from].push(e.to);
            indegree[e.to] += 1;
        }
    }
    let mut queue: VecDeque<_> = (0..n)
        .filter(|i| is_flow(*i) && indegree[*i] == 0)
        .collect();
    let mut ranks = vec![0usize; n];
    let mut visited = 0;
    while let Some(id) = queue.pop_front() {
        visited += 1;
        for &next in &adj[id] {
            ranks[next] = ranks[next].max(ranks[id] + 1);
            indegree[next] -= 1;
            if indegree[next] == 0 {
                queue.push_back(next);
            }
        }
    }
    if visited != flow_count {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "forward activity edges must be acyclic",
        ));
    }
    let mut sizes = Vec::new();
    for node in &a.nodes {
        let shape_m = match node.kind {
            Kind::Action(_) => &action_m,
            Kind::Decision(_) => &branch_m,
            _ => m,
        };
        let (w, h) = text::dimensions(shape_m, label(&node.kind))?;
        sizes.push(match node.kind {
            Kind::Start => (14.0, 14.0),
            Kind::Stop => (24.0, 24.0),
            Kind::Merge => (16.0, 16.0),
            // Bars are resized after placement to span their branch columns.
            Kind::Fork | Kind::Join => (FORK_BAR_HEIGHT, FORK_BAR_HEIGHT),
            // A decision is a hexagon: its top edge is the label width (at least DECISION_MIN),
            // with corners inset on each side, and its height is the label height (at least
            // DECISION_MIN).
            Kind::Decision(_) => (
                w.max(DECISION_MIN) + 2.0 * DECISION_CORNER_INSET,
                h.max(DECISION_MIN),
            ),
            Kind::Action(_) => ((w + 32.0).max(90.0), h + 24.0),
            Kind::Note { ref text, .. } => {
                let (w, h) = text::dimensions(&note_m, text)?;
                (w + 24.0, h + 16.0)
            }
        });
    }
    // Each attached note takes a horizontal pad beside its target, so neighbours keep clear.
    let mut left_pad = vec![0.0; n];
    let mut right_pad = vec![0.0; n];
    let mut note_height = vec![0.0; n];
    for (id, node) in a.nodes.iter().enumerate() {
        if let Kind::Note {
            side, attached_to, ..
        } = &node.kind
        {
            let pad = sizes[id].0 + NOTE_GAP;
            match side {
                NoteSide::Left => left_pad[*attached_to] += pad,
                NoteSide::Right => right_pad[*attached_to] += pad,
            }
            note_height[*attached_to] = f64::max(note_height[*attached_to], sizes[id].1);
        }
    }
    let mut rows = vec![Vec::new(); ranks.iter().max().copied().unwrap_or(0) + 1];
    for (id, rank) in ranks.iter().enumerate() {
        if is_flow(id) {
            rows[*rank].push(id);
        }
    }
    let mut edge_label_width: f64 = 0.0;
    let mut edge_label_height: f64 = 0.0;
    for e in &a.edges {
        let (w, h) = text::dimensions(&branch_m, &e.label)?;
        edge_label_width = edge_label_width.max(w);
        edge_label_height = edge_label_height.max(h);
    }
    let gap = (edge_label_width * 2.0 + 40.0).max(80.0);
    let vertical_gap = (edge_label_height * 2.0 + 30.0).max(65.0);
    let widths: Vec<f64> = rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|id| sizes[*id].0 + left_pad[*id] + right_pad[*id])
                .sum::<f64>()
                + gap * row.len().saturating_sub(1) as f64
        })
        .collect();
    let total = widths.iter().copied().fold(0.0, f64::max);
    let mut pairs = BTreeSet::new();
    let bypass: Vec<_> = a
        .edges
        .iter()
        .map(|e| !e.back_edge && (ranks[e.to] > ranks[e.from] + 1 || !pairs.insert((e.from, e.to))))
        .collect();
    let bypass_count = bypass.iter().filter(|v| **v).count();
    let left_margin = 35.0 + edge_label_width + bypass_count as f64 * 25.0;
    // With swimlanes, each lane is a column whose width fits its widest node (with note pads)
    // and its header. Rows keep the rank structure; nodes are centred in their lane column.
    let laned = !a.lanes.is_empty();
    let mut lane_of = vec![0usize; n];
    let mut lane_left = vec![0.0; a.lanes.len()];
    let mut lane_width = vec![0.0; a.lanes.len()];
    // Width of each lane without its loop gutter; nodes and headers are centred on it.
    let mut lane_base = vec![0.0; a.lanes.len()];
    let mut lane_loops = vec![0usize; a.lanes.len()];
    let mut lane_loop_next = vec![0usize; a.lanes.len()];
    let mut header_height = 0.0;
    let total = if laned {
        for (id, node) in a.nodes.iter().enumerate() {
            if !is_flow(id) {
                continue;
            }
            let lane = node.lane.ok_or_else(|| {
                Diagnostic::new(DiagnosticCode::Syntax, "activity node has no swimlane")
            })?;
            lane_of[id] = lane;
            lane_width[lane] =
                f64::max(lane_width[lane], sizes[id].0 + left_pad[id] + right_pad[id]);
        }
        for (lane, name) in a.lanes.iter().enumerate() {
            let (w, h) = text::dimensions(m, name)?;
            lane_width[lane] = f64::max(lane_width[lane], w + 2.0 * LANE_HEADER_PADDING);
            header_height = f64::max(header_height, h + 2.0 * LANE_HEADER_VERTICAL_PADDING);
        }
        // A back edge runs in the gutter on the right of its source lane, so the loop stays in
        // that lane's column. Each loop takes one slot; the gutter is zero for lanes without loops.
        lane_base.clone_from(&lane_width);
        for e in a.edges.iter().filter(|e| e.back_edge) {
            lane_loops[lane_of[e.from]] += 1;
        }
        for lane in 0..a.lanes.len() {
            if lane_loops[lane] > 0 {
                lane_width[lane] += LANE_LOOP_MARGIN + lane_loops[lane] as f64 * LANE_LOOP_SPACING;
            }
        }
        let mut x = left_margin;
        for lane in 0..a.lanes.len() {
            lane_left[lane] = x;
            x += lane_width[lane] + gap;
        }
        x - left_margin - gap
    } else {
        total
    };
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 30.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, y)
        })?;
        y += text::dimensions(m, title)?.1 + 20.0;
    }
    let header_top = y;
    if laned {
        for (lane, name) in a.lanes.iter().enumerate() {
            let (w, _) = text::dimensions(m, name)?;
            scene.with_owner(Owner::Group(lane), |scene| {
                text::draw(
                    scene,
                    m,
                    name,
                    lane_left[lane] + (lane_base[lane] - w) / 2.0,
                    y + LANE_HEADER_VERTICAL_PADDING,
                )
            })?;
        }
        y += header_height + vertical_gap / 3.0;
    }
    let mut boxes = vec![Bounds::default(); n];
    let mut row_tops = vec![0.0; rows.len()];
    let mut row_bottoms = vec![0.0; rows.len()];
    let side_ctx = SideCtx {
        a,
        plain: (0..a.edges.len())
            .map(|i| !a.edges[i].back_edge && !bypass[i])
            .collect(),
        ranks: &ranks,
        rows: &rows,
        gap: vertical_gap,
    };
    // Side routes leave decisions from their corners and enter merges at theirs. They only apply
    // without swimlanes, whose columns a horizontal run could cross.
    let mut exit_side: Vec<Option<bool>> = vec![None; a.edges.len()];
    let mut entry_side: Vec<Option<bool>> = vec![None; a.edges.len()];
    for (row_index, row) in rows.iter().enumerate() {
        let h = row
            .iter()
            .map(|id| f64::max(sizes[*id].1, note_height[*id]))
            .fold(0.0, f64::max);
        let top = if laned {
            y
        } else {
            let mut x = left_margin + (total - widths[row_index]) / 2.0;
            for &id in row {
                x += left_pad[id];
                boxes[id] = Bounds {
                    x,
                    y: 0.0,
                    width: sizes[id].0,
                    height: sizes[id].1,
                };
                x += sizes[id].0 + right_pad[id] + gap;
            }
            let plan = side_ctx.row(row_index, &boxes, y);
            for &(e, left) in &plan.exits {
                exit_side[e] = Some(left);
            }
            for &(e, left) in &plan.entries {
                entry_side[e] = Some(left);
            }
            plan.top
        };
        row_tops[row_index] = top;
        if laned {
            for &id in row {
                let lane = lane_of[id];
                let block = sizes[id].0 + left_pad[id] + right_pad[id];
                boxes[id] = Bounds {
                    x: lane_left[lane] + (lane_base[lane] - block) / 2.0 + left_pad[id],
                    y: top + (h - sizes[id].1) / 2.0,
                    width: sizes[id].0,
                    height: sizes[id].1,
                };
            }
        } else {
            for &id in row {
                boxes[id].y = top + (h - sizes[id].1) / 2.0;
            }
        }
        row_bottoms[row_index] = top + h;
        y = top + h + vertical_gap;
    }
    if laned {
        let bottom = row_bottoms.last().copied().unwrap_or(header_top);
        for (lane, &left) in lane_left.iter().enumerate().skip(1) {
            let x = left - gap / 2.0;
            scene.with_owner(Owner::Group(lane), |scene| {
                scene.line(vec![pt(x, header_top), pt(x, bottom)], false)
            })?;
        }
    }
    for (id, node) in a.nodes.iter().enumerate() {
        if let Kind::Note {
            side, attached_to, ..
        } = &node.kind
        {
            let target = boxes[*attached_to];
            let (w, h) = sizes[id];
            let x = match side {
                NoteSide::Left => target.x - NOTE_GAP - w,
                NoteSide::Right => target.x + target.width + NOTE_GAP,
            };
            boxes[id] = Bounds {
                x,
                y: target.y + target.height / 2.0 - h / 2.0,
                width: w,
                height: h,
            };
        }
    }
    // A bar spans from its outermost branch column to the next and previous bars, so it covers
    // every branch it starts or joins. Children of a fork are on the row below it; the exits of a
    // join are above it.
    for (id, node) in a.nodes.iter().enumerate() {
        if !matches!(node.kind, Kind::Fork | Kind::Join) {
            continue;
        }
        let mut xs = a.edges.iter().filter_map(|e| match node.kind {
            Kind::Fork if e.from == id => Some(boxes[e.to].x + boxes[e.to].width / 2.0),
            Kind::Join if e.to == id => Some(boxes[e.from].x + boxes[e.from].width / 2.0),
            _ => None,
        });
        let first = xs.next().unwrap_or(0.0);
        let (left, right) = xs.fold((first, first), |(l, r), x| (l.min(x), r.max(x)));
        boxes[id] = Bounds {
            x: left - FORK_BAR_OVERHANG,
            y: boxes[id].y,
            width: (right - left) + 2.0 * FORK_BAR_OVERHANG,
            height: FORK_BAR_HEIGHT,
        };
    }
    // Edges per node on each side, and bar membership, for the bar port rule below.
    let mut incoming = vec![0usize; n];
    let mut outgoing = vec![0usize; n];
    for e in &a.edges {
        outgoing[e.from] += 1;
        incoming[e.to] += 1;
    }
    let is_bar: Vec<bool> = a
        .nodes
        .iter()
        .map(|node| matches!(node.kind, Kind::Fork | Kind::Join))
        .collect();
    let mut back_lane = 0usize;
    let mut bypass_lane = 0usize;
    for (edge_index, e) in a.edges.iter().enumerate() {
        let from = boxes[e.from];
        let to = boxes[e.to];
        let points = if e.back_edge {
            let x = if laned {
                let lane = lane_of[e.from];
                let slot = lane_loop_next[lane];
                lane_loop_next[lane] += 1;
                lane_left[lane]
                    + lane_base[lane]
                    + LANE_LOOP_MARGIN
                    + slot as f64 * LANE_LOOP_SPACING
            } else {
                left_margin + total + 35.0 + back_lane as f64 * 25.0
            };
            back_lane += 1;
            let below = row_bottoms[ranks[e.from]] + vertical_gap / 3.0;
            let above = row_tops[ranks[e.to]] - vertical_gap / 3.0;
            vec![
                pt(from.x + from.width / 2.0, from.y + from.height),
                pt(from.x + from.width / 2.0, below),
                pt(x, below),
                pt(x, above),
                pt(to.x + to.width / 2.0, above),
                pt(to.x + to.width / 2.0, to.y),
            ]
        } else if bypass[edge_index] {
            bypass_lane += 1;
            let x = left_margin - bypass_lane as f64 * 25.0;
            let below = row_bottoms[ranks[e.from]] + vertical_gap / 3.0;
            let above = row_tops[ranks[e.to]] - vertical_gap / 3.0;
            vec![
                pt(from.x + from.width / 2.0, from.y + from.height),
                pt(from.x + from.width / 2.0, below),
                pt(x, below),
                pt(x, above),
                pt(to.x + to.width / 2.0, above),
                pt(to.x + to.width / 2.0, to.y),
            ]
        } else if let Some(left) = exit_side[edge_index] {
            // A branch leaves its decision from the corner at mid-height, runs level to the
            // branch's centre, and drops into the branch.
            let corner = pt(
                if left { from.x } else { from.x + from.width },
                from.y + from.height / 2.0,
            );
            let cx = to.x + to.width / 2.0;
            vec![corner, pt(cx, corner.y), pt(cx, to.y)]
        } else if let Some(left) = entry_side[edge_index] {
            // A merge input drops from its source and enters the merge at its corner.
            let cx = from.x + from.width / 2.0;
            let corner = pt(
                if left { to.x } else { to.x + to.width },
                to.y + to.height / 2.0,
            );
            vec![pt(cx, from.y + from.height), pt(cx, corner.y), corner]
        } else {
            // A bar with one edge on a side lets that edge drop straight from its partner's centre
            // when the partner is within the bar's span and the bar end margin of the bar centre.
            // Bars with several edges on a side keep the shared centre port, so no branch moves.
            let (from_x, to_x) = (from.x + from.width / 2.0, to.x + to.width / 2.0);
            let (start_x, end_x) = match (is_bar[e.from], is_bar[e.to]) {
                (true, false) if outgoing[e.from] == 1 => {
                    (bar_port_x(from, to_x).unwrap_or(from_x), to_x)
                }
                (false, true) if incoming[e.to] == 1 => {
                    (from_x, bar_port_x(to, from_x).unwrap_or(to_x))
                }
                _ => (from_x, to_x),
            };
            let start = pt(start_x, from.y + from.height);
            let end = pt(end_x, to.y);
            // With swimlanes the horizontal run sits in the gap below the source row, so it cannot
            // cross a taller node of another lane that shares the source row.
            let mid = if laned {
                row_bottoms[ranks[e.from]] + vertical_gap / 3.0
            } else {
                (start.y + end.y) / 2.0
            };
            vec![start, pt(start.x, mid), pt(end.x, mid), end]
        };
        scene.with_owner(Owner::Edge(edge_index), |scene| {
            scene.line(points.clone(), false)?;
            head(
                scene,
                points[points.len() - 2],
                points[points.len() - 1],
                false,
            )
        })?;
        if !e.label.is_empty() {
            let branch = m.role(11.0);
            let (w, h) = text::dimensions(&branch, &e.label)?;
            let xx = if e.back_edge {
                points[2].x + 8.0
            } else if exit_side[edge_index].is_some() {
                // Above the level run, centred between the corner and the branch's centre.
                (points[0].x + points[1].x - w) / 2.0
            } else if bypass[edge_index] {
                points[2].x - w - 8.0
            } else if (points[2].x - points[1].x).abs() > 1.0 {
                (points[1].x + points[2].x - w) / 2.0
            } else {
                points[1].x + 10.0
            };
            let label_y = if bypass[edge_index] {
                ((points[2].y + points[3].y - h) / 2.0).max(5.0)
            } else if exit_side[edge_index].is_some() {
                (points[1].y - h - 3.0).max(5.0)
            } else {
                (points[1].y - h - 5.0).max(5.0)
            };
            scene.with_owner(Owner::EdgeLabel(edge_index), |scene| {
                text::draw(scene, &branch, &e.label, xx.max(5.0), label_y)
            })?;
        }
    }
    // Node and note indexes count their own kind in model order.
    let mut node_owner = Vec::with_capacity(a.nodes.len());
    let (mut nodes_seen, mut notes_seen) = (0, 0);
    for node in &a.nodes {
        if matches!(node.kind, Kind::Note { .. }) {
            node_owner.push(Owner::Note(notes_seen));
            notes_seen += 1;
        } else {
            node_owner.push(Owner::Node(nodes_seen));
            nodes_seen += 1;
        }
    }
    for (id, node) in a.nodes.iter().enumerate() {
        let b = boxes[id];
        scene.with_owner(node_owner[id], |scene| {
            draw_activity_node(scene, m, node, b, &boxes)
        })?;
    }
    Ok(scene)
}

/// The x of a bar port for a sole partner at `partner_x`, or `None` when the partner lies outside
/// the bar's span or more than `BAR_PORT_LIMIT` from the bar centre.
fn bar_port_x(bar: Bounds, partner_x: f64) -> Option<f64> {
    let centre = bar.x + bar.width / 2.0;
    let inside = partner_x >= bar.x && partner_x <= bar.x + bar.width;
    (inside && (partner_x - centre).abs() < BAR_PORT_LIMIT).then_some(partner_x)
}

/// Draws one activity node or note (the body of the node loop in [`layout`]).
fn draw_activity_node(
    scene: &mut Scene,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    node: &ActivityNode,
    b: Bounds,
    boxes: &[Bounds],
) -> Result<(), Diagnostic> {
    {
        match &node.kind {
            Kind::Start => scene.push(Primitive::Ellipse {
                bounds: b,
                fill: m.presentation.line_color.clone(),
            })?,
            Kind::Stop => {
                scene.push(Primitive::Ellipse {
                    bounds: b,
                    fill: m.presentation.background_color.clone(),
                })?;
                scene.push(Primitive::Ellipse {
                    bounds: Bounds {
                        x: b.x + 5.0,
                        y: b.y + 5.0,
                        width: b.width - 10.0,
                        height: b.height - 10.0,
                    },
                    fill: m.presentation.line_color.clone(),
                })?;
            }
            Kind::Action(label) => {
                scene.push(Primitive::RoundedRect {
                    bounds: b,
                    fill: m.presentation.node_fill.clone(),
                    role: "activity".into(),
                    radius: 10.0,
                })?;
                text::draw(scene, &m.role(12.0), label, b.x + 16.0, b.y + 12.0)?;
            }
            Kind::Decision(label) => {
                let inset = DECISION_CORNER_INSET;
                scene.push(Primitive::Polygon {
                    points: vec![
                        pt(b.x + inset, b.y),
                        pt(b.x + b.width - inset, b.y),
                        pt(b.x + b.width, b.y + b.height / 2.0),
                        pt(b.x + b.width - inset, b.y + b.height),
                        pt(b.x + inset, b.y + b.height),
                        pt(b.x, b.y + b.height / 2.0),
                    ],
                    fill: m.presentation.node_fill.clone(),
                })?;
                let branch = m.role(11.0);
                let (w, h) = text::dimensions(&branch, label)?;
                text::draw(
                    scene,
                    &branch,
                    label,
                    b.x + (b.width - w) / 2.0,
                    b.y + (b.height - h) / 2.0,
                )?;
            }
            Kind::Fork | Kind::Join => {
                scene.rect(b, &m.presentation.line_color, "fork")?;
            }
            Kind::Merge => {
                scene.push(Primitive::Polygon {
                    points: vec![
                        pt(b.x + b.width / 2.0, b.y),
                        pt(b.x + b.width, b.y + b.height / 2.0),
                        pt(b.x + b.width / 2.0, b.y + b.height),
                        pt(b.x, b.y + b.height / 2.0),
                    ],
                    fill: m.presentation.node_fill.clone(),
                })?;
            }
            Kind::Note {
                side,
                text,
                attached_to,
            } => {
                let target = boxes[*attached_to];
                let cy = target.y + target.height / 2.0;
                let (start, end) = match side {
                    NoteSide::Left => (pt(b.x + b.width, cy), pt(target.x, cy)),
                    NoteSide::Right => (pt(target.x + target.width, cy), pt(b.x, cy)),
                };
                scene.line(vec![start, end], true)?;
                scene.rect(b, &scene.presentation().note_fill.clone(), "note")?;
                text::draw(scene, &m.role(13.0), text, b.x + 12.0, b.y + 8.0)?;
            }
        }
    }
    Ok(())
}
