//! Family-independent measured graph geometry: ranks, placement, routes and label rectangles.
//!
//! Inputs are measured rectangular node envelopes and directed endpoint indexes. Family
//! adapters own glyphs, line styles, decorations and text emission.
use super::graph_groups::{End, GROUP_PAD, GapFrame, GroupGeometry, GroupPlan, Region};
use super::graph_label_clear::{self, edge_label_rect, endpoint_label_rect};
use super::graph_lanes::{LaneInterval, assign_lanes, interleaved};
use super::graph_skip_cost::{
    MAX_MIXED_TRACKS, MAX_TRACKS, TrackPath, best_order, segments, varying_cost,
};
use crate::domain::scene::pt;
use crate::{Bounds, Diagnostic, DiagnosticCode, GraphDirection, Limits, Point};
pub(crate) struct GraphEdgeSpec {
    pub from: usize,
    pub to: usize,
    pub label_size: Option<(f64, f64)>,
    pub from_label_size: Option<(f64, f64)>,
    pub to_label_size: Option<(f64, f64)>,
    /// Ranks `to` before `from` (a reversed class arrow ranks its written left-hand name first).
    /// Ranking only: routes, arrowheads and labels keep `from -> to`.
    pub to_ranks_first: bool,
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
/// Vertical spacing between unlabeled tracks in one gap; stays above the 6-unit parallel-gap rule.
const TRACK: f64 = 8.0;
/// Horizontal spacing between exterior lanes.
const LANE: f64 = 14.0;
/// Horizontal gap between neighboring nodes in one row.
pub(super) const COLUMN_GAP: f64 = 40.0;
/// Terminal corridor: exactly one 14-unit diamond deep, so the first track starts where a
/// diamond ends. Also the top and bottom margin of every gap, so rank gaps are 2 x 14 + track.
pub(super) const CORRIDOR: f64 = 14.0;
/// Endpoint labels start beyond this distance from a row so they never cover
/// 14-unit diamonds or 9-unit arrowheads in the terminal corridor.
pub(super) const DECORATION_DEPTH: f64 = 16.0;
/// Minimum height of a gap between two rows: one corridor, one track and one corridor.
const MIN_ROW_GAP: f64 = 36.0;
/// Clearance between labels and the nodes or tracks they follow.
pub(super) const CLEAR: f64 = 4.0;
/// Length of the final stub into a Cardinal side midpoint; holds a 9-unit arrowhead and
/// stays inside the 14-unit terminal corridor.
const STUB: f64 = 14.0;
/// Nodes narrower than this attach all routes at their side midpoints.
const MIN_PORTED_WIDTH: f64 = 36.0;
/// Distance kept between a shared port and the corners of the nodes it joins.
const PORT_MARGIN: f64 = 12.0;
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
/// Route of an edge with a group end. Group borders lie in gaps, so every group end has a
/// fixed gap and every node end exits toward it.
#[derive(Clone, Copy)]
enum BorderRoute {
    /// One track, or two tracks joined by a local column or an exterior lane. The label
    /// follows the second track when the route leaves a node straight to it.
    Tracks {
        first: usize,
        second: Option<usize>,
        label_second: bool,
    },
    /// From a descendant to the inside of an ancestor's bottom border: straight down, or
    /// from the descendant's gap track through the ancestor's left padding when the
    /// descendant's column is blocked. Without a track the label is stacked inside the
    /// border.
    Inner {
        first: Option<usize>,
        center: Option<f64>,
    },
}
struct BorderEdge {
    ends: [End; 2],
    route: BorderRoute,
}
/// One horizontal route segment allocated to a gap before placement.
#[derive(Clone, Copy)]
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
    /// Distance from the gap top to the bottom of the group header levels, which lie
    /// above the tracks so that no route between a track and the lower row crosses them.
    head_base: f64,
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
#[cfg(test)]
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
/// Lays out in the requested rank direction. `LeftToRight` lays out in the transposed space
/// (node, label and origin coordinates swapped) and maps nodes, routes and label rectangles
/// back. Routes and clearances are preserved by the swap, and text keeps the orientation it
/// was measured in because only the geometry is transposed.
pub(crate) fn layout_geometry_directed(
    sizes: &[(f64, f64)],
    edges: &[GraphEdgeSpec],
    policies: &[AttachmentPolicy],
    direction: GraphDirection,
    origin: Point,
    limits: &Limits,
) -> Result<GraphGeometry, Diagnostic> {
    if direction == GraphDirection::TopToBottom {
        return layout_geometry_with_attachments(sizes, edges, policies, origin, limits);
    }
    let swap = |(w, h): (f64, f64)| (h, w);
    let transposed_sizes: Vec<(f64, f64)> = sizes.iter().copied().map(swap).collect();
    let transposed_edges: Vec<GraphEdgeSpec> = edges
        .iter()
        .map(|e| GraphEdgeSpec {
            from: e.from,
            to: e.to,
            label_size: e.label_size.map(swap),
            from_label_size: e.from_label_size.map(swap),
            to_label_size: e.to_label_size.map(swap),
            to_ranks_first: e.to_ranks_first,
        })
        .collect();
    let flat = layout_geometry_with_attachments(
        &transposed_sizes,
        &transposed_edges,
        policies,
        pt(origin.y, origin.x),
        limits,
    )?;
    let flip_point = |p: Point| pt(p.y, p.x);
    let flip_rect = |b: Bounds| Bounds {
        x: b.y,
        y: b.x,
        width: b.height,
        height: b.width,
    };
    Ok(GraphGeometry {
        nodes: flat.nodes.into_iter().map(flip_rect).collect(),
        edges: flat
            .edges
            .into_iter()
            .map(|e| EdgeGeometry {
                points: e.points.into_iter().map(flip_point).collect(),
                label: e.label.map(flip_rect),
                from_label: e.from_label.map(flip_rect),
                to_label: e.to_label.map(flip_rect),
            })
            .collect(),
    })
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
            head_base: 0.0,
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
    let mut borders: Vec<Option<BorderEdge>> = Vec::new();
    // Per edge: the gap, group and corridor offset of a track in a group's top corridor.
    let mut corridors: Vec<Option<(usize, usize, f64)>> = vec![None; edges.len()];
    if let Some(plan) = plan.as_deref() {
        borders = edges
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let ends = plan.resolve(i, (e.from, e.to), &row_of)?;
                // Placeholder route; classified below.
                let route = BorderRoute::Inner {
                    first: None,
                    center: None,
                };
                Some(BorderEdge { ends, route })
            })
            .collect();
    }
    for (index, e) in edges.iter().enumerate() {
        if let Some(border) = borders.get_mut(index).and_then(Option::as_mut) {
            let plan = plan.as_deref_mut().expect("group ends come with a plan");
            let fixed = border.ends.map(|end| match end {
                End::Node(_) => None,
                End::Top(k) => Some(plan.span(k).0),
                End::Bottom(k) | End::Inner(k) => Some(plan.span(k).1 + 1),
            });
            // A node end exits toward the group end's gap.
            let exit = |slot: usize| match border.ends[slot] {
                End::Node(id) => {
                    let toward = fixed[1 - slot].expect("one end is a group");
                    if toward > row_of[id] {
                        (row_of[id] + 1, Side::Bottom)
                    } else {
                        (row_of[id], Side::Top)
                    }
                }
                _ => (fixed[slot].expect("group end"), Side::Bottom),
            };
            let ((gx, from_side), (gy, to_side)) = (exit(0), exit(1));
            // The track that turns into a top border lies in that group's top corridor, above
            // its header level, so the final descent crosses no header.
            let top = border.ends.iter().find_map(|end| match end {
                End::Top(k) => Some(*k),
                _ => None,
            });
            let mut track = |gap: usize, labelled: bool| match top {
                Some(k) if plan.span(k).0 == gap => {
                    let label = e.label_size.filter(|_| labelled);
                    let height = label.map_or(TRACK, |(_, h)| (h + 2.0 * CLEAR).max(TRACK));
                    corridors[index] = Some((gap, k, plan.reserve_track(k, height)));
                }
                _ => gaps[gap].tracks.push(Track {
                    edge: index,
                    labelled,
                    offset: 0.0,
                }),
            };
            let inner = border.ends.iter().position(|e| matches!(e, End::Inner(_)));
            border.route = if let Some(slot) = inner {
                // The descendant's gap is above or equal to the ancestor's bottom gap.
                let own = if slot == 0 { gy } else { gx };
                let first = (own != fixed[slot].expect("group end")).then_some(own);
                if let Some(first) = first {
                    track(first, true);
                }
                BorderRoute::Inner {
                    first,
                    center: None,
                }
            } else if gx == gy {
                track(gx, true);
                BorderRoute::Tracks {
                    first: gx,
                    second: None,
                    label_second: false,
                }
            } else {
                let label_second = matches!(border.ends[0], End::Node(_))
                    && !matches!(border.ends[1], End::Node(_));
                track(gx, !label_second);
                track(gy, label_second);
                BorderRoute::Tracks {
                    first: gx,
                    second: Some(gy),
                    label_second,
                }
            };
            let mut offsets = [0.0; 2];
            for (slot, (side, size)) in [(from_side, e.from_label_size), (to_side, e.to_label_size)]
                .into_iter()
                .enumerate()
            {
                let height = size.map(|(_, h)| h);
                offsets[slot] = match border.ends[slot] {
                    End::Node(node) => {
                        let Some(h) = height else { continue };
                        let gap = match side {
                            Side::Top => &mut gaps[row_of[node]].bottom_stack,
                            _ => &mut gaps[row_of[node] + 1].top_stack,
                        };
                        let offset = DECORATION_DEPTH + *gap;
                        *gap += h + CLEAR;
                        offset
                    }
                    End::Top(k) => plan.reserve_end(k, Region::Top, height),
                    End::Bottom(k) => plan.reserve_end(k, Region::Below, height),
                    End::Inner(k) => plan.reserve_end(k, Region::Above, height),
                };
            }
            if let (
                Some(slot),
                BorderRoute::Inner {
                    first: None,
                    center,
                },
            ) = (inner, &mut border.route)
                && let (End::Inner(k), Some((_, h))) = (border.ends[slot], e.label_size)
            {
                *center = Some(plan.reserve_end(k, Region::Above, Some(h)));
            }
            label_offsets.push(offsets);
            shapes.push(Shape::Adjacent);
            sides.push((from_side, to_side));
            edge_gaps.push((gx, None));
            self_index.push(0);
            continue;
        }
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
        order_skip_tracks(&mut gap.tracks, edges, &shapes, &row_of, &position);
        let mut offset = gap.top_margin + borders + headers;
        gap.head_base = offset;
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
            gap.head_base = below + headers;
            below + above
        } else {
            (offset + gap.bottom_margin).max(MIN_ROW_GAP)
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
    let frames: Vec<GapFrame> = gaps
        .iter()
        .map(|gap| GapFrame {
            y: gap.y,
            top_margin: gap.top_margin,
            head_base: gap.head_base,
        })
        .collect();
    // Unshifted group rectangles: vertical positions are final, and headers are obstacles
    // for local columns.
    let placed_groups = plan
        .as_deref()
        .map_or_else(Vec::new, |plan| plan.geometry(&frames, 0.0));
    let corridor_y: Vec<Option<(usize, f64)>> = corridors
        .iter()
        .map(|c| {
            c.map(|(gap, k, offset)| {
                let plan = plan.as_deref().expect("corridor tracks come with a plan");
                (gap, plan.corridor_y(k, offset, &frames))
            })
        })
        .collect();
    let track_y =
        |g: usize, edge: usize, labelled: bool| track_y_at(&gaps, &corridor_y, g, edge, labelled);
    // Whether a vertical column of this envelope between two heights crosses a header.
    let header_blocked = |(x, width): (f64, f64), y0: f64, y1: f64| {
        placed_groups.iter().any(|g| {
            let h = g.header;
            x < h.x + h.width + CLEAR
                && h.x < x + width + CLEAR
                && y0.min(y1) < h.y + h.height + CLEAR
                && h.y - CLEAR < y0.max(y1)
        })
    };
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
        // The local column runs from the first track to the target.
        let end_y = if row_of[e.to] > row_of[e.from] {
            target.y
        } else {
            target.y + target.height
        };
        let t1 = track_y(edge_gaps[index].0, index, true);
        let blocked = blocked || header_blocked((target.x, target.width), t1, end_y);
        if blocked {
            let left = position[e.from] + position[e.to] <= 1.0;
            let (first, second) = edge_gaps[index];
            let interval = LaneInterval {
                start_gap: first,
                end_gap: second.expect("skip routes reserve two gaps"),
                edge: index,
            };
            // Interleaving routes on one side cross at least once; take the other side when
            // only the preferred side holds such a route. Earlier routes keep their side.
            let preferred = usize::from(!left);
            let conflicts = |side: usize| {
                sides_intervals[side]
                    .iter()
                    .any(|other| interleaved(other, &interval))
            };
            let side = if conflicts(preferred) && !conflicts(1 - preferred) {
                1 - preferred
            } else {
                preferred
            };
            sides_intervals[side].push(interval);
        }
    }
    // Group-end routes cross rows through a local column only where it reaches the end
    // from outside its border; inner routes drop straight when the descendant's column is
    // clear, otherwise they use the ancestor's left padding.
    let mut direct = vec![false; edges.len()];
    if let Some(plan) = plan.as_deref() {
        let column_blocked = |between: &[Vec<usize>], (x, width): (f64, f64)| {
            between.iter().flatten().any(|id| {
                let b = bounds[*id];
                b.x < x + width + CLEAR && x < b.x + b.width + reserve(*id) + CLEAR
            })
        };
        let envelope = |end: End| match end {
            End::Node(id) => (bounds[id].x, bounds[id].width),
            End::Top(k) | End::Bottom(k) | End::Inner(k) => plan.band(k),
        };
        let middle = |end: End| {
            let (x, width) = envelope(end);
            x + width / 2.0
        };
        let end_y = |end: End, side: Side| match end {
            End::Node(id) if side == Side::Top => bounds[id].y,
            End::Node(id) => bounds[id].y + bounds[id].height,
            End::Top(k) => placed_groups[k].bounds.y,
            End::Bottom(k) | End::Inner(k) => {
                placed_groups[k].bounds.y + placed_groups[k].bounds.height
            }
        };
        for (index, border) in borders.iter().enumerate() {
            let Some(border) = border else { continue };
            match border.route {
                BorderRoute::Tracks {
                    first,
                    second: Some(second),
                    label_second,
                } => {
                    let between = &rows[first.min(second)..first.max(second)];
                    let (from_side, to_side) = sides[index];
                    // The column leaves a node straight to the second track, or reaches the
                    // to end from the first track.
                    let column = match border.ends {
                        [from, _] if label_second => Some((
                            envelope(from),
                            end_y(from, from_side),
                            track_y(second, index, true),
                        )),
                        [_, to @ (End::Node(_) | End::Top(_))] => Some((
                            envelope(to),
                            track_y(first, index, true),
                            end_y(to, to_side),
                        )),
                        [_, to @ End::Bottom(_)] if first > second => Some((
                            envelope(to),
                            track_y(first, index, true),
                            end_y(to, to_side),
                        )),
                        _ => None,
                    };
                    if column.is_none_or(|(c, y0, y1)| {
                        column_blocked(between, c) || header_blocked(c, y0, y1)
                    }) {
                        let mid = (middle(border.ends[0]) + middle(border.ends[1])) / 2.0;
                        let left = mid <= left_start + max_width / 2.0;
                        sides_intervals[usize::from(!left)].push(LaneInterval {
                            start_gap: first,
                            end_gap: second,
                            edge: index,
                        });
                    }
                }
                BorderRoute::Inner { first, .. } => {
                    let slot = usize::from(matches!(border.ends[0], End::Inner(_)));
                    let (End::Inner(k), own) = (border.ends[1 - slot], border.ends[slot]) else {
                        unreachable!("inner routes have one inner end");
                    };
                    let side = if slot == 0 {
                        sides[index].0
                    } else {
                        sides[index].1
                    };
                    direct[index] = first.is_none_or(|first| {
                        let between = &rows[first..plan.span(k).1 + 1];
                        let (y0, y1) = (end_y(own, side), end_y(End::Inner(k), Side::Bottom));
                        !column_blocked(between, envelope(own))
                            && !header_blocked(envelope(own), y0, y1)
                    });
                }
                BorderRoute::Tracks { .. } => {}
            }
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
    let group_geometry = plan
        .as_deref()
        .map_or_else(Vec::new, |plan| plan.geometry(&frames, shift));
    let lane_x = |(left, k): (bool, usize)| {
        if left {
            origin.x + LANE * (left_lanes - k) as f64 - LANE / 2.0
        } else {
            left_start + max_width + 20.0 + LANE * k as f64
        }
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
    // Group border ports: top and outside-bottom slots, and inner padding columns.
    let mut border_slots: Vec<Vec<(f64, usize, bool)>> = vec![Vec::new(); 2 * group_geometry.len()];
    let mut padding: Vec<Vec<(usize, bool)>> = vec![Vec::new(); group_geometry.len()];
    let group_center = |k: usize| group_geometry[k].bounds.x + group_geometry[k].bounds.width / 2.0;
    for (index, border) in borders.iter().enumerate() {
        let Some(border) = border else { continue };
        let inner = match border.ends {
            [End::Inner(k), _] | [_, End::Inner(k)] => Some(k),
            _ => None,
        };
        let toward = |own: End, other: End| match (lanes[index], inner) {
            (Some(lane), _) => lane_x(lane),
            (None, Some(k)) if !direct[index] => group_geometry[k].bounds.x,
            (None, Some(_)) => match own {
                End::Node(id) => center(id),
                End::Top(k) | End::Bottom(k) | End::Inner(k) => group_center(k),
            },
            (None, None) => match other {
                End::Node(id) => center(id),
                End::Top(k) | End::Bottom(k) | End::Inner(k) => group_center(k),
            },
        };
        for (is_from, side, own, other) in [
            (true, sides[index].0, border.ends[0], border.ends[1]),
            (false, sides[index].1, border.ends[1], border.ends[0]),
        ] {
            let entry = (toward(own, other), index, is_from);
            match own {
                End::Node(id) => {
                    attachments[2 * id + usize::from(side != Side::Top)].push(entry);
                }
                End::Top(k) => border_slots[2 * k].push(entry),
                End::Bottom(k) => border_slots[2 * k + 1].push(entry),
                End::Inner(k) if !direct[index] => padding[k].push((index, is_from)),
                End::Inner(_) => {}
            }
        }
    }
    for (index, e) in edges.iter().enumerate() {
        if borders.get(index).is_some_and(Option::is_some) {
            continue;
        }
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
    // Straight routes (L1): an adjacent or local skip route whose two nodes overlap horizontally
    // takes one shared port inside both x ranges, so it needs no bend. Only ends with a single
    // attachment qualify, so no other route's port moves.
    let attached_slot = |id: usize, side: Side| match side {
        Side::Top => Some(2 * id),
        Side::Bottom => Some(2 * id + 1),
        Side::Right => None,
    };
    for (index, e) in edges.iter().enumerate() {
        let plain = matches!(
            (shapes[index], lanes[index]),
            (Shape::Adjacent | Shape::Skip, None)
        );
        if !plain || borders.get(index).is_some_and(Option::is_some) || corridor_y[index].is_some()
        {
            continue;
        }
        let (from_side, to_side) = sides[index];
        let (Some(from_slot), Some(to_slot)) = (
            attached_slot(e.from, from_side),
            attached_slot(e.to, to_side),
        ) else {
            continue;
        };
        let single = attachments[from_slot].len() == 1 && attachments[to_slot].len() == 1;
        let ported = [e.from, e.to].iter().all(|&id| {
            policies[id] != AttachmentPolicy::Cardinal && bounds[id].width >= MIN_PORTED_WIDTH
        });
        if !single || !ported {
            continue;
        }
        let (a, b) = (bounds[e.from], bounds[e.to]);
        let lo = a.x.max(b.x) + PORT_MARGIN;
        let hi = (a.x + a.width).min(b.x + b.width) - PORT_MARGIN;
        if lo > hi {
            continue;
        }
        let (px, qx) = ports[index];
        let x = ((px + qx) / 2.0).clamp(lo, hi);
        ports[index] = (x, x);
    }
    let mut set_port = |index: usize, is_from: bool, x: f64| {
        if is_from {
            ports[index].0 = x;
        } else {
            ports[index].1 = x;
        }
    };
    for (slot, list) in border_slots.iter_mut().enumerate() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(b.2.cmp(&a.2)));
        let b = group_geometry[slot / 2].bounds;
        let count = list.len();
        for (k, (_, index, is_from)) in list.iter().enumerate() {
            set_port(
                *index,
                *is_from,
                b.x + b.width * (k + 1) as f64 / (count + 1) as f64,
            );
        }
    }
    for (k, list) in padding.iter().enumerate() {
        let b = group_geometry[k].bounds;
        let count = list.len();
        for (j, (index, is_from)) in list.iter().enumerate() {
            set_port(
                *index,
                *is_from,
                b.x + GROUP_PAD * (j + 1) as f64 / (count + 1) as f64,
            );
        }
    }
    // A straight inner route shares the descendant's port.
    for (index, border) in borders.iter().enumerate() {
        match border.as_ref().map(|b| b.ends) {
            Some([End::Inner(_), _]) if direct[index] => ports[index].0 = ports[index].1,
            Some([_, End::Inner(_)]) if direct[index] => ports[index].1 = ports[index].0,
            _ => {}
        }
    }
    let side_y = |id: usize, side: Side| match side {
        Side::Top => bounds[id].y,
        _ => bounds[id].y + bounds[id].height,
    };
    // Gaps with skip routes outside group borders take the order of their plain tracks (skip,
    // adjacent, same-row and self-loop routes without corridors) with the fewest overlaps, then
    // crossings.
    let track_paths: Vec<Option<TrackPath>> = edges
        .iter()
        .enumerate()
        .map(|(index, e)| {
            let (first, second) = edge_gaps[index];
            let plain = matches!(
                shapes[index],
                Shape::Skip | Shape::Adjacent | Shape::SameRow | Shape::SelfLoop
            );
            if !plain || borders.get(index).is_some_and(Option::is_some) {
                return None;
            }
            if corridor_y[index].is_some() {
                return None;
            }
            let (from_side, to_side) = sides[index];
            let (px, qx) = ports[index];
            if shapes[index] == Shape::SelfLoop {
                // Same points as the emitted loop: exit on the right side, column, track, drop.
                let (exit_y, column) = loop_geometry(index);
                let right = bounds[e.from].x + bounds[e.from].width;
                return Some(TrackPath {
                    first,
                    second,
                    start: (column, exit_y),
                    end: (qx, side_y(e.to, to_side)),
                    lane: None,
                    exit: Some((right, exit_y)),
                });
            }
            Some(TrackPath {
                first,
                second,
                start: (px, side_y(e.from, from_side)),
                end: (qx, side_y(e.to, to_side)),
                lane: lanes[index].map(lane_x),
                exit: None,
            })
        })
        .collect();
    refine_skip_tracks(&mut gaps, edges, &track_paths);
    let track_y =
        |g: usize, edge: usize, labelled: bool| track_y_at(&gaps, &corridor_y, g, edge, labelled);
    let mut result = Vec::with_capacity(edges.len());
    for (index, e) in edges.iter().enumerate() {
        let (from_side, to_side) = sides[index];
        let (px, qx) = ports[index];
        let (first, second) = edge_gaps[index];
        let border = borders.get(index).and_then(Option::as_ref);
        if let Some(border) = border {
            result.push(border_geometry(BorderInputs {
                index,
                e,
                border,
                ports: (px, qx),
                sides: (from_side, to_side),
                lane: lanes[index].map(lane_x),
                direct: direct[index],
                offsets: label_offsets[index],
                groups: &group_geometry,
                bounds: &bounds,
                policies,
                gaps: &gaps,
                row_of: &row_of,
                track_y: &track_y,
            }));
            continue;
        }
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
            edge_label_rect(left, t1 + CLEAR, (width, height))
        });
        let end_label = |size: Option<(f64, f64)>, side: Side, node: usize, x: f64, slot: usize| {
            size.map(|(width, height)| {
                let offset = label_offsets[index][slot];
                let y = match side {
                    Side::Top => gaps[row_of[node]].y + gaps[row_of[node]].height - offset - height,
                    Side::Bottom | Side::Right => gaps[row_of[node] + 1].y + offset,
                };
                if side == Side::Right {
                    Bounds {
                        x: bounds[node].x + bounds[node].width + CLEAR,
                        y,
                        width,
                        height,
                    }
                } else {
                    endpoint_label_rect(x, y, (width, height))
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
    let group_bounds: Vec<Bounds> = group_geometry.iter().map(|g| g.bounds).collect();
    graph_label_clear::clear_edge_labels(&mut result, &bounds, &group_bounds);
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
/// Placed state needed to build one group-end route.
struct BorderInputs<'a> {
    index: usize,
    e: &'a GraphEdgeSpec,
    border: &'a BorderEdge,
    ports: (f64, f64),
    sides: (Side, Side),
    lane: Option<f64>,
    direct: bool,
    offsets: [f64; 2],
    groups: &'a [GroupGeometry],
    bounds: &'a [Bounds],
    policies: &'a [AttachmentPolicy],
    gaps: &'a [Gap],
    row_of: &'a [usize],
    track_y: &'a dyn Fn(usize, usize, bool) -> f64,
}
/// Route and labels of an edge with a group end. Border ends are terminal points like
/// node sides; node ends use the node attachment rules.
fn border_geometry(input: BorderInputs<'_>) -> EdgeGeometry {
    let BorderInputs {
        index,
        e,
        border,
        ports: (px, qx),
        sides,
        lane,
        direct,
        offsets,
        groups,
        bounds,
        policies,
        gaps,
        row_of,
        track_y,
    } = input;
    let side_y = |id: usize, side: Side| match side {
        Side::Top => bounds[id].y,
        _ => bounds[id].y + bounds[id].height,
    };
    let bottom = |k: usize| groups[k].bounds.y + groups[k].bounds.height;
    let point = |end: End, side: Side, x: f64| match end {
        End::Node(id) => pt(x, side_y(id, side)),
        End::Top(k) => pt(x, groups[k].bounds.y),
        End::Bottom(k) | End::Inner(k) => pt(x, bottom(k)),
    };
    let [from, to] = border.ends;
    let start = point(from, sides.0, px);
    let end = point(to, sides.1, qx);
    let mut label_track = None;
    let mut points = match border.route {
        BorderRoute::Tracks {
            first,
            second,
            label_second,
        } => match second {
            None => {
                let t1 = track_y(first, index, true);
                label_track = Some((t1, px.min(qx)));
                vec![start, pt(px, t1), pt(qx, t1), end]
            }
            Some(second) => {
                let t1 = track_y(first, index, !label_second);
                let t2 = track_y(second, index, label_second);
                label_track = Some(match (label_second, lane) {
                    (true, l) => (t2, qx.min(l.unwrap_or(px))),
                    (false, l) => (t1, px.min(l.unwrap_or(qx))),
                });
                match lane {
                    Some(lx) => vec![start, pt(px, t1), pt(lx, t1), pt(lx, t2), pt(qx, t2), end],
                    None if label_second => vec![start, pt(px, t2), pt(qx, t2), end],
                    None => vec![start, pt(px, t1), pt(qx, t1), end],
                }
            }
        },
        BorderRoute::Inner { first, .. } => match first {
            Some(first) => {
                let t1 = track_y(first, index, true);
                label_track = Some((t1, px.min(qx)));
                if direct {
                    vec![start, end]
                } else {
                    vec![start, pt(px, t1), pt(qx, t1), end]
                }
            }
            None => vec![start, end],
        },
    };
    // Cardinal node ends share the side midpoint only on a short final stub.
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
    if let End::Node(id) = from
        && policies[id] == AttachmentPolicy::Cardinal
    {
        points.splice(0..1, stub(id, sides.0, px));
    }
    if let End::Node(id) = to
        && policies[id] == AttachmentPolicy::Cardinal
    {
        let mut tail = stub(id, sides.1, qx);
        tail.reverse();
        let last = points.len() - 1;
        points.splice(last.., tail);
    }
    simplify(&mut points);
    let label = e
        .label_size
        .map(|(width, height)| match (label_track, border.route) {
            (Some((t, left)), _) => edge_label_rect(left, t + CLEAR, (width, height)),
            (None, BorderRoute::Inner { center, .. }) => {
                let k = match border.ends {
                    [End::Inner(k), _] | [_, End::Inner(k)] => k,
                    _ => unreachable!("inner routes have one inner end"),
                };
                let offset = center.expect("inner label reserved");
                edge_label_rect(px, bottom(k) - offset - height, (width, height))
            }
            (None, BorderRoute::Tracks { .. }) => unreachable!("track routes have a track"),
        });
    let end_label = |size: Option<(f64, f64)>, end: End, side: Side, x: f64, slot: usize| {
        size.map(|(width, height)| {
            let offset = offsets[slot];
            let y = match end {
                End::Node(node) => match side {
                    Side::Top => gaps[row_of[node]].y + gaps[row_of[node]].height - offset - height,
                    _ => gaps[row_of[node] + 1].y + offset,
                },
                End::Top(k) => groups[k].bounds.y - offset - height,
                End::Bottom(k) => bottom(k) + offset,
                End::Inner(k) => bottom(k) - offset - height,
            };
            endpoint_label_rect(x, y, (width, height))
        })
    };
    EdgeGeometry {
        points,
        label,
        from_label: end_label(e.from_label_size, from, sides.0, px, 0),
        to_label: end_label(e.to_label_size, to, sides.1, qx, 1),
    }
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
    use super::super::graph_label_clear::{BESIDE_OWNER_GAP, target_label_owner};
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
                    to_ranks_first: false,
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
                let owner = target_label_owner(&g.edges, &g.nodes, l);
                for (k, b) in g.nodes.iter().enumerate() {
                    let corner = pt(l.x + l.width, l.y + l.height);
                    let gap = if owner == Some(k) {
                        BESIDE_OWNER_GAP
                    } else {
                        4.0
                    };
                    assert!(
                        !interior_hit(b, pt(l.x, l.y), corner, gap - 0.01),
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
/// Vertical position of the track that `edge` holds in gap `g`, or of the corridor reserved for it.
fn track_y_at(
    gaps: &[Gap],
    corridor_y: &[Option<(usize, f64)>],
    g: usize,
    edge: usize,
    labelled: bool,
) -> f64 {
    if let Some((gap, y)) = corridor_y[edge]
        && gap == g
    {
        return y;
    }
    let gap = &gaps[g];
    let track = gap
        .tracks
        .iter()
        .find(|t| t.edge == edge && t.labelled == labelled)
        .expect("track reserved for every route segment");
    gap.y + track.offset
}

/// Assigns the track offsets of one gap in track order, below its head reserve.
fn place_gap_tracks(gap: &mut Gap, edges: &[GraphEdgeSpec]) {
    let mut offset = gap.head_base;
    for track in &mut gap.tracks {
        track.offset = offset;
        let label = edges[track.edge].label_size.filter(|_| track.labelled);
        offset += label.map_or(TRACK, |(_, h)| (h + 2.0 * CLEAR).max(TRACK));
    }
}

/// Upper bound on segment-pair evaluations of one track-order search over all gaps. A gap whose
/// search would exceed the remaining budget keeps its order, so large graphs stay bounded.
const TRACK_SEARCH_BUDGET: usize = 4_000_000;

/// Reorders the tracks of each gap that holds a rank-skipping track to the order with the fewest
/// collinear overlaps, then the fewest parallel near-overlaps, then the fewest crossings, between
/// the modelled routes. A gap without a rank-skipping track is searched only when its current
/// order has a parallel near-overlap (spacing value above zero). Every modelled track of the gap
/// is permuted when there are at most `MAX_MIXED_TRACKS`; otherwise only its skip tracks are, when
/// there are at most `MAX_TRACKS` of those. Gaps are visited in index order and the work is
/// bounded by `TRACK_SEARCH_BUDGET`, so the result is deterministic. Track heights and gap heights
/// are unchanged by a reorder.
fn refine_skip_tracks(gaps: &mut [Gap], edges: &[GraphEdgeSpec], paths: &[Option<TrackPath>]) {
    let routes: Vec<(usize, TrackPath)> = paths
        .iter()
        .enumerate()
        .filter_map(|(edge, path)| path.map(|p| (edge, p)))
        .collect();
    let mut route_of = vec![None; paths.len()];
    for (r, (edge, _)) in routes.iter().enumerate() {
        route_of[*edge] = Some(r);
    }
    // Track y per edge: `[labelled, unlabelled]`, refreshed for a gap after each placement.
    let mut ys = vec![[0.0f64; 2]; paths.len()];
    let refresh = |ys: &mut [[f64; 2]], gap: &Gap| {
        for t in &gap.tracks {
            ys[t.edge][usize::from(!t.labelled)] = gap.y + t.offset;
        }
    };
    for gap in gaps.iter() {
        refresh(&mut ys, gap);
    }
    let line = |ys: &[[f64; 2]], (edge, p): &(usize, TrackPath)| {
        let [y1, y2] = ys[*edge];
        p.polyline(y1, if p.second.is_some() { y2 } else { y1 })
    };
    // Boxes that contain the route for every order of every gap's tracks.
    let span = |g: usize| (gaps[g].y, gaps[g].y + gaps[g].height);
    let boxes: Vec<(f64, f64, f64, f64)> = routes
        .iter()
        .map(|(_, p)| {
            let exit = p.exit.unwrap_or(p.start);
            let xs = [p.start.0, p.end.0, p.lane.unwrap_or(p.start.0), exit.0];
            let (a, b) = span(p.first);
            let (c, d) = p.second.map_or((a, b), span);
            let ys = [p.start.1, p.end.1, a, b, c, d, exit.1];
            (
                xs.iter().copied().fold(f64::INFINITY, f64::min),
                ys.iter().copied().fold(f64::INFINITY, f64::min),
                xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            )
        })
        .collect();
    let meets = |a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)| {
        a.0 <= b.2 && b.0 <= a.2 && a.1 <= b.3 && b.1 <= a.3
    };
    let mut budget = TRACK_SEARCH_BUDGET;
    for g in 0..gaps.len() {
        let original = gaps[g].tracks.clone();
        let modelled = |skip_only: bool| -> Vec<usize> {
            (0..original.len())
                .filter(|&t| {
                    paths[original[t].edge].is_some_and(|p| !skip_only || p.second.is_some())
                })
                .collect()
        };
        let (all, skips) = (modelled(false), modelled(true));
        let slots = if all.len() <= MAX_MIXED_TRACKS {
            all
        } else {
            skips.clone()
        };
        if !(2..=MAX_TRACKS).contains(&slots.len()) {
            continue;
        }
        // Routes with a track in this gap move only vertically inside it; a fixed route matters
        // only when its box meets a moving route's box.
        let mut moving: Vec<usize> = original.iter().filter_map(|t| route_of[t.edge]).collect();
        moving.sort_unstable();
        moving.dedup();
        let fixed: Vec<usize> = (0..routes.len())
            .filter(|r| moving.binary_search(r).is_err())
            .filter(|&r| moving.iter().any(|&m| meets(boxes[m], boxes[r])))
            .collect();
        // Only segments with an end on a track of this gap change with the order. The other
        // segments are fixed; those outside the box the varying segments can reach never meet
        // them.
        let (gap_top, gap_bottom) = (gaps[g].y, gaps[g].y + gaps[g].height);
        let mut varying = 0usize;
        let mut reach = (f64::INFINITY, gap_top, f64::NEG_INFINITY, gap_bottom);
        let mut fixed_segments = Vec::new();
        for &r in &moving {
            let p = routes[r].1;
            for (k, seg) in segments(&line(&ys, &routes[r]), r).enumerate() {
                if p.varies(g, k) {
                    let b = seg.bounds();
                    reach = (
                        reach.0.min(b.0),
                        reach.1.min(b.1),
                        reach.2.max(b.2),
                        reach.3.max(b.3),
                    );
                    varying += 1;
                } else {
                    fixed_segments.push(seg);
                }
            }
        }
        for &r in &fixed {
            fixed_segments.extend(segments(&line(&ys, &routes[r]), r));
        }
        fixed_segments.retain(|seg| meets(seg.bounds(), reach));
        if skips.is_empty() {
            // Without a rank-skipping route the gap is searched only when its current order
            // holds a parallel near-overlap between varying segments and their neighbours.
            let mut current = Vec::with_capacity(varying);
            for &r in &moving {
                let p = routes[r].1;
                current.extend(
                    segments(&line(&ys, &routes[r]), r)
                        .enumerate()
                        .filter(|(k, _)| p.varies(g, *k))
                        .map(|(_, seg)| seg),
                );
            }
            if varying_cost(&current, &fixed_segments, None).1 == 0 {
                continue;
            }
        }
        let orders: usize = (1..=slots.len()).product();
        let work = orders.saturating_mul(varying * (varying + fixed_segments.len()));
        if work > budget {
            continue;
        }
        budget -= work;
        let arrange = |perm: &[usize]| {
            let mut tracks = original.clone();
            for (k, &slot) in slots.iter().enumerate() {
                tracks[slot] = original[slots[perm[k]]];
            }
            tracks
        };
        let mut current = Vec::with_capacity(varying);
        let mut cost = |gaps: &mut [Gap], ys: &mut [[f64; 2]], perm: &[usize], bound| {
            gaps[g].tracks = arrange(perm);
            place_gap_tracks(&mut gaps[g], edges);
            refresh(ys, &gaps[g]);
            current.clear();
            for &r in &moving {
                let p = routes[r].1;
                current.extend(
                    segments(&line(ys, &routes[r]), r)
                        .enumerate()
                        .filter(|(k, _)| p.varies(g, *k))
                        .map(|(_, seg)| seg),
                );
            }
            varying_cost(&current, &fixed_segments, bound)
        };
        let order = best_order(slots.len(), |perm, bound| cost(gaps, &mut ys, perm, bound));
        gaps[g].tracks = arrange(&order);
        place_gap_tracks(&mut gaps[g], edges);
        refresh(&mut ys, &gaps[g]);
    }
}

/// Orders the rank-skipping tracks of one gap by their endpoints, leaving other tracks in place.
///
/// Within a gap, a downward route with consistently ordered endpoints nests above the route whose
/// endpoints lie further right, so the track with the larger source (then target) position comes
/// first. An upward route is mirrored, so its order is reversed. Downward tracks precede upward
/// ones.
fn order_skip_tracks(
    tracks: &mut Vec<Track>,
    edges: &[GraphEdgeSpec],
    shapes: &[Shape],
    row_of: &[usize],
    position: &[f64],
) {
    let slots: Vec<usize> = (0..tracks.len())
        .filter(|&t| shapes[tracks[t].edge] == Shape::Skip)
        .collect();
    if slots.len() < 2 {
        return;
    }
    let key = |t: &Track| {
        let e = &edges[t.edge];
        let down = row_of[e.to] > row_of[e.from];
        let (p, q) = (position[e.from], position[e.to]);
        let (sign, group) = if down { (-1.0, 0) } else { (1.0, 1) };
        (group, sign * p, sign * q)
    };
    let mut pool: Vec<Option<Track>> = std::mem::take(tracks).into_iter().map(Some).collect();
    let mut picked = slots.clone();
    picked.sort_by(|&a, &b| {
        let ka = key(pool[a].as_ref().expect("track present"));
        let kb = key(pool[b].as_ref().expect("track present"));
        ka.0.cmp(&kb.0)
            .then(ka.1.total_cmp(&kb.1))
            .then(ka.2.total_cmp(&kb.2))
    });
    // Skip slots take the sorted tracks; every other slot keeps its track.
    let mut target: Vec<usize> = (0..pool.len()).collect();
    for (&slot, &source) in slots.iter().zip(&picked) {
        target[slot] = source;
    }
    *tracks = target
        .into_iter()
        .map(|i| pool[i].take().expect("each track is placed once"))
        .collect();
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
            to_ranks_first: false,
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
    fn aligned_ports_stay_inside_both_nodes() {
        // Shared ports of straight adjacent and skip routes must keep every route clear of the
        // nodes it does not join and attach inside both node envelopes.
        for seed in 1..=6 {
            let (sizes, specs) = test_support::stress_graph(seed, 40, 90);
            let g = layout_geometry(&sizes, &specs, pt(20.0, 20.0), &Limits::default()).unwrap();
            test_support::assert_core_guarantees(&g, &specs);
        }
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
