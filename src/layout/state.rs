use super::graph_core::{GraphEdgeSpec, layout_geometry};
use super::{head, text};
use crate::domain::scene::pt;
use crate::{
    Bounds, Diagnostic, Limits, Primitive, Scene, StateDiagram, StateNodeKind, TextMeasurer,
};
const INITIAL: f64 = 18.0;
const FINAL: f64 = 22.0;
pub(crate) fn layout(
    s: &StateDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let mut sizes = Vec::with_capacity(s.nodes.len());
    let mut headers = Vec::with_capacity(s.nodes.len());
    for node in &s.nodes {
        let StateNodeKind::Simple {
            label,
            descriptions,
        } = &node.kind
        else {
            let d = if matches!(node.kind, StateNodeKind::Initial) {
                INITIAL
            } else {
                FINAL
            };
            sizes.push((d, d));
            headers.push(0.0);
            continue;
        };
        let (mut width, h) = text::dimensions(m, label)?;
        let header = h + 16.0;
        let mut height = header;
        if !descriptions.is_empty() {
            height += 14.0;
            for d in descriptions {
                let (w, h) = text::dimensions(m, &d.text)?;
                width = width.max(w);
                height += h;
            }
        }
        sizes.push((width.max(40.0) + 28.0, height));
        headers.push(header);
    }
    let mut specs = Vec::with_capacity(s.transitions.len());
    for t in &s.transitions {
        specs.push(GraphEdgeSpec {
            from: t.from,
            to: t.to,
            label_size: if t.label.is_empty() {
                None
            } else {
                Some(text::dimensions(m, &t.label)?)
            },
            from_label_size: None,
            to_label_size: None,
        });
    }
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        text::draw(&mut scene, m, title, 30.0, y)?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let geometry = layout_geometry(&sizes, &specs, pt(35.0, y), limits)?;
    // Routes are geometrically clear of nodes; drawing them first is presentation only.
    for (t, route) in s.transitions.iter().zip(&geometry.edges) {
        let points = &route.points;
        scene.line(points.clone(), false)?;
        head(
            &mut scene,
            points[points.len() - 2],
            points[points.len() - 1],
            false,
        )?;
        if let Some(rect) = route.label {
            text::draw(&mut scene, m, &t.label, rect.x, rect.y)?;
        }
    }
    let line = m.presentation.line_color.clone();
    for (id, node) in s.nodes.iter().enumerate() {
        let b = geometry.nodes[id];
        match &node.kind {
            StateNodeKind::Initial => scene.push(Primitive::Ellipse {
                bounds: b,
                fill: line.clone(),
            })?,
            StateNodeKind::Final => {
                scene.push(Primitive::Ellipse {
                    bounds: b,
                    fill: m.presentation.background_color.clone(),
                })?;
                scene.push(Primitive::Ellipse {
                    bounds: Bounds {
                        x: b.x + 5.0,
                        y: b.y + 5.0,
                        width: b.width - 10.0,
                        height: b.height - 10.0,
                    },
                    fill: line.clone(),
                })?;
            }
            StateNodeKind::Simple {
                label,
                descriptions,
            } => {
                scene.push(Primitive::RoundedRect {
                    bounds: b,
                    fill: m.presentation.node_fill.clone(),
                    role: "state".into(),
                    radius: 10.0,
                })?;
                text::draw(&mut scene, m, label, b.x + 14.0, b.y + 8.0)?;
                if !descriptions.is_empty() {
                    let mut y = b.y + headers[id];
                    scene.line(vec![pt(b.x, y), pt(b.x + b.width, y)], false)?;
                    y += 7.0;
                    for d in descriptions {
                        text::draw(&mut scene, m, &d.text, b.x + 14.0, y)?;
                        y += text::dimensions(m, &d.text)?.1;
                    }
                }
            }
        }
    }
    Ok(scene)
}
