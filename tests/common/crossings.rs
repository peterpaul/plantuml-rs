//! Edge-crossing metric over scene geometry.
//!
//! Definition: an edge route is a `Primitive::Polyline` that is either at least three points
//! long or is a two-point line whose endpoint is the tip of the immediately following arrowhead
//! `Primitive::Polygon`. Closed polylines (boundary and legend frames) and open chevron arrowheads
//! (three points whose middle point is the end of the preceding route) are excluded. Node boxes,
//! arrowheads, labels, frames, lifelines and separators are therefore never edges. The crossing count is the number of pairs of straight segments
//! belonging to two different edge routes that cross properly: the interiors meet at a single
//! point and neither segment's endpoint lies on the other segment. Shared endpoints, collinear
//! overlaps and T-touches are not counted. Self-crossings of one route are not counted.
//! The enumeration is iterative over indices, so the result is deterministic.
#![allow(dead_code)]
use plantuml_rs::*;

const EPS: f64 = 1e-6;

/// Extract the routed edge polylines of a scene in primitive order.
pub fn edge_routes(scene: &Scene) -> Vec<Vec<Point>> {
    let prims = scene.primitives();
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
            _ => false,
        };
        if points.len() >= 3 || arrow_tip {
            routes.push(points.clone());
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
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("examples/diagrams")
        .join(format!("{name}.puml"));
    let source = std::fs::read_to_string(&path).unwrap();
    let pipeline = Pipeline::new(vec![SourceDocument::new(name, source)], Options::default())
        .unwrap()
        .preprocess(&plantuml_rs::adapters::memory::DenyIncludes)
        .unwrap()
        .parse()
        .unwrap()
        .validate()
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    scene_crossings(pipeline.scenes())
}
