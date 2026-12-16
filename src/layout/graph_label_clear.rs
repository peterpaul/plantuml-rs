//! Label rectangles and the label obstacle test shared by edge placement and the clearance pass.
//!
//! The rectangle helpers fix the offsets of placed labels (6 units right of the route's left
//! vertical or port, the band top from `CLEAR`). [`label_hits`] uses the same closed-set rules
//! as the test metric (`tests/common/labels.rs`): a route of another edge touching the rectangle
//! is a hit, a segment of the label's own route entering its open interior is an own cross, and
//! a touching own border is not. Nodes count within `CLEAR`, labels count on touch or overlap.
#![allow(dead_code)]
use super::graph_core::{CLEAR, EdgeGeometry};
use crate::{Bounds, Point};

/// Horizontal offset of a label from its route's left vertical or its port.
pub(super) const LABEL_INSET: f64 = 6.0;
/// Tolerance for the open-interior midpoint test and for empty clip intervals.
const EPS: f64 = 1e-9;

/// Label rectangle hanging from a route's left vertical at `left`, with its top at `top`.
pub(super) fn edge_label_rect(left: f64, top: f64, (width, height): (f64, f64)) -> Bounds {
    endpoint_label_rect(left, top, (width, height))
}

/// Label rectangle beside a port (or a left vertical) at `x`, with its top at `y`.
pub(super) fn endpoint_label_rect(x: f64, y: f64, (width, height): (f64, f64)) -> Bounds {
    Bounds {
        x: x + LABEL_INSET,
        y,
        width,
        height,
    }
}

/// What a candidate label rectangle touches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hits {
    /// Routes of other edges that touch the rectangle (closed sets).
    pub other: usize,
    /// Whether a segment of the label's own route enters the open interior.
    pub own_cross: bool,
    /// Whether a node lies within `CLEAR` of the rectangle.
    pub node: bool,
    /// Whether another label touches or overlaps the rectangle.
    pub label: bool,
}

/// Liang-Barsky clip of segment `a`-`b` against the closed rectangle `r`: the parameter interval
/// `(t0, t1)` inside it, or `None` when the segment misses the rectangle.
fn clip(r: Bounds, a: Point, b: Point) -> Option<(f64, f64)> {
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, a.x - x0),
        (dx, x1 - a.x),
        (-dy, a.y - y0),
        (dy, y1 - a.y),
    ] {
        if p.abs() < EPS {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return None;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return None;
                }
                t1 = t1.min(t);
            }
        }
    }
    Some((t0, t1))
}

/// Whether segment `a`-`b` touches the closed rectangle (touching counts).
fn segment_touches(r: Bounds, a: Point, b: Point) -> bool {
    clip(r, a, b).is_some()
}

/// Whether segment `a`-`b` enters the open interior of `r`: the clipped part has positive length
/// and its midpoint lies strictly inside, so a segment on the border or at a corner does not.
fn segment_enters_interior(r: Bounds, a: Point, b: Point) -> bool {
    let Some((t0, t1)) = clip(r, a, b) else {
        return false;
    };
    if t1 - t0 <= EPS {
        return false;
    }
    let tm = (t0 + t1) / 2.0;
    let (mx, my) = (a.x + tm * (b.x - a.x), a.y + tm * (b.y - a.y));
    mx > r.x + EPS && mx < r.x + r.width - EPS && my > r.y + EPS && my < r.y + r.height - EPS
}

/// Tests the candidate rectangle `rect` of a label of edge `own` against the current placement.
/// `routes` are `(edge index, polyline)` pairs, `nodes` the node rectangles, `labels` the other
/// placed label rectangles.
pub(crate) fn label_hits(
    rect: Bounds,
    own: usize,
    routes: &[(usize, &[Point])],
    nodes: &[Bounds],
    labels: &[Bounds],
) -> Hits {
    let mut hits = Hits::default();
    for &(edge, points) in routes {
        for w in points.windows(2) {
            if edge == own {
                hits.own_cross |= segment_enters_interior(rect, w[0], w[1]);
            } else if segment_touches(rect, w[0], w[1]) {
                hits.other += 1;
                break;
            }
        }
    }
    hits.node = nodes.iter().any(|n| {
        rect.x < n.x + n.width + CLEAR
            && n.x < rect.x + rect.width + CLEAR
            && rect.y < n.y + n.height + CLEAR
            && n.y < rect.y + rect.height + CLEAR
    });
    hits.label = labels.iter().any(|l| {
        rect.x <= l.x + l.width
            && l.x <= rect.x + rect.width
            && rect.y <= l.y + l.height
            && l.y <= rect.y + rect.height
    });
    hits
}

/// Work budget of the placement pass, in obstacle checks (segments, nodes and labels visited per
/// label). Charged before each label is searched; labels after exhaustion keep their rectangles.
pub(super) const LABEL_CLEARANCE_BUDGET: usize = 1_000_000;
/// Clearance kept from other routes and other labels by a moved edge label.
const ROUTE_MARGIN: f64 = 2.0;

/// Moves edge labels along their own labelled run, off other routes, own crosses, nodes and
/// labels (see `docs/layout-quality.md`, Label clearance). Only label rectangles move, and only
/// in x (the band of the labelled run is kept), except S5 and S8 moves: an edge label beside a
/// vertical of its own route moves in y, and an endpoint label above its own terminal stays inside
/// the pre-pass vertical extent. Labels are visited in edge order; each one takes
/// the free x nearest its current x, ties to the smaller x. A move is kept only when it stays
/// inside the pre-pass extents, keeps the label overlapping its run, and keeps adjacency 0 when
/// the label touched its own route before. Returns the number of labels moved.
pub(super) fn clear_edge_labels(
    edges: &mut [EdgeGeometry],
    nodes: &[Bounds],
    groups: &[Bounds],
) -> usize {
    // Horizontal pre-pass extent: the canvas width is the largest right edge of the geometry, so a
    // moved label must stay within it. Vertical moves are clamped to the pre-pass vertical extent.
    let mut extent = Extent {
        min_x: f64::INFINITY,
        max_x: 0.0,
        min_y: f64::INFINITY,
        max_y: 0.0,
    };
    for b in nodes.iter().chain(groups) {
        extent.include_rect(*b);
    }
    for e in edges.iter() {
        for b in [e.label, e.from_label, e.to_label].into_iter().flatten() {
            extent.include_rect(b);
        }
        for p in &e.points {
            extent.include_point(*p);
        }
    }
    let (min_x, max_x) = (extent.min_x, extent.max_x);

    let mut budget = LABEL_CLEARANCE_BUDGET;
    let mut moved = 0;
    'edges: for i in 0..edges.len() {
        for slot in 0..3 {
            let Some(current) = slot_of(&edges[i], slot) else {
                continue;
            };
            if !charge(edges, nodes, &mut budget) {
                break 'edges;
            }

            let (routes, others) = obstacles(edges, (i, slot));
            if label_hits(current, i, &routes, nodes, &others).is_clear() {
                // S10: a clear target-end label that stands farther than the beside-terminal cap
                // from its node moves beside its terminal, when that position is clear too.
                let pulled = (slot == 2
                    && node_gap(current, nodes) > BESIDE_TERMINAL_ADJACENCY_LIMIT)
                    .then(|| {
                        beside_target_terminal(
                            current, i, &routes, nodes, &others, extent, &edges[i],
                        )
                    })
                    .flatten();
                if let Some(next) = pulled {
                    *slot_mut(&mut edges[i], slot) = Some(next);
                    moved += 1;
                }
                continue;
            }
            let touching = touches_own_route(current, &edges[i].points);
            let next = if slot == 0 {
                let search = Search {
                    current,
                    own: i,
                    touching,
                    edges,
                    nodes,
                    labels: &others,
                    min_x,
                    max_x,
                };
                nearest_free_x(&search)
            } else {
                mirror_endpoint(
                    current, i, &routes, nodes, &others, min_x, max_x, touching, &edges[i],
                )
                .or_else(|| {
                    beside_terminal(current, i, slot, &routes, nodes, &others, extent, &edges[i])
                })
            };
            if let Some(next) = next {
                *slot_mut(&mut edges[i], slot) = Some(next);
                moved += 1;
            }
        }
    }
    moved + beside_own_verticals(edges, nodes, extent, &mut budget)
}

/// Charges one label search to `budget`: the segments, nodes and labels it visits. Returns
/// `false` (and charges nothing) when the budget cannot cover the search.
fn charge(edges: &[EdgeGeometry], nodes: &[Bounds], budget: &mut usize) -> bool {
    let segments: usize = edges.iter().map(|e| e.points.len().saturating_sub(1)).sum();
    let label_count: usize = edges
        .iter()
        .map(|e| [e.label, e.from_label, e.to_label].iter().flatten().count())
        .sum();
    let cost = segments + nodes.len() + label_count;
    if cost > *budget {
        return false;
    }
    *budget -= cost;
    true
}

/// The routes of all edges and the rectangles of all labels except the one in `skip`
/// (edge index, slot), at their current place.
fn obstacles(
    edges: &[EdgeGeometry],
    skip: (usize, usize),
) -> (Vec<(usize, &[Point])>, Vec<Bounds>) {
    let routes: Vec<(usize, &[Point])> = edges
        .iter()
        .enumerate()
        .map(|(j, e)| (j, e.points.as_slice()))
        .collect();
    let labels: Vec<Bounds> = edges
        .iter()
        .enumerate()
        .flat_map(|(j, e)| {
            [e.label, e.from_label, e.to_label]
                .into_iter()
                .enumerate()
                .filter_map(move |(k, b)| (!((j, k) == skip)).then_some(b).flatten())
        })
        .collect();
    (routes, labels)
}

/// The pre-pass extents of the diagram: a label that moves stays inside them.
#[derive(Clone, Copy)]
struct Extent {
    min_x: f64,
    max_x: f64,
    min_y: f64,
    max_y: f64,
}

impl Extent {
    fn include_rect(&mut self, b: Bounds) {
        self.include_point(Point { x: b.x, y: b.y });
        self.include_point(Point {
            x: b.x + b.width,
            y: b.y + b.height,
        });
    }

    fn include_point(&mut self, p: Point) {
        self.min_x = self.min_x.min(p.x);
        self.max_x = self.max_x.max(p.x);
        self.min_y = self.min_y.min(p.y);
        self.max_y = self.max_y.max(p.y);
    }
}

/// Second pass (S5): a label that is still not clear and did not touch its own route moves
/// beside a vertical of its own route, 6 units off it. The vertical must overlap the label in y,
/// so the label is 6 units from its own route and its adjacency is at most
/// [`BESIDE_VERTICAL_ADJACENCY_LIMIT`]. Only edge labels take part: the adjacency of an endpoint
/// label is measured to its node, and the cap does not hold for a label far from its node. The
/// label stays at its band y when that is clear, and otherwise takes the nearest free y along the
/// vertical. Candidates are clear by the rules of the first pass and keep [`ROUTE_MARGIN`] from
/// other routes. Returns the number of labels moved.
fn beside_own_verticals(
    edges: &mut [EdgeGeometry],
    nodes: &[Bounds],
    extent: Extent,
    budget: &mut usize,
) -> usize {
    let mut moved = 0;
    for i in 0..edges.len() {
        let Some(current) = edges[i].label else {
            continue;
        };
        if !charge(edges, nodes, budget) {
            return moved;
        }
        let (routes, others) = obstacles(edges, (i, 0));
        if label_hits(current, i, &routes, nodes, &others).is_clear()
            || touches_own_route(current, &edges[i].points)
        {
            continue;
        }
        let next = beside_own_vertical_candidate(
            current,
            i,
            &routes,
            nodes,
            &others,
            &edges[i].points,
            extent,
            budget,
        );
        if let Some(next) = next {
            edges[i].label = Some(next);
            moved += 1;
        }
    }
    moved
}

/// Upper bound on the adjacency of a label moved beside its own vertical (S5). A candidate sits
/// 6 units from a vertical of its own route with overlapping y, so its adjacency is at most 6.
const BESIDE_VERTICAL_ADJACENCY_LIMIT: f64 = 6.0;

/// The y values worth trying for a label of width `w` and height `h` at horizontal position `x`:
/// its band y first, then the positions just outside each obstacle that overlaps its x range,
/// and the ends of the own vertical. Sorted by distance from `y0`, ties to the smaller y.
#[allow(clippy::too_many_arguments)]
fn candidate_ys(
    x: f64,
    w: f64,
    h: f64,
    y0: f64,
    routes: &[(usize, &[Point])],
    nodes: &[Bounds],
    labels: &[Bounds],
    vertical: (f64, f64),
) -> Vec<f64> {
    let (xa, xb) = (x - ROUTE_MARGIN, x + w + ROUTE_MARGIN);
    let mut ys = vec![y0, vertical.0, vertical.1 - h];
    for (_, points) in routes {
        for seg in points.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            if a.x.min(b.x) < xb && a.x.max(b.x) > xa {
                let (ylo, yhi) = (a.y.min(b.y), a.y.max(b.y));
                ys.extend([ylo - h - ROUTE_MARGIN, yhi + ROUTE_MARGIN]);
            }
        }
    }
    for n in nodes {
        if n.x < xb + CLEAR && xa < n.x + n.width + CLEAR {
            ys.extend([n.y + n.height + CLEAR, n.y - CLEAR - h]);
        }
    }
    for l in labels {
        if l.x < xb && xa < l.x + l.width {
            ys.extend([l.y + l.height + ROUTE_MARGIN, l.y - h - ROUTE_MARGIN]);
        }
    }
    ys.sort_by(|p, q| {
        (p - y0)
            .abs()
            .total_cmp(&(q - y0).abs())
            .then(p.total_cmp(q))
    });
    ys.dedup_by(|p, q| p.total_cmp(q).is_eq());
    ys
}

/// The nearest clear candidate beside a vertical of the own route: the x sides of each vertical
/// (6 units off it), each at the nearest free y along the vertical. The nearest candidate by
/// `|dx| + |dy|` wins, ties to the smaller x, then the smaller y. Each candidate search charges
/// `budget` one label check; when the budget runs out the best candidate so far is kept.
#[allow(clippy::too_many_arguments)]
fn beside_own_vertical_candidate(
    current: Bounds,
    own: usize,
    routes: &[(usize, &[Point])],
    nodes: &[Bounds],
    labels: &[Bounds],
    points: &[Point],
    extent: Extent,
    budget: &mut usize,
) -> Option<Bounds> {
    let (w, h) = (current.width, current.height);
    let (x0, y0) = (current.x, current.y);
    let unit: usize = routes
        .iter()
        .map(|(_, p)| p.len().saturating_sub(1))
        .sum::<usize>()
        + nodes.len()
        + labels.len();
    let mut best: Option<(f64, Bounds)> = None;
    for seg in points.windows(2) {
        let (a, b) = (seg[0], seg[1]);
        if (a.x - b.x).abs() >= EPS {
            continue;
        }
        let (ylo, yhi) = (a.y.min(b.y), a.y.max(b.y));
        for x in [a.x + LABEL_INSET, a.x - LABEL_INSET - w] {
            if x < extent.min_x || x + w > extent.max_x {
                continue;
            }
            for y in candidate_ys(x, w, h, y0, routes, nodes, labels, (ylo, yhi)) {
                // The label must overlap the vertical in y, which keeps it 6 units from it.
                if !(y < yhi && y + h > ylo) || y < extent.min_y || y + h > extent.max_y {
                    continue;
                }
                if *budget < unit {
                    return best.map(|(_, c)| c);
                }
                *budget -= unit;
                let cand = Bounds { x, y, ..current };
                if !label_hits(cand, own, routes, nodes, labels).is_clear() {
                    continue;
                }
                let margin = Bounds {
                    x: cand.x - ROUTE_MARGIN,
                    y: cand.y - ROUTE_MARGIN,
                    width: cand.width + 2.0 * ROUTE_MARGIN,
                    height: cand.height + 2.0 * ROUTE_MARGIN,
                };
                if label_hits(margin, own, routes, &[], &[]).other > 0 {
                    continue;
                }
                let d = (x - x0).abs() + (y - y0).abs();
                let better = match best {
                    None => true,
                    Some((bd, bc)) => {
                        d < bd || (d == bd && (cand.x < bc.x || (cand.x == bc.x && cand.y < bc.y)))
                    }
                };
                if better {
                    best = Some((d, cand));
                }
                // The first free y in distance order is the nearest on this side.
                break;
            }
        }
    }
    best.map(|(_, c)| c)
}

/// The label rectangle of an edge in `slot`: 0 edge label, 1 source endpoint label, 2 target
/// endpoint label.
fn slot_of(e: &EdgeGeometry, slot: usize) -> Option<Bounds> {
    match slot {
        0 => e.label,
        1 => e.from_label,
        _ => e.to_label,
    }
}

fn slot_mut(e: &mut EdgeGeometry, slot: usize) -> &mut Option<Bounds> {
    match slot {
        0 => &mut e.label,
        1 => &mut e.from_label,
        _ => &mut e.to_label,
    }
}

/// Upper bound on the adjacency of an endpoint label (distance to the nearest node) that a move
/// may reach. A move never raises adjacency above this value from a lower one.
const ENDPOINT_ADJACENCY_LIMIT: f64 = 24.0;

/// The mirror of an endpoint label across its port, in the same row: the label sits at
/// `port + 6` on the right of the port, so the mirror is at `port - 6 - w`. The mirror is kept
/// only when it is clear (same rules as edge labels), inside the pre-pass extents, keeps the
/// own touch when the label had one, and does not raise the node adjacency above
/// [`ENDPOINT_ADJACENCY_LIMIT`] from a lower value.
#[allow(clippy::too_many_arguments)]
fn mirror_endpoint(
    current: Bounds,
    own: usize,
    routes: &[(usize, &[Point])],
    nodes: &[Bounds],
    labels: &[Bounds],
    min_x: f64,
    max_x: f64,
    touching: bool,
    edge: &EdgeGeometry,
) -> Option<Bounds> {
    let port = current.x - LABEL_INSET;
    let next = Bounds {
        x: port - LABEL_INSET - current.width,
        ..current
    };
    if next.x < min_x || next.x + next.width > max_x {
        return None;
    }
    if !label_hits(next, own, routes, nodes, labels).is_clear() {
        return None;
    }
    if touching && !touches_own_route(next, &edge.points) {
        return None;
    }
    let distance = |r: Bounds| {
        nodes
            .iter()
            .map(|&n| rect_gap(r, n))
            .fold(f64::INFINITY, f64::min)
    };
    let (before, after) = (distance(current), distance(next));
    if after > ENDPOINT_ADJACENCY_LIMIT && after > before {
        return None;
    }
    Some(next)
}

/// Upper bound on the node adjacency of an endpoint label moved beside its own terminal (the
/// node cap of the endpoint rule: distance to the owner node at most 6).
const BESIDE_TERMINAL_ADJACENCY_LIMIT: f64 = 6.0;

/// Distance from an endpoint label to its terminal within which it still reads as that end's label
/// (the endpoint rule of `tests/common/labels.rs`).
const ENDPOINT_RANGE: f64 = 24.0;

/// The endpoint label of `slot` moved just above its own terminal, at its current x: its bottom
/// edge sits `CLEAR` above the terminal (its top is clamped to the pre-pass top), so it lies beside
/// the first stub of its own route. Used
/// when the mirror across the port is not clear. The move stays inside the pre-pass extents,
/// within [`ENDPOINT_RANGE`] of its terminal, within [`BESIDE_TERMINAL_ADJACENCY_LIMIT`] of its
/// node and no further from it than before, and is clear by the same rules as edge labels. The
/// own route is not required to keep touching: an endpoint label is measured to its node.
#[allow(clippy::too_many_arguments)]
fn beside_terminal(
    current: Bounds,
    own: usize,
    slot: usize,
    routes: &[(usize, &[Point])],
    nodes: &[Bounds],
    labels: &[Bounds],
    extent: Extent,
    edge: &EdgeGeometry,
) -> Option<Bounds> {
    let terminal = if slot == 1 {
        *edge.points.first()?
    } else {
        *edge.points.last()?
    };
    // Above the terminal, clamped to the pre-pass top so the vertical extent is kept.
    let next = Bounds {
        y: (terminal.y - CLEAR - current.height).max(extent.min_y),
        ..current
    };
    if next.y < extent.min_y
        || next.y + next.height > extent.max_y
        || next.x < extent.min_x
        || next.x + next.width > extent.max_x
    {
        return None;
    }
    let terminal_point = Bounds {
        x: terminal.x,
        y: terminal.y,
        width: 0.0,
        height: 0.0,
    };
    if rect_gap(next, terminal_point) > ENDPOINT_RANGE {
        return None;
    }
    if !label_hits(next, own, routes, nodes, labels).is_clear() {
        return None;
    }
    let (before, after) = (node_gap(current, nodes), node_gap(next, nodes));
    (after <= BESIDE_TERMINAL_ADJACENCY_LIMIT && after <= before).then_some(next)
}

/// S10: the clear target-end label of `edge` moved just above its terminal, with its bottom
/// edge [`ROUTE_MARGIN`] above the terminal, so it stands beside its own child node. The owner is
/// the node whose top border carries the terminal. The owner is left out of the clearance test
/// (the label stands next to it by design) and must keep at least `ROUTE_MARGIN` from it; other
/// nodes keep `CLEAR`. The move keeps the current x, stays inside the pre-pass extents and the
/// endpoint range, and is clear by the rules of edge labels.
fn beside_target_terminal(
    current: Bounds,
    own: usize,
    routes: &[(usize, &[Point])],
    nodes: &[Bounds],
    labels: &[Bounds],
    extent: Extent,
    edge: &EdgeGeometry,
) -> Option<Bounds> {
    let terminal = *edge.points.last()?;
    let owner = terminal_owner(edge, nodes)?;
    let next = Bounds {
        y: terminal.y - ROUTE_MARGIN - current.height,
        ..current
    };
    if next.y < extent.min_y
        || next.y + next.height > extent.max_y
        || next.x < extent.min_x
        || next.x + next.width > extent.max_x
    {
        return None;
    }
    let terminal_point = Bounds {
        x: terminal.x,
        y: terminal.y,
        width: 0.0,
        height: 0.0,
    };
    if rect_gap(next, terminal_point) > ENDPOINT_RANGE {
        return None;
    }
    if rect_gap(next, nodes[owner]) < BESIDE_OWNER_GAP - EPS {
        return None;
    }
    let others: Vec<Bounds> = nodes
        .iter()
        .enumerate()
        .filter_map(|(k, &n)| (k != owner).then_some(n))
        .collect();
    if !label_hits(next, own, routes, &others, labels).is_clear() {
        return None;
    }
    Some(next)
}

/// Minimum gap between a target-end label moved beside its terminal and the owner node (S10).
pub(super) const BESIDE_OWNER_GAP: f64 = ROUTE_MARGIN;

/// The node whose top border carries the last point of `edge`: the owner of a target-end label
/// that stands beside its terminal (S10).
pub(super) fn terminal_owner(edge: &EdgeGeometry, nodes: &[Bounds]) -> Option<usize> {
    let terminal = *edge.points.last()?;
    nodes.iter().position(|n| {
        (n.y - terminal.y).abs() < EPS
            && terminal.x >= n.x - EPS
            && terminal.x <= n.x + n.width + EPS
    })
}

/// The owner node of `label` when it is the target-end label of some edge (see [`terminal_owner`]).
pub(super) fn target_label_owner(
    edges: &[EdgeGeometry],
    nodes: &[Bounds],
    label: Bounds,
) -> Option<usize> {
    edges
        .iter()
        .find(|e| e.to_label == Some(label))
        .and_then(|e| terminal_owner(e, nodes))
}

/// Distance from a rectangle to the nearest node (infinity without nodes).
fn node_gap(r: Bounds, nodes: &[Bounds]) -> f64 {
    nodes
        .iter()
        .map(|&n| rect_gap(r, n))
        .fold(f64::INFINITY, f64::min)
}

/// Distance between two closed rectangles (0 when they touch or overlap).
fn rect_gap(a: Bounds, b: Bounds) -> f64 {
    let dx = (a.x - (b.x + b.width)).max(b.x - (a.x + a.width)).max(0.0);
    let dy = (a.y - (b.y + b.height))
        .max(b.y - (a.y + a.height))
        .max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn touches_own_route(r: Bounds, points: &[Point]) -> bool {
    points.windows(2).any(|w| segment_touches(r, w[0], w[1]))
}

impl Hits {
    fn is_clear(&self) -> bool {
        self.other == 0 && !self.own_cross && !self.node && !self.label
    }
}

/// The inputs of one candidate search for the label of edge `own`.
struct Search<'a> {
    current: Bounds,
    own: usize,
    /// The label touched its own route before the search (adjacency 0).
    touching: bool,
    edges: &'a [EdgeGeometry],
    nodes: &'a [Bounds],
    labels: &'a [Bounds],
    min_x: f64,
    max_x: f64,
}

/// The free x nearest to the current x for the label, or `None` when no run of the label is
/// found or nothing is free. Candidates keep their band (y and height), stay within
/// `[min_x, max_x - w]`, and overlap the labelled run in x. Other obstacles are blocked as open
/// x-intervals with the margins of [`ROUTE_MARGIN`] (routes, labels) and `CLEAR` (nodes). A label
/// that touched its own route only takes the own-route touch positions (its vertical at `x` or
/// `x - w` in the band), so its own route stays touching and never crosses it.
fn nearest_free_x(search: &Search<'_>) -> Option<Bounds> {
    let Search {
        current,
        own,
        touching,
        edges,
        nodes,
        labels,
        min_x,
        max_x,
    } = *search;
    let (w, h) = (current.width, current.height);
    let track = current.y - CLEAR;
    let (y0, y1) = (current.y, current.y + h);
    // The labelled run: the horizontal own segment one `CLEAR` above the band that the label hangs
    // from, i.e. that contains the left vertical at `x - LABEL_INSET`. The label may stand beyond
    // the run's right end (a short run), so overlap with the run is tested for the candidate.
    let hang = current.x - LABEL_INSET;
    let run = edges[own].points.windows(2).find_map(|seg| {
        let (a, b) = (seg[0], seg[1]);
        let contains = a.x.min(b.x) - EPS <= hang && hang <= a.x.max(b.x) + EPS;
        ((a.y - b.y).abs() < EPS && (a.y - track).abs() < EPS && contains)
            .then(|| (a.x.min(b.x), a.x.max(b.x)))
    })?;
    let (lo, hi) = (min_x.max(run.0 - w), (max_x - w).min(run.1));
    if lo > hi {
        return None;
    }
    let mut blocked: Vec<(f64, f64)> = Vec::new();
    // Own vertical positions where the touching label may stand (exact, no margin).
    let mut touch_points: Vec<f64> = Vec::new();
    for (j, e) in edges.iter().enumerate() {
        for seg in e.points.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            let (ylo, yhi) = (a.y.min(b.y), a.y.max(b.y));
            if !(ylo < y1 + ROUTE_MARGIN && yhi > y0 - ROUTE_MARGIN) {
                continue;
            }
            let vertical = (a.x - b.x).abs() < EPS;
            if j == own && touching && vertical && ylo < y1 && yhi > y0 {
                // Standing at the border keeps the own touch and crosses nothing.
                blocked.push((a.x - w, a.x));
                touch_points.extend([a.x - w, a.x]);
            } else {
                let (xlo, xhi) = (a.x.min(b.x), a.x.max(b.x));
                blocked.push((xlo - w - ROUTE_MARGIN, xhi + ROUTE_MARGIN));
            }
        }
    }
    for n in nodes {
        if n.y < y1 + CLEAR && y0 < n.y + n.height + CLEAR {
            blocked.push((n.x - w - CLEAR, n.x + n.width + CLEAR));
        }
    }
    for l in labels {
        if l.y < y1 + ROUTE_MARGIN && y0 < l.y + l.height + ROUTE_MARGIN {
            blocked.push((l.x - w - ROUTE_MARGIN, l.x + l.width + ROUTE_MARGIN));
        }
    }
    blocked.sort_by(|p, q| p.0.total_cmp(&q.0));
    // Merge overlapping open intervals; touching ones keep their common end point free.
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b) in blocked {
        match merged.last_mut() {
            Some(last) if a < last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let x0 = current.x;
    if touching {
        let free = |c: f64| !merged.iter().any(|&(a, b)| a < c && c < b);
        let mut best: Option<(f64, f64)> = None;
        for c in touch_points
            .into_iter()
            .filter(|&c| c >= lo && c <= hi && free(c))
        {
            let d = (c - x0).abs();
            match best {
                Some((bd, bc)) if d > bd || (d == bd && bc <= c) => {}
                _ => best = Some((d, c)),
            }
        }
        let (_, x) = best?;
        return (x != x0).then_some(Bounds { x, ..current });
    }
    // Free closed pieces of [lo, hi]; the nearest point of each piece to x0 is a candidate.
    let mut pieces: Vec<(f64, f64)> = Vec::new();
    let mut cur = lo;
    for &(a, b) in &merged {
        if cur > hi {
            break;
        }
        if b <= cur {
            continue;
        }
        if a >= cur {
            pieces.push((cur, a.min(hi)));
        }
        cur = cur.max(b);
    }
    if cur <= hi {
        pieces.push((cur, hi));
    }
    let mut best: Option<(f64, f64)> = None;
    for (s, e) in pieces {
        let x = x0.clamp(s, e);
        let d = (x - x0).abs();
        match best {
            Some((bd, _)) if d >= bd => {}
            _ => best = Some((d, x)),
        }
    }
    let (_, x) = best?;
    if x == x0 {
        return None;
    }
    Some(Bounds { x, ..current })
}

#[cfg(test)]
mod tests {
    use super::super::graph_core::layout_geometry;
    use super::super::graph_core::test_support::stress_graph;
    use super::*;
    use crate::Limits;
    use crate::domain::scene::pt;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn label_rect_helpers_fix_the_placed_offsets() {
        assert_eq!(
            edge_label_rect(10.0, 20.0, (30.0, 12.0)),
            rect(16.0, 20.0, 30.0, 12.0)
        );
        assert_eq!(
            endpoint_label_rect(10.0, 20.0, (30.0, 12.0)),
            rect(16.0, 20.0, 30.0, 12.0)
        );
    }

    /// Every placed edge label is the rectangle the helper builds from its own size: the size
    /// is the requested label size and the position is the helper's inset of the placed x
    /// (checked to a tolerance, since the placed x is one float addition away from the helper).
    #[test]
    fn label_rect_matches_placed_label() {
        let (sizes, specs) = stress_graph(7, 8, 20);
        let g = layout_geometry(&sizes, &specs, pt(10.0, 10.0), &Limits::default()).unwrap();
        let mut checked = 0;
        for (e, spec) in g.edges.iter().zip(&specs) {
            let Some(size) = spec.label_size else {
                continue;
            };
            let l = e.label.expect("labelled edge has a label");
            assert_eq!((l.width, l.height), size);
            let back = edge_label_rect(l.x - LABEL_INSET, l.y, size);
            assert!((back.x - l.x).abs() < 1e-9 && (back.y - l.y).abs() < 1e-9);
            checked += 1;
        }
        assert!(checked > 0);
    }

    /// A horizontal route of another edge touches the top border of the candidate rectangle;
    /// a far route does not. Touching counts as a hit.
    #[test]
    fn label_hits_counts_touching_route() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        let touching = [p(-5.0, 10.0), p(20.0, 10.0)];
        let far = [p(50.0, 0.0), p(50.0, 40.0)];
        let routes: [(usize, &[Point]); 2] = [(1, &touching), (2, &far)];
        let hits = label_hits(r, 0, &routes, &[], &[]);
        assert_eq!(hits.other, 1, "{hits:?}");
        assert!(!hits.own_cross && !hits.node && !hits.label);
    }

    /// The own route running along the candidate's left border touches but does not enter it,
    /// so it is no own cross. The same own route through the interior is one.
    #[test]
    fn label_hits_ignores_own_border_touch() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        let border = [p(0.0, -5.0), p(0.0, 15.0)];
        let routes: [(usize, &[Point]); 1] = [(0, &border)];
        let hits = label_hits(r, 0, &routes, &[], &[]);
        assert!(!hits.own_cross, "{hits:?}");
        assert_eq!(hits.other, 0, "{hits:?}");

        let through = [p(5.0, -5.0), p(5.0, 15.0)];
        let routes: [(usize, &[Point]); 1] = [(0, &through)];
        assert!(label_hits(r, 0, &routes, &[], &[]).own_cross);
    }

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }
}
