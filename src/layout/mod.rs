pub(crate) mod sequence;
pub mod text;
use crate::{Diagnostic, Point, Primitive, Scene};
pub(crate) fn arrow(
    scene: &mut Scene,
    from: Point,
    to: Point,
    dashed: bool,
) -> Result<(), Diagnostic> {
    scene.line(vec![from, to], dashed)?;
    head(scene, from, to, false)
}
/// A 14-unit ownership diamond at `tip`, pointing along the route toward `next`.
pub(crate) fn diamond(
    scene: &mut Scene,
    tip: Point,
    next: Point,
    filled: bool,
) -> Result<(), Diagnostic> {
    let dx = next.x - tip.x;
    let dy = next.y - tip.y;
    let length = dx.hypot(dy);
    if length <= 0.0 {
        return Ok(());
    }
    let ux = dx / length;
    let uy = dy / length;
    let at = |along: f64, across: f64| Point {
        x: tip.x + ux * along - uy * across,
        y: tip.y + uy * along + ux * across,
    };
    scene.push(Primitive::Polygon {
        points: vec![tip, at(7.0, 4.0), at(14.0, 0.0), at(7.0, -4.0)],
        fill: if filled {
            scene.presentation().line_color.clone()
        } else {
            scene.presentation().background_color.clone()
        },
    })
}
pub(crate) fn head(
    scene: &mut Scene,
    from: Point,
    to: Point,
    hollow: bool,
) -> Result<(), Diagnostic> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length < 0.01 {
        return Ok(());
    }
    let ux = dx / length;
    let uy = dy / length;
    scene.push(Primitive::Polygon {
        points: vec![
            to,
            Point {
                x: to.x - ux * 9.0 - uy * 4.5,
                y: to.y - uy * 9.0 + ux * 4.5,
            },
            Point {
                x: to.x - ux * 9.0 + uy * 4.5,
                y: to.y - uy * 9.0 - ux * 4.5,
            },
        ],
        fill: if hollow {
            scene.presentation().background_color.clone()
        } else {
            scene.presentation().line_color.clone()
        },
    })
}
/// Arrowhead at `tip` with the same geometry as [`head`], oriented along `tangent` instead of
/// a chord. Unused: the dot engine draws spline arrowheads with its own probed
/// constants in `layout::dot_engine::class` instead of these helpers.
#[allow(dead_code)]
pub(crate) fn head_tangent(
    scene: &mut Scene,
    tip: Point,
    tangent: Point,
    filled: bool,
) -> Result<(), Diagnostic> {
    let angle = tangent.y.atan2(tangent.x);
    let ux = angle.cos();
    let uy = angle.sin();
    scene.push(Primitive::Polygon {
        points: vec![
            tip,
            Point {
                x: tip.x - ux * 9.0 - uy * 4.5,
                y: tip.y - uy * 9.0 + ux * 4.5,
            },
            Point {
                x: tip.x - ux * 9.0 + uy * 4.5,
                y: tip.y - uy * 9.0 - ux * 4.5,
            },
        ],
        fill: if filled {
            scene.presentation().line_color.clone()
        } else {
            scene.presentation().background_color.clone()
        },
    })
}
/// Ownership diamond with the same geometry as [`diamond`], oriented along `tangent` instead
/// of a route chord. Unused: the dot engine draws spline diamonds with its own
/// probed constants in `layout::dot_engine::class` instead of these helpers.
#[allow(dead_code)]
pub(crate) fn diamond_tangent(
    scene: &mut Scene,
    tip: Point,
    tangent: Point,
    filled: bool,
) -> Result<(), Diagnostic> {
    let angle = tangent.y.atan2(tangent.x);
    let ux = angle.cos();
    let uy = angle.sin();
    let at = |along: f64, across: f64| Point {
        x: tip.x + ux * along - uy * across,
        y: tip.y + uy * along + ux * across,
    };
    scene.push(Primitive::Polygon {
        points: vec![tip, at(7.0, 4.0), at(14.0, 0.0), at(7.0, -4.0)],
        fill: if filled {
            scene.presentation().line_color.clone()
        } else {
            scene.presentation().background_color.clone()
        },
    })
}
pub(crate) mod activity;
pub(crate) mod c4;
pub(crate) mod component;
#[cfg(feature = "dot-engine")]
pub(crate) mod dot_engine;
pub(crate) mod font_metrics;
#[cfg(test)]
mod font_metrics_tests;
pub(crate) mod geometry;
pub(crate) mod graph;
pub(crate) mod graph_core;
pub(crate) mod graph_groups;
pub(crate) mod graph_label_clear;
pub(crate) mod graph_lanes;
pub(crate) mod graph_notes;
pub(crate) mod graph_rank;
pub(crate) mod graph_skip_cost;
pub(crate) mod object;
pub(crate) mod state;
pub(crate) mod tree;
pub(crate) mod usecase;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::scene::pt;
    use crate::{Limits, Presentation};

    fn scene() -> Scene {
        Scene::new(&Limits::default(), &Presentation::default())
    }

    fn polygon(scene: &Scene) -> Vec<Point> {
        match scene.primitives().first().expect("a polygon") {
            Primitive::Polygon { points, .. } => points.clone(),
            other => panic!("expected Polygon, got {other:?}"),
        }
    }

    fn assert_close(points: &[Point], expected: &[Point]) {
        assert_eq!(points.len(), expected.len());
        for (p, e) in points.iter().zip(expected) {
            assert!(
                (p.x - e.x).abs() < 1e-9 && (p.y - e.y).abs() < 1e-9,
                "expected {e:?}, got {p:?}"
            );
        }
    }

    #[test]
    fn head_tangent_matches_head_when_tangent_is_the_chord() {
        let from = pt(0.0, 0.0);
        let to = pt(30.0, 40.0);
        let mut chord = scene();
        head(&mut chord, from, to, false).unwrap();
        let mut tangent = scene();
        head_tangent(&mut tangent, to, pt(0.6, 0.8), true).unwrap();
        assert_close(&polygon(&chord), &polygon(&tangent));
    }

    #[test]
    fn diamond_tangent_matches_diamond_when_tangent_is_the_chord() {
        let tip = pt(5.0, 5.0);
        let mut chord = scene();
        diamond(&mut chord, tip, pt(35.0, 45.0), true).unwrap();
        let mut tangent = scene();
        diamond_tangent(&mut tangent, tip, pt(0.6, 0.8), true).unwrap();
        assert_close(&polygon(&chord), &polygon(&tangent));
    }

    #[test]
    fn head_tangent_rotates_polygon_with_tangent() {
        let tip = pt(10.0, 10.0);
        let mut axis = scene();
        head_tangent(&mut axis, tip, pt(1.0, 0.0), true).unwrap();
        let mut rotated = scene();
        head_tangent(&mut rotated, tip, pt(0.0, 1.0), true).unwrap();
        // Rotating the tangent 90 degrees counter-clockwise rotates the head: the corner
        // tip + (-9, 4.5) becomes tip + (-4.5, -9).
        assert_close(&polygon(&axis), &[tip, pt(1.0, 14.5), pt(1.0, 5.5)]);
        assert_close(&polygon(&rotated), &[tip, pt(5.5, 1.0), pt(14.5, 1.0)]);
    }

    #[test]
    fn diamond_tangent_rotates_polygon_with_tangent() {
        let tip = pt(10.0, 10.0);
        let mut axis = scene();
        diamond_tangent(&mut axis, tip, pt(1.0, 0.0), true).unwrap();
        let mut rotated = scene();
        diamond_tangent(&mut rotated, tip, pt(0.0, 1.0), true).unwrap();
        // Rotating the tangent 90 degrees counter-clockwise rotates the diamond: the corner
        // tip + (7, 4) becomes tip + (-4, 7).
        assert_close(
            &polygon(&axis),
            &[tip, pt(17.0, 14.0), pt(24.0, 10.0), pt(17.0, 6.0)],
        );
        assert_close(
            &polygon(&rotated),
            &[tip, pt(6.0, 17.0), pt(10.0, 24.0), pt(14.0, 17.0)],
        );
    }
}
