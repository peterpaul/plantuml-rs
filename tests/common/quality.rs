//! Layout-quality metrics over scene geometry (test side only).
//!
//! Definitions follow `docs/superpowers/plans/2026-12-16-layout-quality.md` section 1. Every
//! metric works on `edge_routes` (see `common::crossings`) or on `Scene::bounds()`, and is
//! summed over the scenes of a diagram unless stated. Iteration is by index only.
#![allow(dead_code)]
use super::crossings::{
    edge_routes, example_metric, example_path, scene_crossings, scene_overlap, try_metric,
};
use plantuml_rs::*;
use std::path::Path;

/// Tolerance for comparing points and directions.
const EPS: f64 = 1e-6;

/// Quality values of one diagram (all scenes).
#[derive(Clone, Debug, PartialEq)]
pub struct Quality {
    pub crossings: usize,
    pub overlap: f64,
    pub bends: usize,
    pub surface: f64,
    /// Height over width of the first scene only; report only, never ratcheted.
    pub aspect: f64,
    pub length: f64,
    pub scenes: usize,
}

fn distance(a: Point, b: Point) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

/// Bends of one route: 90-degree corners count 1, exact reversals count 2, and zero-length
/// segments are dropped first. Routes with fewer than three distinct points have none.
pub fn route_bends(points: &[Point]) -> usize {
    let mut kept: Vec<Point> = Vec::with_capacity(points.len());
    for &p in points {
        match kept.last() {
            Some(&q) if distance(q, p) < EPS => {}
            _ => kept.push(p),
        }
    }
    let mut bends = 0;
    for w in kept.windows(3) {
        let (a, b, c) = (w[0], w[1], w[2]);
        let (l1, l2) = (distance(a, b), distance(b, c));
        let dot = ((b.x - a.x) * (c.x - b.x) + (b.y - a.y) * (c.y - b.y)) / (l1 * l2);
        if dot > 1.0 - EPS {
            // Same direction: straight through.
        } else if dot < -1.0 + EPS {
            bends += 2;
        } else {
            bends += 1;
        }
    }
    bends
}

/// Total bends of a set of routes.
pub fn count_bends(routes: &[Vec<Point>]) -> usize {
    routes.iter().map(|r| route_bends(r)).sum()
}

/// Sum of Euclidean segment lengths of one route (zero-length segments add nothing).
pub fn route_length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| distance(w[0], w[1])).sum()
}

/// Total route length of a set of routes.
pub fn total_length(routes: &[Vec<Point>]) -> f64 {
    routes.iter().map(|r| route_length(r)).sum()
}

/// Canvas area of one scene, including the scene's origin and margin, as `Scene::bounds()`.
pub fn scene_surface(scene: &Scene) -> f64 {
    let b = scene.bounds();
    b.width * b.height
}

/// Height over width of one scene canvas.
pub fn scene_aspect(scene: &Scene) -> f64 {
    let b = scene.bounds();
    b.height / b.width
}

/// All metrics of a diagram. Aspect is taken from the first scene; an empty slice gives 0.
pub fn quality(scenes: &[Scene]) -> Quality {
    let mut bends = 0;
    let mut length = 0.0;
    let mut surface = 0.0;
    for scene in scenes {
        let routes: Vec<Vec<Point>> = edge_routes(scene);
        bends += count_bends(&routes);
        length += total_length(&routes);
        surface += scene_surface(scene);
    }
    Quality {
        crossings: scene_crossings(scenes),
        overlap: scene_overlap(scenes),
        bends,
        surface,
        aspect: scenes.first().map_or(0.0, scene_aspect),
        length,
        scenes: scenes.len(),
    }
}

/// Measured quality of `examples/diagrams/<name>.puml`.
pub fn example_quality(name: &str) -> Quality {
    example_metric(&example_path(name), quality)
}

/// Measured quality of a repository-relative `.puml` file, or `None` when any pipeline stage
/// returns an error.
pub fn fixture_quality(rel_path: &str) -> Option<Quality> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel_path);
    try_metric(&path, quality)
}
