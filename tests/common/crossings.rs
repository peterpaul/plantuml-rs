//! Edge-crossing metric over scene geometry.
//!
//! Definition: an edge route is a `Primitive::Polyline` that is either at least three points
//! long or is a two-point line whose endpoint is the tip of the immediately following arrowhead:
//! a `Primitive::Polygon` whose first point is the tip, or an open chevron (a three-point
//! `Primitive::Polyline` whose middle point is the tip). Closed polylines (boundary and legend frames) and open chevron arrowheads
//! (three points whose middle point is the end of the preceding route) are excluded. Node boxes,
//! arrowheads, labels, frames, lifelines and separators are therefore never edges. The crossing count is the number of pairs of straight segments
//! belonging to two different edge routes that cross properly: the interiors meet at a single
//! point and neither segment's endpoint lies on the other segment. Shared endpoints, collinear
//! overlaps and T-touches are not counted. Self-crossings of one route are not counted. Self loops are routes like any other: a loop leaves its node's right side, turns down its column and returns through the bottom gap, and its polyline has five points, so it is counted against every other route it crosses.
//! The enumeration is iterative over indices, so the result is deterministic.
#![allow(dead_code)]
use plantuml_rs::*;
use std::path::{Path, PathBuf};

const EPS: f64 = 1e-6;

/// Extract the routed edge polylines of a scene in primitive order.
pub fn edge_routes(scene: &Scene) -> Vec<Vec<Point>> {
    polyline_routes(scene.primitives())
}

/// Routed edge polylines of a primitive list, in primitive order (see [`edge_routes`]).
pub fn polyline_routes(prims: &[Primitive]) -> Vec<Vec<Point>> {
    route_indices(prims).into_iter().map(|(_, r)| r).collect()
}

/// Routed edge polylines with the index of their primitive in `prims`, in primitive order.
pub fn route_indices(prims: &[Primitive]) -> Vec<(usize, Vec<Point>)> {
    let mut routes = Vec::new();
    let mut previous_end: Option<Point> = None;
    for (i, prim) in prims.iter().enumerate() {
        let Primitive::Polyline { points, .. } = prim else {
            continue;
        };
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            continue;
        };
        let chevron = points.len() == 3 && previous_end.is_some_and(|e| same_point(e, points[1]));
        let closed = points.len() >= 4 && same_point(first, last);
        previous_end = Some(last);
        if chevron || closed {
            continue;
        }
        let arrow_tip = match prims.get(i + 1) {
            Some(Primitive::Polygon { points: tip, .. }) => {
                tip.first().is_some_and(|t| same_point(*t, last))
            }
            // Open chevron head: three points whose middle point is the route's tip.
            Some(Primitive::Polyline { points: wings, .. }) => {
                wings.len() == 3 && same_point(wings[1], last)
            }
            _ => false,
        };
        if points.len() >= 3 || arrow_tip {
            routes.push((i, points.clone()));
        }
    }
    routes
}

fn same_point(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < EPS && (a.y - b.y).abs() < EPS
}

fn orient(a: Point, b: Point, c: Point) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Proper interior crossing of segments `a1-a2` and `b1-b2`.
pub fn segments_cross(a1: Point, a2: Point, b1: Point, b2: Point) -> bool {
    let d1 = orient(b1, b2, a1);
    let d2 = orient(b1, b2, a2);
    let d3 = orient(a1, a2, b1);
    let d4 = orient(a1, a2, b2);
    d1.abs() > EPS
        && d2.abs() > EPS
        && d3.abs() > EPS
        && d4.abs() > EPS
        && (d1 > 0.0) != (d2 > 0.0)
        && (d3 > 0.0) != (d4 > 0.0)
}

/// Count proper crossings between segments of different routes.
pub fn count_crossings(routes: &[Vec<Point>]) -> usize {
    let mut total = 0;
    for i in 0..routes.len() {
        for j in i + 1..routes.len() {
            for a in routes[i].windows(2) {
                for b in routes[j].windows(2) {
                    if segments_cross(a[0], a[1], b[0], b[1]) {
                        total += 1;
                    }
                }
            }
        }
    }
    total
}

/// Length of the collinear overlap of segments `a1-a2` and `b1-b2`, or zero when they are not
/// collinear or meet in at most one point.
pub fn collinear_overlap(a1: Point, a2: Point, b1: Point, b2: Point) -> f64 {
    if orient(a1, a2, b1).abs() > EPS || orient(a1, a2, b2).abs() > EPS {
        return 0.0;
    }
    let (dx, dy) = (a2.x - a1.x, a2.y - a1.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < EPS {
        return 0.0;
    }
    // Project onto the direction of `a`; the overlap is the intersection of both parameter ranges.
    let t = |p: Point| ((p.x - a1.x) * dx + (p.y - a1.y) * dy) / len;
    let (b0, b1) = (t(b1).min(t(b2)), t(b1).max(t(b2)));
    (len.min(b1) - b0.max(0.0)).max(0.0)
}

/// Whether point `p` is a terminal (first or last point) of `route`.
fn is_terminal(route: &[Point], p: Point) -> bool {
    route.first().is_some_and(|&f| same_point(f, p))
        || route.last().is_some_and(|&l| same_point(l, p))
}

/// Total positive-length collinear overlap between segments of different routes.
///
/// Two edges drawn on top of each other read as one line, which the crossing count cannot see.
/// Overlaps of two segments that both end in one shared terminal point of both routes (two
/// routes converging on the same node port) are not counted.
pub fn overlap_length(routes: &[Vec<Point>]) -> f64 {
    let mut total = 0.0;
    for i in 0..routes.len() {
        for j in i + 1..routes.len() {
            for a in routes[i].windows(2) {
                for b in routes[j].windows(2) {
                    let shared_terminal = [a[0], a[1]].into_iter().any(|p| {
                        (same_point(p, b[0]) || same_point(p, b[1]))
                            && is_terminal(&routes[i], p)
                            && is_terminal(&routes[j], p)
                    });
                    if !shared_terminal {
                        total += collinear_overlap(a[0], a[1], b[0], b[1]);
                    }
                }
            }
        }
    }
    total
}

/// Collinear overlap length of a diagram's scenes, summed over its scenes.
pub fn scene_overlap(scenes: &[Scene]) -> f64 {
    scenes.iter().map(|s| overlap_length(&edge_routes(s))).sum()
}

/// Crossing count of a diagram's examples: sum over its scenes.
pub fn scene_crossings(scenes: &[Scene]) -> usize {
    scenes
        .iter()
        .map(|s| count_crossings(&edge_routes(s)))
        .sum()
}

/// Measured crossing count of `examples/diagrams/<name>.puml`, rendered through the native
/// pipeline (layout included) without rendering to SVG text.
pub fn example_crossings(name: &str) -> usize {
    example_metric(&example_path(name), scene_crossings)
}

/// Measured collinear overlap length of `examples/diagrams/<name>.puml`.
pub fn example_overlap(name: &str) -> f64 {
    example_metric(&example_path(name), scene_overlap)
}

/// Repository path of `examples/diagrams/<name>.puml`.
pub fn example_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/diagrams")
        .join(format!("{name}.puml"))
}

/// Renders the `.puml` file at `path` through the pipeline up to layout and applies `metric` to
/// its scenes. Returns `None` when the file cannot be read or any stage reports an error.
pub fn try_metric<T>(path: &Path, metric: impl Fn(&[Scene]) -> T) -> Option<T> {
    let name = path.file_stem()?.to_str()?.to_string();
    let source = std::fs::read_to_string(path).ok()?;
    let pipeline = Pipeline::new(vec![SourceDocument::new(name, source)], Options::default())
        .ok()?
        .preprocess(&plantuml_rs::adapters::memory::DenyIncludes)
        .ok()?
        .parse()
        .ok()?
        .validate()
        .ok()?
        .layout(&BundledFont)
        .ok()?;
    Some(metric(pipeline.scenes()))
}

/// Panicking form of [`try_metric`] for inputs that must render.
pub fn example_metric<T>(path: &Path, metric: impl Fn(&[Scene]) -> T) -> T {
    try_metric(path, metric).unwrap_or_else(|| panic!("{} failed to render", path.display()))
}
