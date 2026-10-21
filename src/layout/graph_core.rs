//! Family-independent measured graph geometry: ranks, placement, routes and label rectangles.
//!
//! Inputs are measured rectangular node envelopes and directed endpoint indexes. Family
//! adapters own glyphs, line styles, decorations and text emission.
use super::graph_groups::{GapFrame, GroupGeometry, GroupPlan};
use super::graph_lanes::{LaneInterval, assign_lanes};
use crate::domain::scene::pt;
use crate::{Bounds, Diagnostic, DiagnosticCode, Limits, Point};
pub(crate) struct GraphEdgeSpec {
    pub from: usize,
    pub to: usize,
    pub label_size: Option<(f64, f64)>,
    pub from_label_size: Option<(f64, f64)>,
    pub to_label_size: Option<(f64, f64)>,
}
#[derive(Debug, PartialEq)]
pub(crate) struct EdgeGeometry {
    pub points: Vec<Point>,
    pub label: Option<Bounds>,
    pub from_label: Option<Bounds>,
    pub to_label: Option<Bounds>,
}
#[derive(Debug, PartialEq)]
pub(crate) struct GraphGeometry {
    pub nodes: Vec<Bounds>,
    pub edges: Vec<EdgeGeometry>,
}
pub(super) fn valid_size(size: (f64, f64)) -> bool {
    size.0.is_finite() && size.1.is_finite() && size.0 >= 0.0 && size.1 >= 0.0
}
pub(super) fn check_inputs(
    sizes: &[(f64, f64)],
    edges: &[GraphEdgeSpec],
) -> Result<(), Diagnostic> {
    if !sizes.iter().copied().all(valid_size) {
        return Err(Diagnostic::new(
            DiagnosticCode::InvalidMetrics,
            "graph node size must be finite and nonnegative",
        ));
    }
    for e in edges {
        if e.from >= sizes.len() || e.to >= sizes.len() {
            return Err(Diagnostic::new(
                DiagnosticCode::UnknownIdentifier,
                "graph edge endpoint does not name a node",
            ));
        }
        if ![e.label_size, e.from_label_size, e.to_label_size]
            .into_iter()
            .flatten()
            .all(valid_size)
        {
            return Err(Diagnostic::new(
                DiagnosticCode::InvalidMetrics,
                "graph label size must be finite and nonnegative",
            ));
        }
    }
    Ok(())
}
/// Vertical spacing between unlabeled tracks in one gap.
const TRACK: f64 = 12.0;
/// Horizontal spacing between exterior lanes.
const LANE: f64 = 14.0;
/// Horizontal gap between neighboring nodes in one row.
pub(super) const COLUMN_GAP: f64 = 40.0;
/// Terminal corridor: holds 14-unit diamonds and 9-unit arrowheads before the first track.
const CORRIDOR: f64 = 24.0;
/// Endpoint labels start beyond this distance from a row so they never cover
/// 14-unit diamonds or 9-unit arrowheads in the terminal corridor.
const DECORATION_DEPTH: f64 = 16.0;
/// Minimum height of a gap between two rows.
const MIN_ROW_GAP: f64 = 50.0;
/// Clearance between labels and the nodes or tracks they follow.
const CLEAR: f64 = 4.0;
/// Length of the final stub into a Cardinal side midpoint; holds a 9-unit arrowhead and
/// stays inside the 24-unit terminal corridor.
const STUB: f64 = 14.0;
/// Nodes narrower than this attach all routes at their side midpoints.
const MIN_PORTED_WIDTH: f64 = 36.0;
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    SelfLoop,
    SameRow,
    Adjacent,
    Skip,
}
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Top,
    Bottom,
    Right,
}
/// One horizontal route segment allocated to a gap before placement.
struct Track {
    edge: usize,
    labelled: bool,
    offset: f64,
}
struct Gap {
    tracks: Vec<Track>,
    top_margin: f64,
    bottom_margin: f64,
    /// Height of endpoint-label rows stacked below the upper row and above the lower row.
    top_stack: f64,
    bottom_stack: f64,
    height: f64,
    y: f64,
}
/// Where routes meet a node envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AttachmentPolicy {
    /// Ports spread along the side (side midpoints for narrow nodes); self loops leave the
    /// right side at distinct heights.
    Spread,
    /// Every route meets the top, bottom or right side midpoint, so the point also lies on
    /// an inscribed ellipse.
    Cardinal,
}
pub(crate) fn layout_geometry(
    sizes: &[(f64, f64)],
    edges: &[GraphEdgeSpec],
    origin: Point,
    limits: &Limits,
) -> Result<GraphGeometry, Diagnostic> {
    let policies = vec![AttachmentPolicy::Spread; sizes.len()];
    layout_geometry_with_attachments(sizes, edges, &policies, origin, limits)
}
pub(crate) fn layout_geometry_with_attachments(
    sizes: &[(f64, f64)],
    edges: &[GraphEdgeSpec],
    policies: &[AttachmentPolicy],
    origin: Point,
    limits: &Limits,
) -> Result<GraphGeometry, Diagnostic> {
    layout_core(sizes, edges, policies, None, origin, limits).map(|(geometry, _)| geometry)
}
/// Shared layout. Without a plan this is the flat layout; a [`GroupPlan`] reorders rows,
/// reserves border and header space in the gaps and places nodes in group bands. Ranking,
/// track allocation, lanes, ports and routing are the same in both cases.
pub(super) fn layout_core(
    sizes: &[(f64, f64)],
    edges: &[GraphEdgeSpec],
    policies: &[AttachmentPolicy],
    mut plan: Option<&mut GroupPlan<'_>>,
    origin: Point,
    limits: &Limits,
) -> Result<(GraphGeometry, Vec<GroupGeometry>), Diagnostic> {
    check_inputs(sizes, edges)?;
    if policies.len() != sizes.len() {
        return Err(Diagnostic::new(
            DiagnosticCode::InvalidMetrics,
            "one attachment policy is required per graph node",
        ));
    }
    let n = sizes.len();
    let mut rows = super::graph_rank::rank_rows(n, edges);
    if let Some(plan) = plan.as_deref_mut() {
        plan.order_rows(&mut rows);
    }
    let mut row_of = vec![0usize; n];
    let mut position = vec![0.0f64; n];
    for (r, row) in rows.iter().enumerate() {
        for (i, id) in row.iter().enumerate() {
            row_of[*id] = r;
            position[*id] = (i as f64 + 0.5) / row.len() as f64;
        }
    }
    // Classify routes and reserve every track, lane and label band before placing nodes.
    let mut gaps: Vec<Gap> = (0..=rows.len())
        .map(|_| Gap {
            tracks: Vec::new(),
            top_margin: CORRIDOR,
            bottom_margin: CORRIDOR,
            top_stack: 0.0,
            bottom_stack: 0.0,
            height: 0.0,
            y: 0.0,
        })
        .collect();
    let mut shapes = Vec::with_capacity(edges.len());
    let mut sides = Vec::with_capacity(edges.len());
    let mut edge_gaps = Vec::with_capacity(edges.len());
    let mut self_loops = vec![0usize; n];
    let mut self_index = Vec::with_capacity(edges.len());
    let mut label_offsets: Vec<[f64; 2]> = Vec::with_capacity(edges.len());
    for (index, e) in edges.iter().enumerate() {
        let (a, b) = (row_of[e.from], row_of[e.to]);
        let shape = if e.from == e.to {
            Shape::SelfLoop
        } else if a == b {
            Shape::SameRow
        } else if a.abs_diff(b) == 1 {
            Shape::Adjacent
        } else {
            Shape::Skip
        };
        let down = b > a;
        // Gap index g lies above row g; the last gap lies below the last row.
        let (from_side, to_side, first, second) = match shape {
            Shape::SelfLoop => (Side::Right, Side::Bottom, a + 1, None),
            Shape::SameRow => (Side::Bottom, Side::Bottom, a + 1, None),
            Shape::Adjacent if down => (Side::Bottom, Side::Top, a + 1, None),
            Shape::Adjacent => (Side::Top, Side::Bottom, a, None),
            Shape::Skip if down => (Side::Bottom, Side::Top, a + 1, Some(b)),
            Shape::Skip => (Side::Top, Side::Bottom, a, Some(b + 1)),
        };
        gaps[first].tracks.push(Track {
            edge: index,
            labelled: true,
            offset: 0.0,
        });
        if let Some(second) = second {
            gaps[second].tracks.push(Track {
                edge: index,
                labelled: false,
                offset: 0.0,
            });
        }
        if shape == Shape::SelfLoop {
            self_index.push(self_loops[e.from]);
            self_loops[e.from] += 1;
        } else {
            self_index.push(0);
        }
        // Endpoint labels are stacked in their own rows of the gap margin, so they cover
        // neither decorations nor each other.
        let mut offsets = [0.0; 2];
        for (slot, (side, node, size)) in [
            (from_side, e.from, e.from_label_size),
            (to_side, e.to, e.to_label_size),
        ]
        .into_iter()
        .enumerate()
        {
            let Some((_, h)) = size else { continue };
            let gap = match side {
                Side::Bottom | Side::Right => &mut gaps[row_of[node] + 1].top_stack,
                Side::Top => &mut gaps[row_of[node]].bottom_stack,
            };
            offsets[slot] = DECORATION_DEPTH + *gap;
            *gap += h + CLEAR;
        }
        label_offsets.push(offsets);
        shapes.push(shape);
        sides.push((from_side, to_side));
        edge_gaps.push((first, second));
    }
    let last_gap = gaps.len() - 1;
    // Group bottom borders follow the upper row's margin; headers precede the lower row's.
    let reserves = plan.as_deref_mut().map(|p| p.reserves(gaps.len()));
    for (g, gap) in gaps.iter_mut().enumerate() {
        let (borders, headers) = reserves.as_ref().map_or((0.0, 0.0), |r| r[g]);
        for (margin, stack) in [
            (&mut gap.top_margin, gap.top_stack),
            (&mut gap.bottom_margin, gap.bottom_stack),
        ] {
            if stack > 0.0 {
                *margin = margin.max(DECORATION_DEPTH + stack + CLEAR);
            }
        }
        let mut offset = gap.top_margin + borders;
        for track in &mut gap.tracks {
            track.offset = offset;
            let label = edges[track.edge].label_size.filter(|_| track.labelled);
            offset += label.map_or(TRACK, |(_, h)| (h + 2.0 * CLEAR).max(TRACK));
        }
        let reserved = borders > 0.0 || headers > 0.0;
        gap.height = if gap.tracks.is_empty() && !reserved {
            if g == 0 || g == last_gap {
                0.0
            } else {
                MIN_ROW_GAP
            }
        } else if gap.tracks.is_empty() && (g == 0 || g == last_gap) {
            // Outer gaps hold only the borders below or the headers above their one row.
            let below = if borders > 0.0 {
                gap.top_margin + borders
            } else {
                0.0
            };
            let above = if headers > 0.0 {
                headers + gap.bottom_margin
            } else {
                0.0
            };
            below + above
        } else {
            (offset + headers + gap.bottom_margin).max(MIN_ROW_GAP)
        };
    }
    // Horizontal placement: exterior lanes, then centered rows with self-loop reserves.
    let reserve = |id: usize| {
        if self_loops[id] == 0 {
            0.0
        } else {
            16.0 + LANE * self_loops[id] as f64 + CLEAR
        }
    };
    let left_start = origin.x;
    let row_width = |row: &[usize]| {
        row.iter()
            .map(|id| sizes[*id].0 + reserve(*id))
            .sum::<f64>()
            + COLUMN_GAP * row.len().saturating_sub(1) as f64
    };
    let (placed, max_width) = match plan.as_deref_mut() {
        Some(plan) => {
            let (xs, width) = plan.place(&rows, &|id| sizes[id].0 + reserve(id), left_start);
            (Some(xs), width)
        }
        None => (None, rows.iter().map(|r| row_width(r)).fold(0.0, f64::max)),
    };
    let mut bounds = vec![Bounds::default(); n];
    let mut y = origin.y;
    for (r, row) in rows.iter().enumerate() {
        gaps[r].y = y;
        y += gaps[r].height;
        let mut x = left_start + (max_width - row_width(row)) / 2.0;
        let mut row_h: f64 = 0.0;
        for &id in row {
            let (w, h) = sizes[id];
            bounds[id] = Bounds {
                x: placed.as_ref().map_or(x, |xs| xs[id]),
                y,
                width: w,
                height: h,
            };
            x += w + reserve(id) + COLUMN_GAP;
            row_h = row_h.max(h);
        }
        y += row_h;
    }
    gaps[last_gap].y = y;
    // Rank-skipping routes stay local when the target column is clear of intermediate rows;
    // otherwise they use an exterior lane on the preferred side. Lanes are shared only by
    // disjoint closed gap intervals. Left lanes shift the placed nodes right.
    let mut lanes: Vec<Option<(bool, usize)>> = vec![None; edges.len()];
    let mut sides_intervals: [Vec<LaneInterval>; 2] = [Vec::new(), Vec::new()];
    for (index, e) in edges.iter().enumerate() {
        if shapes[index] != Shape::Skip {
            continue;
        }
        let target = bounds[e.to];
        let (low, high) = (
            row_of[e.from].min(row_of[e.to]),
            row_of[e.from].max(row_of[e.to]),
        );
        let blocked = rows[low + 1..high].iter().flatten().any(|id| {
            let b = bounds[*id];
            b.x < target.x + target.width + CLEAR && target.x < b.x + b.width + reserve(*id) + CLEAR
        });
        if blocked {
            let left = position[e.from] + position[e.to] <= 1.0;
            let (first, second) = edge_gaps[index];
            sides_intervals[usize::from(!left)].push(LaneInterval {
                start_gap: first,
                end_gap: second.expect("skip routes reserve two gaps"),
                edge: index,
            });
        }
    }
    let mut lane_counts = [0usize; 2];
    for (side, intervals) in sides_intervals.iter().enumerate() {
        for (edge, lane) in assign_lanes(intervals) {
            lanes[edge] = Some((side == 0, lane));
            lane_counts[side] = lane_counts[side].max(lane + 1);
        }
    }
    let [left_lanes, _] = lane_counts;
    let mut shift = 0.0;
    if left_lanes > 0 {
        shift = LANE * left_lanes as f64 + 20.0;
        for b in &mut bounds {
            b.x += shift;
        }
    }
    let left_start = left_start
        + if left_lanes > 0 {
            LANE * left_lanes as f64 + 20.0
        } else {
            0.0
        };
    let lane_x = |(left, k): (bool, usize)| {
        if left {
            origin.x + LANE * (left_lanes - k) as f64 - LANE / 2.0
        } else {
            left_start + max_width + 20.0 + LANE * k as f64
        }
    };
    let track_y = |g: usize, edge: usize, labelled: bool| {
        let gap = &gaps[g];
        let track = gap
            .tracks
            .iter()
            .find(|t| t.edge == edge && t.labelled == labelled)
            .expect("track reserved for every route segment");
        gap.y + track.offset
    };
    // Loop exits, ports ordered by the horizontal destination of their first segment.
    let loop_geometry = |index: usize| {
        let e = &edges[index];
        let b = bounds[e.from];
        let j = self_index[index];
        let count = self_loops[e.from];
        let exit = if policies[e.from] == AttachmentPolicy::Cardinal {
            b.y + b.height / 2.0
        } else {
            b.y + b.height * (j + 1) as f64 / (count + 1) as f64
        };
        (exit, b.x + b.width + 16.0 + LANE * j as f64)
    };
    let center = |id: usize| bounds[id].x + bounds[id].width / 2.0;
    let mut attachments: Vec<Vec<(f64, usize, bool)>> = vec![Vec::new(); 2 * n];
    for (index, e) in edges.iter().enumerate() {
        let toward = |other: usize| match (shapes[index], lanes[index]) {
            (Shape::SelfLoop, _) => loop_geometry(index).1,
            (_, Some(lane)) => lane_x(lane),
            _ => center(other),
        };
        for (is_from, side, own, other) in [
            (true, sides[index].0, e.from, e.to),
            (false, sides[index].1, e.to, e.from),
        ] {
            let slot = match side {
                Side::Top => 2 * own,
                Side::Bottom => 2 * own + 1,
                Side::Right => continue,
            };
            attachments[slot].push((toward(other), index, is_from));
        }
    }
    let mut ports = vec![(0.0f64, 0.0f64); edges.len()];
    for (slot, list) in attachments.iter_mut().enumerate() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)));
        let b = bounds[slot / 2];
        let count = list.len();
        for (k, (_, index, is_from)) in list.iter().enumerate() {
            // Cardinal nodes keep spread approach columns; routes jog to the midpoint later.
            let x = if b.width < MIN_PORTED_WIDTH {
                b.x + b.width / 2.0
            } else {
                b.x + b.width * (k + 1) as f64 / (count + 1) as f64
            };
            if *is_from {
                ports[*index].0 = x;
            } else {
                ports[*index].1 = x;
            }
        }
    }
    let side_y = |id: usize, side: Side| match side {
        Side::Top => bounds[id].y,
        _ => bounds[id].y + bounds[id].height,
    };
    let mut result = Vec::with_capacity(edges.len());
    for (index, e) in edges.iter().enumerate() {
        let (from_side, to_side) = sides[index];
        let (px, qx) = ports[index];
        let (first, second) = edge_gaps[index];
        let t1 = track_y(first, index, true);
        let end = pt(qx, side_y(e.to, to_side));
        let mut points = match (shapes[index], second, lanes[index]) {
            (Shape::SelfLoop, ..) => {
                let (y0, x0) = loop_geometry(index);
                let right = bounds[e.from].x + bounds[e.from].width;
                vec![pt(right, y0), pt(x0, y0), pt(x0, t1), pt(qx, t1), end]
            }
            (_, Some(second), Some(lane)) => {
                let lx = lane_x(lane);
                let t2 = track_y(second, index, false);
                vec![
                    pt(px, side_y(e.from, from_side)),
                    pt(px, t1),
                    pt(lx, t1),
                    pt(lx, t2),
                    pt(qx, t2),
                    end,
                ]
            }
            _ => vec![
                pt(px, side_y(e.from, from_side)),
                pt(px, t1),
                pt(qx, t1),
                end,
            ],
        };
        // Cardinal endpoints share the side midpoint only on a short final stub, so
        // parallel and opposite routes stay distinct.
        let stub = |node: usize, side: Side, x: f64| {
            let b = bounds[node];
            let (cx, y) = (b.x + b.width / 2.0, side_y(node, side));
            let jog = if side == Side::Top {
                y - STUB
            } else {
                y + STUB
            };
            [pt(cx, y), pt(cx, jog), pt(x, jog)]
        };
        if policies[e.from] == AttachmentPolicy::Cardinal && from_side != Side::Right {
            let start = stub(e.from, from_side, px);
            points.splice(0..1, start);
        }
        if policies[e.to] == AttachmentPolicy::Cardinal {
            let mut end = stub(e.to, to_side, qx);
            end.reverse();
            let last = points.len() - 1;
            points.splice(last.., end);
        }
        simplify(&mut points);
        let label = e.label_size.map(|(width, height)| {
            let left = match shapes[index] {
                Shape::SelfLoop => qx,
                _ => px.min(lanes[index].map_or(qx, lane_x)),
            };
            Bounds {
                x: left + 6.0,
                y: t1 + CLEAR,
                width,
                height,
            }
        });
        let end_label = |size: Option<(f64, f64)>, side: Side, node: usize, x: f64, slot: usize| {
            size.map(|(width, height)| {
                let offset = label_offsets[index][slot];
                let y = match side {
                    Side::Top => gaps[row_of[node]].y + gaps[row_of[node]].height - offset - height,
                    Side::Bottom | Side::Right => gaps[row_of[node] + 1].y + offset,
                };
                let x = if side == Side::Right {
                    bounds[node].x + bounds[node].width + CLEAR
                } else {
                    x + 6.0
                };
                Bounds {
                    x,
                    y,
                    width,
                    height,
                }
            })
        };
        result.push(EdgeGeometry {
            points,
            label,
            from_label: end_label(e.from_label_size, from_side, e.from, px, 0),
            to_label: end_label(e.to_label_size, to_side, e.to, qx, 1),
        });
    }
    let group_geometry = plan.as_deref().map_or_else(Vec::new, |plan| {
        let frames: Vec<GapFrame> = gaps
            .iter()
            .map(|gap| GapFrame {
                y: gap.y,
                height: gap.height,
                top_margin: gap.top_margin,
                bottom_margin: gap.bottom_margin,
            })
            .collect();
        plan.geometry(&frames, shift)
    });
    let extents = bounds
        .iter()
        .copied()
        .chain(group_geometry.iter().map(|g| g.bounds))
        .chain(
            result
                .iter()
                .flat_map(|e| [e.label, e.from_label, e.to_label].into_iter().flatten()),
        )
        .map(|b| (b.x + b.width).max(b.y + b.height))
        .chain(
            result
                .iter()
                .flat_map(|e| e.points.iter().map(|p| p.x.max(p.y))),
        )
        .fold(0.0, f64::max);
    if !extents.is_finite() || extents > limits.dimension {
        return Err(Diagnostic::new(
            DiagnosticCode::ResourceLimit,
            "graph layout exceeds the dimension limit",
        ));
    }
    Ok((
        GraphGeometry {
            nodes: bounds,
            edges: result,
        },
        group_geometry,
    ))
}
/// Remove repeated points and collinear interior points of an orthogonal route.
fn simplify(points: &mut Vec<Point>) {
    points.dedup_by(|b, a| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9);
    let mut i = 1;
    while i + 1 < points.len() {
        let (a, b, c) = (points[i - 1], points[i], points[i + 1]);
        if ((a.x - b.x).abs() < 1e-9 && (b.x - c.x).abs() < 1e-9)
            || ((a.y - b.y).abs() < 1e-9 && (b.y - c.y).abs() < 1e-9)
        {
            points.remove(i);
        } else {
            i += 1;
        }
    }
}
/// Shared stress fixtures and guarantee checks for the core and grouped geometry tests.
#[cfg(test)]
pub(crate) mod test_support {
    use super::{EdgeGeometry, GraphEdgeSpec, GraphGeometry};
    use crate::domain::scene::pt;
    use crate::{Bounds, Point};
    /// Deterministic pseudo-random generator shared by the stress fixtures.
    pub(crate) struct Lcg(pub u64);
    impl Lcg {
        pub(crate) fn next(&mut self, m: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % m
        }
    }
    /// Pseudo-random graph with uneven sizes, skips, cycles, self and parallel edges.
    pub(crate) fn stress_graph(
        seed: u64,
        nodes: u64,
        edges: usize,
    ) -> (Vec<(f64, f64)>, Vec<GraphEdgeSpec>) {
        let mut rng = Lcg(seed);
        let sizes: Vec<_> = (0..nodes)
            .map(|_| (10.0 + rng.next(200) as f64, 10.0 + rng.next(150) as f64))
            .collect();
        let specs: Vec<_> = (0..edges)
            .map(|_| {
                let from = rng.next(nodes) as usize;
                let to = if rng.next(8) == 0 {
                    from
                } else {
                    rng.next(nodes) as usize
                };
                let label = |rng: &mut Lcg| {
                    (rng.next(3) > 0)
                        .then(|| (5.0 + rng.next(120) as f64, 8.0 + rng.next(60) as f64))
                };
                GraphEdgeSpec {
                    from,
                    to,
                    label_size: label(&mut rng),
                    from_label_size: label(&mut rng),
                    to_label_size: label(&mut rng),
                }
            })
            .collect();
        (sizes, specs)
    }
    pub(crate) fn touches(b: &Bounds, p: Point) -> bool {
        let e = 0.01;
        let in_x = p.x >= b.x - e && p.x <= b.x + b.width + e;
        let in_y = p.y >= b.y - e && p.y <= b.y + b.height + e;
        (in_x && ((p.y - b.y).abs() < e || (p.y - b.y - b.height).abs() < e))
            || (in_y && ((p.x - b.x).abs() < e || (p.x - b.x - b.width).abs() < e))
    }
    pub(crate) fn interior_hit(b: &Bounds, a: Point, c: Point, pad: f64) -> bool {
        a.x.max(c.x) > b.x - pad
            && a.x.min(c.x) < b.x + b.width + pad
            && a.y.max(c.y) > b.y - pad
            && a.y.min(c.y) < b.y + b.height + pad
    }
    pub(crate) fn labels(e: &EdgeGeometry) -> impl Iterator<Item = Bounds> {
        [e.label, e.from_label, e.to_label].into_iter().flatten()
    }
    /// Nodes are disjoint, routes are orthogonal, end on their nodes and enter no node,
    /// labels keep 4 units from nodes and are pairwise disjoint.
    pub(crate) fn assert_core_guarantees(g: &GraphGeometry, specs: &[GraphEdgeSpec]) {
        for (i, a) in g.nodes.iter().enumerate() {
            for b in &g.nodes[i + 1..] {
                assert!(!interior_hit(
                    a,
                    pt(b.x, b.y),
                    pt(b.x + b.width, b.y + b.height),
                    1.0
                ));
            }
        }
        for (e, spec) in g.edges.iter().zip(specs) {
            assert!(touches(&g.nodes[spec.from], e.points[0]));
            assert!(touches(&g.nodes[spec.to], *e.points.last().unwrap()));
            if spec.from == spec.to {
                assert!(e.points.len() == 5);
            }
            let last = e.points.len() - 2;
            for (i, s) in e.points.windows(2).enumerate() {
                // Same tolerance as `simplify`, which merges points closer than 1e-9.
                let orthogonal = (s[0].x - s[1].x).abs() < 1e-9 || (s[0].y - s[1].y).abs() < 1e-9;
                assert!(orthogonal, "diagonal {:?}", e.points);
                for b in &g.nodes {
                    assert!(!interior_hit(b, s[0], s[1], -0.01), "route enters node");
                    if i != 0 && i != last {
                        assert!(
                            !interior_hit(b, s[0], s[1], 0.01),
                            "nonterminal touches node"
                        );
                    }
                }
            }
            for l in labels(e) {
                for b in &g.nodes {
                    let corner = pt(l.x + l.width, l.y + l.height);
                    assert!(
                        !interior_hit(b, pt(l.x, l.y), corner, 4.0 - 0.01),
                        "label near node"
                    );
                }
            }
        }
        let all: Vec<_> = g.edges.iter().flat_map(labels).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                let corner = pt(b.x + b.width, b.y + b.height);
                assert!(
                    !interior_hit(a, pt(b.x, b.y), corner, -0.01),
                    "labels overlap"
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::test_support::touches;
    use super::*;
    fn edge(from: usize, to: usize) -> GraphEdgeSpec {
        GraphEdgeSpec {
            from,
            to,
            label_size: Some((30.0, 12.0)),
            from_label_size: None,
            to_label_size: None,
        }
    }
    #[test]
    fn geometry_results_keep_input_indexes() {
        let sizes = [(80.0, 40.0), (120.0, 60.0), (60.0, 30.0), (90.0, 50.0)];
        // Deliberately not in topological or index order.
        let specs = [edge(2, 3), edge(0, 1), edge(3, 0), edge(1, 2), edge(0, 2)];
        let g = layout_geometry(&sizes, &specs, pt(10.0, 10.0), &Limits::default()).unwrap();
        assert_eq!(g.nodes.len(), sizes.len());
        assert_eq!(g.edges.len(), specs.len());
        for (b, (w, h)) in g.nodes.iter().zip(sizes) {
            assert_eq!((b.width, b.height), (w, h));
        }
        for (e, spec) in g.edges.iter().zip(&specs) {
            assert!(touches(&g.nodes[spec.from], e.points[0]));
            assert!(touches(&g.nodes[spec.to], *e.points.last().unwrap()));
            assert!(e.label.is_some());
            assert!(e.from_label.is_none() && e.to_label.is_none());
        }
    }
    #[test]
    fn geometry_rejects_invalid_indexes_and_metrics() {
        let limits = Limits::default();
        let sizes = [(10.0, 10.0), (10.0, 10.0)];
        let err = layout_geometry(&sizes, &[edge(0, 2)], pt(0.0, 0.0), &limits).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
        for bad in [(f64::NAN, 1.0), (-1.0, 1.0), (1.0, f64::INFINITY)] {
            let err = layout_geometry(&[bad, (1.0, 1.0)], &[edge(0, 1)], pt(0.0, 0.0), &limits)
                .unwrap_err();
            assert_eq!(err.code, DiagnosticCode::InvalidMetrics);
        }
        let mut labelled = edge(0, 1);
        labelled.to_label_size = Some((f64::NAN, 2.0));
        let err = layout_geometry(&sizes, &[labelled], pt(0.0, 0.0), &limits).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::InvalidMetrics);
    }
    #[test]
    fn routes_and_labels_clear_every_node() {
        // Deterministic pseudo-random graph with uneven sizes, skips, cycles, self and parallel edges.
        let (sizes, specs) = test_support::stress_graph(7, 40, 90);
        let g = layout_geometry(&sizes, &specs, pt(20.0, 20.0), &Limits::default()).unwrap();
        test_support::assert_core_guarantees(&g, &specs);
        let tiny = Limits {
            dimension: 300.0,
            ..Limits::default()
        };
        let err = layout_geometry(&sizes, &specs, pt(20.0, 20.0), &tiny).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::ResourceLimit);
    }
    #[test]
    fn huge_cycles_render_or_report_resource_limit() {
        let n = 40_000;
        let sizes = vec![(50.0, 20.0); n];
        let specs: Vec<_> = (0..n).map(|i| edge(i, (i + 1) % n)).collect();
        match layout_geometry(&sizes, &specs, pt(0.0, 0.0), &Limits::default()) {
            Ok(g) => assert!(g.nodes.iter().all(|b| b.y.is_finite())),
            Err(e) => assert_eq!(e.code, DiagnosticCode::ResourceLimit),
        }
    }
    #[test]
    fn cardinal_attachments_meet_side_midpoints() {
        let sizes = [(120.0, 60.0), (100.0, 50.0)];
        let specs = [edge(0, 1), edge(0, 1), edge(1, 0), edge(0, 0), edge(0, 0)];
        let policies = [AttachmentPolicy::Cardinal, AttachmentPolicy::Spread];
        let g = layout_geometry_with_attachments(
            &sizes,
            &specs,
            &policies,
            pt(10.0, 10.0),
            &Limits::default(),
        )
        .unwrap();
        let a = g.nodes[0];
        let (cx, cy) = (a.x + a.width / 2.0, a.y + a.height / 2.0);
        for (e, spec) in g.edges.iter().zip(&specs) {
            for (end, node) in [
                (e.points[0], spec.from),
                (*e.points.last().unwrap(), spec.to),
            ] {
                if node == 0 {
                    let mid = (end.x - cx).abs() < 1e-9
                        || ((end.y - cy).abs() < 1e-9 && (end.x - a.x - a.width).abs() < 1e-9);
                    assert!(mid, "{end:?} is not a side midpoint");
                }
            }
        }
        for (i, a) in g.edges.iter().enumerate() {
            for b in &g.edges[i + 1..] {
                assert_ne!(a.points, b.points);
            }
        }
        let err = layout_geometry_with_attachments(
            &sizes,
            &specs,
            &policies[..1],
            pt(0.0, 0.0),
            &Limits::default(),
        )
        .unwrap_err();
        assert_eq!(err.code, DiagnosticCode::InvalidMetrics);
    }
}
