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
pub(crate) mod activity;
pub(crate) mod c4;
pub(crate) mod component;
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
