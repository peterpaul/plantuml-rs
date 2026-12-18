//! Label adjacency and clarity over scene geometry (test side only).
//!
//! Owned scenes (the rules of [`scene_label_report`], used by every example measurement): each
//! text carries the scene owner recorded by layout (`Scene::owners`, see
//! `docs/superpowers/plans/2026-12-16-label-owners.md`).
//! - `Title` texts are titles; `Node`, `Group`, `ParticipantGroup`, `Note` and `Legend` texts are
//!   containers. Both are
//!   skipped and counted.
//! - Texts owned by `EdgeLabel(i)` or `EndpointLabel { .. }` are labels. All texts with one owner
//!   form one label: one rectangle (union) and one adjacency value, ordered by first primitive.
//! - A text with no owner (or an owner that is not a label kind) is counted `unowned`.
//! - Edge label adjacency: distance from the label rectangle to the nearest route owned by
//!   `Edge(i)`. Endpoint label adjacency: with `node: Some(n)`, distance to the nearest
//!   non-text primitive owned by `Node(n)` (its bounds); with `node: None`, distance to the
//!   terminal of the route owned by `Edge(i)` at that end.
//! - Clarity: number of routes whose owner is not `Edge(i)` and that touch the label rectangle
//!   (distance 0; unowned routes count as other routes).
//! - Own cross: number of segments of the label's own route (`Edge(i)` polylines) that enter the
//!   open interior of the label rectangle. Touching the border does not count. Own crossings are
//!   not clarity hits (clarity skips the own route); they are ratcheted separately.
//!
//! The heuristic rules below (nearest route centre, geometric containers) are kept only for
//! `label_report` until the track-cost slice (S4) replaces its last caller.
//!
//! Heuristic classification of each `Primitive::Text` of a scene, in primitive order:
//! - title: a text emitted before the first non-text primitive of the scene (the graph, usecase,
//!   sequence and activity families draw the diagram title first). Skipped, counted separately.
//! - container/node label: a text whose bounds lie inside any `Rect`, `RoundedRect` or `Ellipse`
//!   (node text, package headers, note text). Skipped, counted separately.
//! - otherwise a label of a route (edge label or endpoint label), see the assumptions below.
//!
//! Classification of each `Primitive::Text` of a scene, in primitive order:
//! - title: a text emitted before the first non-text primitive of the scene (the graph, usecase,
//!   sequence and activity families draw the diagram title first). Skipped, counted separately.
//! - container/node label: a text whose bounds lie inside any `Rect`, `RoundedRect` or `Ellipse`
//!   (node text, package headers, note text). Skipped, counted separately.
//! - otherwise a label of a route (edge label or endpoint label), see the assumptions below.
//!
//! Grouping (before ownership): consecutive text primitives that form one text block (same left
//! edge or centre line, next line starting within one line height below the previous one) are one
//! label with the union rectangle and the joined text. Titles and container texts are not grouped.
//!
//! Ownership assumptions:
//! - A label belongs to the route (see [`crate::common::crossings::polyline_routes`]) whose
//!   polyline is nearest to the label rectangle centre. Ties go to the lowest route index and
//!   are counted as `ties`. The scene records no owner, so this is the only rule used.
//! - A label is an endpoint label when its rectangle lies within [`ENDPOINT_RANGE`] of a terminal
//!   (first or last point) of its owner route. Its owner is then the node-like rectangle (any
//!   `Rect`/`RoundedRect`/`Ellipse` whose role is not `package`) nearest to that terminal. If no
//!   such rectangle exists the label stays an edge label. Edge labels placed near a short route
//!   end can therefore be classified as endpoint labels; the distance is a fixed heuristic.
//! - Adjacency: edge label, distance from the label rectangle to the owner polyline; endpoint
//!   label, distance from the label rectangle to the owner node rectangle. Touching or overlapping
//!   gives 0.
//! - Clarity: the number of other routes whose polyline is at distance 0 from the label
//!   rectangle (closed sets: touching counts). Clarity above 0 means the label is ambiguous to a
//!   reader and is reported as a clarity violation.
#![allow(dead_code)]
use super::crossings::{example_path, polyline_routes, route_indices};
use plantuml_rs::*;
use std::collections::BTreeMap;

/// Adjacency above this many units is counted as a distant label.
pub const ADJACENCY_LIMIT: f64 = 24.0;
/// A label whose rectangle lies within this distance of a route terminal is an endpoint label.
pub const ENDPOINT_RANGE: f64 = 24.0;
/// Tolerance for distance 0 and for ties.
const EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelKind {
    Edge,
    Endpoint,
}

/// One classified route label of a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct LabelRecord {
    pub text: String,
    pub kind: LabelKind,
    pub adjacency: f64,
    pub clarity: usize,
    /// Own route segments entering the open interior of the label rectangle.
    pub own_cross: usize,
}

/// Label classification of one scene's primitives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LabelReport {
    pub labels: Vec<LabelRecord>,
    pub titles: usize,
    pub containers: usize,
    /// Labels whose centre was equidistant (within `EPS`) from two or more routes.
    pub ties: usize,
    /// Text outside every container and without any route to own it.
    pub unowned: usize,
    /// Own route segments entering the open interior of a label (summed over labels).
    pub own_cross: usize,
}

/// Summary over all scenes of a diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LabelSummary {
    pub labels: usize,
    pub endpoint_labels: usize,
    pub mean_adjacency: f64,
    pub max_adjacency: f64,
    pub over_limit: usize,
    pub clarity_violations: usize,
    pub titles: usize,
    pub containers: usize,
    pub ties: usize,
    pub unowned: usize,
    /// Own route segments entering the open interior of a label (summed over labels).
    pub own_cross: usize,
    /// Up to three labels with the largest adjacency, in descending order (ties keep scene order).
    pub worst: Vec<LabelRecord>,
}

fn orient(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn point_segment_distance(p: Point, a: Point, b: Point) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len2 = dx * dx + dy * dy;
    let t = if len2 < EPS {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / len2).clamp(0.0, 1.0)
    };
    let (qx, qy) = (a.x + t * dx, a.y + t * dy);
    ((p.x - qx).powi(2) + (p.y - qy).powi(2)).sqrt()
}

/// Distance between two closed segments: 0 when they properly cross or touch.
fn segment_distance(a1: Point, a2: Point, b1: Point, b2: Point) -> f64 {
    let d1 = orient(b1, b2, a1);
    let d2 = orient(b1, b2, a2);
    let d3 = orient(a1, a2, b1);
    let d4 = orient(a1, a2, b2);
    if (d1 > EPS && d2 < -EPS || d1 < -EPS && d2 > EPS)
        && (d3 > EPS && d4 < -EPS || d3 < -EPS && d4 > EPS)
    {
        return 0.0;
    }
    [
        point_segment_distance(a1, b1, b2),
        point_segment_distance(a2, b1, b2),
        point_segment_distance(b1, a1, a2),
        point_segment_distance(b2, a1, a2),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// Distance from a point to a closed axis-aligned rectangle (0 inside or on the border).
fn rect_point_distance(r: Bounds, p: Point) -> f64 {
    let dx = (r.x - p.x).max(0.0).max(p.x - (r.x + r.width));
    let dy = (r.y - p.y).max(0.0).max(p.y - (r.y + r.height));
    (dx * dx + dy * dy).sqrt()
}

/// Distance between two closed axis-aligned rectangles (0 when they touch or overlap).
pub fn rect_rect_distance(a: Bounds, b: Bounds) -> f64 {
    let dx = (a.x - (b.x + b.width)).max(b.x - (a.x + a.width)).max(0.0);
    let dy = (a.y - (b.y + b.height))
        .max(b.y - (a.y + a.height))
        .max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn corners(r: Bounds) -> [Point; 4] {
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
    [
        Point { x: x0, y: y0 },
        Point { x: x1, y: y0 },
        Point { x: x1, y: y1 },
        Point { x: x0, y: y1 },
    ]
}

/// Distance from a closed rectangle to a segment: 0 when the segment touches or enters it.
fn rect_segment_distance(r: Bounds, a: Point, b: Point) -> f64 {
    let c = corners(r);
    let mut best = rect_point_distance(r, a).min(rect_point_distance(r, b));
    for i in 0..4 {
        best = best.min(segment_distance(c[i], c[(i + 1) % 4], a, b));
    }
    best
}

/// Distance from a closed rectangle to a polyline (infinite for an empty polyline).
fn rect_polyline_distance(r: Bounds, points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|w| rect_segment_distance(r, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

/// Whether segment `a`-`b` enters the open interior of rectangle `r`. The clipped part (Liang-
/// Barsky against the closed rectangle) must have positive length and its midpoint must lie
/// strictly inside, so a segment running along the border or touching a corner does not count.
fn segment_enters_interior(r: Bounds, a: Point, b: Point) -> bool {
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
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return false;
                }
                t1 = t1.min(t);
            }
        }
    }
    if t1 - t0 <= EPS {
        return false;
    }
    let tm = (t0 + t1) / 2.0;
    let (mx, my) = (a.x + tm * dx, a.y + tm * dy);
    mx > x0 + EPS && mx < x1 - EPS && my > y0 + EPS && my < y1 - EPS
}

/// Distance from a point to a polyline (infinite for an empty polyline).
fn point_polyline_distance(p: Point, points: &[Point]) -> f64 {
    points
        .windows(2)
        .map(|w| point_segment_distance(p, w[0], w[1]))
        .fold(f64::INFINITY, f64::min)
}

fn centre(b: Bounds) -> Point {
    Point {
        x: b.x + b.width / 2.0,
        y: b.y + b.height / 2.0,
    }
}

/// One label: a run of consecutive text primitives forming one text block (grouping rule below).
struct TextBlock {
    text: String,
    /// Union of the member boxes.
    bounds: Bounds,
    /// Index of the last member primitive and its own box.
    last: usize,
    last_box: Bounds,
}

/// Whether box `b` lies inside box `c` (with tolerance `EPS`).
fn contains(c: &Bounds, b: &Bounds) -> bool {
    b.x >= c.x - EPS
        && b.x + b.width <= c.x + c.width + EPS
        && b.y >= c.y - EPS
        && b.y + b.height <= c.y + c.height + EPS
}

fn union(a: Bounds, b: Bounds) -> Bounds {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.width).max(b.x + b.width);
    let y1 = (a.y + a.height).max(b.y + b.height);
    Bounds {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// Grouping rule: whether text box `next` continues the block whose last line box is `prev`.
/// Both lines share a left edge or a centre line (the layout aligns a text block on one of
/// them, and centred lines of different width differ in x), and `next` starts no higher than
/// the bottom of `prev` and no more than one line height (the height of `prev`) below it.
fn stacks(prev: Bounds, next: Bounds) -> bool {
    let same_left = (prev.x - next.x).abs() <= EPS;
    let same_centre = ((prev.x + prev.width / 2.0) - (next.x + next.width / 2.0)).abs() <= EPS;
    let gap = next.y - (prev.y + prev.height);
    (same_left || same_centre) && gap >= -EPS && gap <= prev.height + EPS
}

/// Groups the route-label candidates of a scene into text blocks, in primitive order.
///
/// Titles and container texts are counted and skipped as in [`label_report`]. A candidate joins
/// the open block when its primitive directly follows the block's last member and [`stacks`]
/// holds; otherwise it starts a new block. Grouping happens before owner assignment, so a
/// two-line label has one rectangle, one owner and one adjacency value.
fn text_blocks(
    prims: &[Primitive],
    first_non_text: usize,
    containers: &[Bounds],
    report: &mut LabelReport,
) -> Vec<TextBlock> {
    let mut blocks: Vec<TextBlock> = Vec::new();
    for (i, prim) in prims.iter().enumerate() {
        let Primitive::Text { text, .. } = prim else {
            continue;
        };
        if i < first_non_text {
            report.titles += 1;
            continue;
        }
        let b = prim.bounds();
        if containers.iter().any(|c| contains(c, &b)) {
            report.containers += 1;
            continue;
        }
        match blocks.last_mut() {
            Some(prev) if prev.last + 1 == i && stacks(prev.last_box, b) => {
                prev.text.push(' ');
                prev.text.push_str(text);
                prev.bounds = union(prev.bounds, b);
                prev.last = i;
                prev.last_box = b;
            }
            _ => blocks.push(TextBlock {
                text: text.clone(),
                bounds: b,
                last: i,
                last_box: b,
            }),
        }
    }
    blocks
}

/// Classifies and measures every route label of one scene's primitives.
pub fn label_report(prims: &[Primitive]) -> LabelReport {
    let routes = polyline_routes(prims);
    let mut containers_bounds: Vec<Bounds> = Vec::new();
    let mut nodes: Vec<Bounds> = Vec::new();
    for p in prims {
        match p {
            Primitive::Rect { bounds, role, .. } | Primitive::RoundedRect { bounds, role, .. } => {
                containers_bounds.push(*bounds);
                if role != "package" {
                    nodes.push(*bounds);
                }
            }
            Primitive::Package { bounds, .. } => containers_bounds.push(*bounds),
            Primitive::Ellipse { bounds, .. } => {
                containers_bounds.push(*bounds);
                nodes.push(*bounds);
            }
            _ => {}
        }
    }
    let first_non_text = prims
        .iter()
        .position(|p| !matches!(p, Primitive::Text { .. }))
        .unwrap_or(prims.len());
    let mut report = LabelReport::default();
    let blocks = text_blocks(prims, first_non_text, &containers_bounds, &mut report);
    for block in &blocks {
        let b = block.bounds;
        if routes.is_empty() {
            report.unowned += 1;
            continue;
        }
        let c = centre(b);
        let mut owner = 0;
        let mut best = f64::INFINITY;
        let mut tie = false;
        for (j, route) in routes.iter().enumerate() {
            let d = point_polyline_distance(c, route);
            if d < best - EPS {
                best = d;
                owner = j;
                tie = false;
            } else if (d - best).abs() <= EPS && j != owner {
                tie = true;
            }
        }
        if tie {
            report.ties += 1;
        }
        let route = &routes[owner];
        let (kind, adjacency) = match nearest_terminal(b, route) {
            Some((t, d)) if d <= ENDPOINT_RANGE => match nearest_node(&nodes, t) {
                Some(node) => (LabelKind::Endpoint, rect_rect_distance(b, node)),
                None => (LabelKind::Edge, rect_polyline_distance(b, route)),
            },
            _ => (LabelKind::Edge, rect_polyline_distance(b, route)),
        };
        let clarity = routes
            .iter()
            .enumerate()
            .filter(|(j, other)| *j != owner && rect_polyline_distance(b, other) <= EPS)
            .count();
        report.labels.push(LabelRecord {
            text: block.text.clone(),
            kind,
            adjacency,
            clarity,
            own_cross: 0,
        });
    }
    report
}

/// The terminal (first or last point) of `route` nearest to rectangle `b`, with its distance.
fn nearest_terminal(b: Bounds, route: &[Point]) -> Option<(Point, f64)> {
    let ends = [route.first()?, route.last()?];
    ends.iter().map(|&&t| (t, rect_point_distance(b, t))).fold(
        None,
        |best: Option<(Point, f64)>, cur| match best {
            Some(prev) if prev.1 <= cur.1 => Some(prev),
            _ => Some(cur),
        },
    )
}

/// The node-like rectangle nearest to point `t` (first one on ties).
fn nearest_node(nodes: &[Bounds], t: Point) -> Option<Bounds> {
    let mut best: Option<(Bounds, f64)> = None;
    for &n in nodes {
        let d = rect_point_distance(n, t);
        match best {
            Some((_, bd)) if d >= bd - EPS => {}
            _ => best = Some((n, d)),
        }
    }
    best.map(|(n, _)| n)
}

/// Owner-based label report of one scene (see the module documentation).
pub fn scene_label_report(scene: &Scene) -> LabelReport {
    owned_label_report(scene.primitives(), scene.owners())
}

/// Owner-based label report of a primitive list with its owners (parallel to `prims`; a missing
/// entry counts as unowned). See the module documentation for the rules.
pub fn owned_label_report(prims: &[Primitive], owners: &[Option<Owner>]) -> LabelReport {
    let owner_at = |i: usize| owners.get(i).copied().flatten();
    let mut report = LabelReport::default();

    // One pending label per owner, in order of first primitive (BTreeMap keeps it deterministic).
    let mut pending: Vec<(Owner, String, Bounds)> = Vec::new();
    let mut slot: BTreeMap<Owner, usize> = BTreeMap::new();
    for (i, prim) in prims.iter().enumerate() {
        let Primitive::Text { text, .. } = prim else {
            continue;
        };
        let b = prim.bounds();
        match owner_at(i) {
            None => report.unowned += 1,
            Some(Owner::Title) => report.titles += 1,
            Some(
                Owner::Node(_)
                | Owner::Group(_)
                | Owner::ParticipantGroup(_)
                | Owner::Note(_)
                | Owner::Legend,
            ) => report.containers += 1,
            Some(owner @ (Owner::EdgeLabel(_) | Owner::EndpointLabel { .. })) => {
                match slot.get(&owner) {
                    Some(&k) => {
                        let label = &mut pending[k];
                        label.1.push(' ');
                        label.1.push_str(text);
                        label.2 = union(label.2, b);
                    }
                    None => {
                        slot.insert(owner, pending.len());
                        pending.push((owner, text.clone(), b));
                    }
                }
            }
            // Other owners (edges, and kinds added later) carry no text label.
            Some(_) => report.unowned += 1,
        }
    }

    let routes = route_indices(prims);
    let route_owner: Vec<Option<Owner>> = routes.iter().map(|(i, _)| owner_at(*i)).collect();
    for (owner, text, b) in pending {
        let (kind, edge) = match owner {
            Owner::EdgeLabel(edge) => (LabelKind::Edge, edge),
            Owner::EndpointLabel { edge, .. } => (LabelKind::Endpoint, edge),
            _ => continue,
        };
        let own = Some(Owner::Edge(edge));
        // Every polyline owned by the label's edge, including two-point lines that carry a
        // diamond or chevron head `route_indices` does not recognise as a route.
        let own_lines = || {
            prims.iter().enumerate().filter_map(|(i, prim)| match prim {
                Primitive::Polyline { points, .. } if owner_at(i) == own => Some(points),
                _ => None,
            })
        };
        let adjacency = match owner {
            Owner::EndpointLabel { node: Some(n), .. } => prims
                .iter()
                .enumerate()
                .filter(|(i, prim)| {
                    !matches!(prim, Primitive::Text { .. }) && owner_at(*i) == Some(Owner::Node(n))
                })
                .map(|(_, prim)| rect_rect_distance(b, prim.bounds()))
                .fold(f64::INFINITY, f64::min),
            Owner::EndpointLabel {
                end, node: None, ..
            } => own_lines()
                .filter_map(|points| match end {
                    EdgeEnd::Source => points.first(),
                    EdgeEnd::Target => points.last(),
                })
                .map(|&t| rect_point_distance(b, t))
                .fold(f64::INFINITY, f64::min),
            _ => own_lines()
                .map(|points| rect_polyline_distance(b, points))
                .fold(f64::INFINITY, f64::min),
        };
        let clarity = routes
            .iter()
            .zip(&route_owner)
            .filter(|((_, points), o)| **o != own && rect_polyline_distance(b, points) <= EPS)
            .count();
        let own_cross: usize = own_lines()
            .map(|points| {
                points
                    .windows(2)
                    .filter(|w| segment_enters_interior(b, w[0], w[1]))
                    .count()
            })
            .sum();
        report.own_cross += own_cross;
        report.labels.push(LabelRecord {
            text,
            kind,
            adjacency,
            clarity,
            own_cross,
        });
    }
    report
}

/// Label summary over the scenes of a diagram.
pub fn label_summary(scenes: &[Scene]) -> LabelSummary {
    let mut summary = LabelSummary::default();
    let mut total = 0.0;
    for scene in scenes {
        let report = scene_label_report(scene);
        summary.titles += report.titles;
        summary.containers += report.containers;
        summary.ties += report.ties;
        summary.unowned += report.unowned;
        summary.own_cross += report.own_cross;
        for label in report.labels {
            summary.labels += 1;
            total += label.adjacency;
            summary.max_adjacency = summary.max_adjacency.max(label.adjacency);
            if label.adjacency > ADJACENCY_LIMIT {
                summary.over_limit += 1;
            }
            if label.clarity > 0 {
                summary.clarity_violations += 1;
            }
            if label.kind == LabelKind::Endpoint {
                summary.endpoint_labels += 1;
            }
            summary.worst.push(label);
        }
    }
    if summary.labels > 0 {
        summary.mean_adjacency = total / summary.labels as f64;
    }
    // Stable sort: equal adjacency keeps scene order.
    summary
        .worst
        .sort_by(|a, b| b.adjacency.partial_cmp(&a.adjacency).unwrap());
    summary.worst.truncate(3);
    summary
}

/// Label summary of `examples/diagrams/<name>.puml`, rendered through the native pipeline.
pub fn example_labels(name: &str) -> LabelSummary {
    super::crossings::example_metric(&example_path(name), label_summary)
}
