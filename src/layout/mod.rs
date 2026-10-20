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
pub(crate) mod component;
pub(crate) mod graph;
pub(crate) mod graph_core;
pub(crate) mod graph_lanes;
pub(crate) mod graph_rank;
pub(crate) mod state;
pub(crate) mod tree;
