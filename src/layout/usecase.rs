use super::graph_core::{AttachmentPolicy, GraphEdgeSpec, layout_geometry_directed};
use super::graph_notes;
use super::{head, text};
use crate::domain::scene::pt;
use crate::{
    Bounds, Diagnostic, Limits, Primitive, Scene, TextMeasurer, UseCaseDiagram,
    UseCaseLinkKind as Link, UseCaseNodeKind as Kind,
};
/// Horizontal and vertical padding of the text rectangle inscribed in a use-case ellipse.
const PAD_X: f64 = 12.0;
const PAD_Y: f64 = 6.0;
/// Stick figure height above an actor's label, and the minimum figure width.
pub(crate) const ACTOR_FIGURE: f64 = 56.0;
const ACTOR_MIN_WIDTH: f64 = 26.0;
const ACTOR_MARGIN: f64 = 8.0;
pub(crate) fn layout(
    u: &UseCaseDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let mut sizes = Vec::with_capacity(u.nodes.len());
    let mut policies = Vec::with_capacity(u.nodes.len());
    for node in &u.nodes {
        let (w, h) = text::dimensions(m, &node.label)?;
        match node.kind {
            Kind::UseCase => {
                // The padded text rectangle's corners lie on or inside the ellipse.
                let (pw, ph) = (w + 2.0 * PAD_X, h + 2.0 * PAD_Y);
                sizes.push((
                    (std::f64::consts::SQRT_2 * pw).max(80.0),
                    (std::f64::consts::SQRT_2 * ph).max(40.0),
                ));
                policies.push(AttachmentPolicy::Cardinal);
            }
            Kind::Actor => {
                sizes.push((w.max(ACTOR_MIN_WIDTH) + ACTOR_MARGIN, ACTOR_FIGURE + h));
                policies.push(AttachmentPolicy::Spread);
            }
        }
    }
    let mut specs = Vec::with_capacity(u.links.len());
    for l in &u.links {
        specs.push(GraphEdgeSpec {
            from: l.from,
            to: l.to,
            label_size: if l.label.is_empty() {
                None
            } else {
                Some(text::dimensions(m, &l.label)?)
            },
            from_label_size: None,
            to_label_size: None,
        });
    }
    graph_notes::extend(&u.notes, &mut sizes, &mut policies, &mut specs, m)?;
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        text::draw(&mut scene, m, title, 30.0, y)?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let geometry =
        layout_geometry_directed(&sizes, &specs, &policies, u.direction, pt(35.0, y), limits)?;
    // Routes are geometrically clear of nodes; drawing them first is presentation only.
    for (l, route) in u.links.iter().zip(&geometry.edges) {
        let points = &route.points;
        let dashed = matches!(l.kind, Link::Dependency | Link::DashedUndirected);
        scene.line(points.clone(), dashed)?;
        if !matches!(l.kind, Link::Association | Link::DashedUndirected) {
            let last = points.len() - 1;
            head(
                &mut scene,
                points[last - 1],
                points[last],
                l.kind == Link::Generalization,
            )?;
        }
        if let Some(rect) = route.label {
            text::draw(&mut scene, m, &l.label, rect.x, rect.y)?;
        }
    }
    for (node, b) in u.nodes.iter().zip(&geometry.nodes) {
        let cx = b.x + b.width / 2.0;
        match node.kind {
            Kind::UseCase => {
                scene.push(Primitive::Ellipse {
                    bounds: *b,
                    fill: m.presentation.node_fill.clone(),
                })?;
                // Center each line inside the ellipse.
                let (_, h) = text::dimensions(m, &node.label)?;
                let mut top = b.y + (b.height - h) / 2.0;
                for line in node.label.split('\n') {
                    let (lw, lh) = text::dimensions(m, line)?;
                    text::draw(&mut scene, m, line, cx - lw / 2.0, top)?;
                    top += lh;
                }
            }
            Kind::Actor => {
                actor(&mut scene, cx, b.y, &m.presentation.background_color)?;
                let (w, _) = text::dimensions(m, &node.label)?;
                text::draw(&mut scene, m, &node.label, cx - w / 2.0, b.y + ACTOR_FIGURE)?;
            }
        }
    }
    graph_notes::draw(
        &mut scene,
        m,
        &u.notes,
        &geometry.nodes[u.nodes.len()..],
        &geometry.edges[u.links.len()..],
    )?;
    Ok(scene)
}
/// Stick figure centered at `cx`, occupying `ACTOR_FIGURE` units below `top`.
fn actor(scene: &mut Scene, cx: f64, top: f64, fill: &str) -> Result<(), Diagnostic> {
    scene.push(Primitive::Ellipse {
        bounds: Bounds {
            x: cx - 8.0,
            y: top + 2.0,
            width: 16.0,
            height: 16.0,
        },
        fill: fill.into(),
    })?;
    scene.line(vec![pt(cx, top + 18.0), pt(cx, top + 36.0)], false)?;
    scene.line(
        vec![pt(cx - 13.0, top + 24.0), pt(cx + 13.0, top + 24.0)],
        false,
    )?;
    scene.line(
        vec![
            pt(cx - 12.0, top + 50.0),
            pt(cx, top + 36.0),
            pt(cx + 12.0, top + 50.0),
        ],
        false,
    )
}
