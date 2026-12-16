//! Parallel-spacing metric over scene geometry (see `docs/layout-quality.md`, "Spacing").
//!
//! Two segments from different edge routes that are parallel (both horizontal or both vertical)
//! with perpendicular distance `d > 0` and positive projection overlap `L` are a spacing
//! violation when `d < MIN_PARALLEL_GAP`. The value of a violation is `L * (MIN_PARALLEL_GAP - d)`.
//! Exact overlap (`d = 0`) belongs to the overlap metric and is skipped here. Crossing routes
//! are not parallel and are never counted. A pair is `shared_port` when the two routes have a
//! terminal point in common. The enumeration is iterative over indices, so the result is
//! deterministic.
#![allow(dead_code)]
use super::crossings::{edge_routes, example_metric, example_path};
use plantuml_rs::*;

/// Minimum distance between parallel segments of different routes, in scene units.
///
/// Half the layout track pitch (`TRACK = 12.0` in `src/layout/graph_core.rs`): two tracks that
/// sit at the pitch keep a full pitch of separation, and a gap of half a pitch is the least
/// that still keeps two 1.3-unit strokes (the SVG line width) visibly apart with room between.
pub const MIN_PARALLEL_GAP: f64 = 6.0;

const EPS: f64 = 1e-6;

/// One violating pair of parallel segments.
#[derive(Clone, Debug, PartialEq)]
pub struct SpacingPair {
    /// Scene index within the measured diagram (zero for a single route list).
    pub scene: usize,
    /// Indices of the two routes in the route list, `route_a < route_b`.
    pub route_a: usize,
    pub route_b: usize,
    /// Segments as their endpoints.
    pub a: (Point, Point),
    pub b: (Point, Point),
    /// Perpendicular distance between the segments.
    pub gap: f64,
    /// Positive projection overlap along the shared direction.
    pub overlap: f64,
    /// `overlap * (MIN_PARALLEL_GAP - gap)`.
    pub value: f64,
    /// The two routes have a terminal point in common.
    pub shared_port: bool,
}

/// Summary of spacing over one route list, one scene, or a whole diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpacingReport {
    /// Violating pairs.
    pub pairs: usize,
    /// Sum of violation values.
    pub value: f64,
    /// Smallest gap over every measured parallel pair with positive overlap (violating or not).
    pub min_gap: Option<f64>,
    /// Violating pairs whose routes share a terminal point.
    pub shared_port_pairs: usize,
    /// Every violating pair, in enumeration order.
    pub violations: Vec<SpacingPair>,
}

#[derive(Clone, Copy, PartialEq)]
enum Axis {
    Horizontal,
    Vertical,
}

fn same_point(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < EPS && (a.y - b.y).abs() < EPS
}

/// Axis of a non-degenerate axis-aligned segment, `None` for diagonal or zero-length segments.
fn axis_of(a: Point, b: Point) -> Option<Axis> {
    if (a.y - b.y).abs() < EPS && (a.x - b.x).abs() >= EPS {
        Some(Axis::Horizontal)
    } else if (a.x - b.x).abs() < EPS && (a.y - b.y).abs() >= EPS {
        Some(Axis::Vertical)
    } else {
        None
    }
}

/// Fixed coordinate (the line's offset across its axis) and the sorted extent along it.
fn fixed_and_extent(axis: Axis, a: Point, b: Point) -> (f64, (f64, f64)) {
    match axis {
        Axis::Horizontal => (a.y, (a.x.min(b.x), a.x.max(b.x))),
        Axis::Vertical => (a.x, (a.y.min(b.y), a.y.max(b.y))),
    }
}

fn terminals(route: &[Point]) -> [Option<Point>; 2] {
    [route.first().copied(), route.last().copied()]
}

fn routes_share_terminal(a: &[Point], b: &[Point]) -> bool {
    terminals(a)
        .into_iter()
        .flatten()
        .any(|p| terminals(b).into_iter().flatten().any(|q| same_point(p, q)))
}

/// Spacing of the segments of a route list (see the module documentation).
pub fn parallel_spacing(routes: &[Vec<Point>]) -> SpacingReport {
    let mut report = SpacingReport::default();
    for i in 0..routes.len() {
        for j in i + 1..routes.len() {
            let shared_port = routes_share_terminal(&routes[i], &routes[j]);
            for a in routes[i].windows(2) {
                for b in routes[j].windows(2) {
                    let Some(axis) = axis_of(a[0], a[1]) else {
                        continue;
                    };
                    if axis_of(b[0], b[1]) != Some(axis) {
                        continue;
                    }
                    let (fa, ra) = fixed_and_extent(axis, a[0], a[1]);
                    let (fb, rb) = fixed_and_extent(axis, b[0], b[1]);
                    let gap = (fa - fb).abs();
                    if gap < EPS {
                        // Exact overlap belongs to the overlap metric.
                        continue;
                    }
                    let overlap = ra.1.min(rb.1) - ra.0.max(rb.0);
                    if overlap <= EPS {
                        continue;
                    }
                    report.min_gap = Some(report.min_gap.map_or(gap, |m| m.min(gap)));
                    if gap >= MIN_PARALLEL_GAP {
                        continue;
                    }
                    let value = overlap * (MIN_PARALLEL_GAP - gap);
                    report.pairs += 1;
                    report.value += value;
                    if shared_port {
                        report.shared_port_pairs += 1;
                    }
                    report.violations.push(SpacingPair {
                        scene: 0,
                        route_a: i,
                        route_b: j,
                        a: (a[0], a[1]),
                        b: (b[0], b[1]),
                        gap,
                        overlap,
                        value,
                        shared_port,
                    });
                }
            }
        }
    }
    report
}

/// Spacing of a diagram's scenes, summed over its scenes (`SpacingPair::scene` is set).
pub fn scene_spacing(scenes: &[Scene]) -> SpacingReport {
    let mut total = SpacingReport::default();
    for (index, scene) in scenes.iter().enumerate() {
        let part = parallel_spacing(&edge_routes(scene));
        total.pairs += part.pairs;
        total.value += part.value;
        total.shared_port_pairs += part.shared_port_pairs;
        total.min_gap = match (total.min_gap, part.min_gap) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        total
            .violations
            .extend(part.violations.into_iter().map(|mut v| {
                v.scene = index;
                v
            }));
    }
    total
}

/// Measured spacing of `examples/diagrams/<name>.puml`.
pub fn example_spacing(name: &str) -> SpacingReport {
    example_metric(&example_path(name), scene_spacing)
}
