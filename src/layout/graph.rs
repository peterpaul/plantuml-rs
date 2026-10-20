use super::graph_core::{GraphEdgeSpec, layout_geometry};
use super::{head, text};
use crate::domain::scene::pt;
use crate::{ClassDiagram, Diagnostic, Limits, RelationKind, Scene, TextMeasurer};
pub(crate) fn layout(
    c: &ClassDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let mut sizes = Vec::with_capacity(c.nodes.len());
    let mut header_heights = Vec::with_capacity(c.nodes.len());
    for node in &c.nodes {
        let label = if node.interface {
            format!("«interface»\n{}", node.label)
        } else {
            node.label.clone()
        };
        let (w, h) = text::dimensions(m, &label)?;
        header_heights.push(h + 20.0);
        let mut width = w;
        let mut height = h + 20.0;
        for member in &node.members {
            let (w, h) = text::dimensions(m, member)?;
            width = width.max(w);
            height += h + 4.0;
        }
        sizes.push((
            width.max(70.0) + 28.0,
            height + if node.members.is_empty() { 0.0 } else { 12.0 },
        ));
    }
    let mut specs = Vec::with_capacity(c.relations.len());
    for e in &c.relations {
        let size = |text: Option<&str>| text.map(|t| text::dimensions(m, t)).transpose();
        specs.push(GraphEdgeSpec {
            from: e.from,
            to: e.to,
            label_size: size((!e.label.is_empty()).then_some(e.label.as_str()))?,
            from_label_size: size(e.from_cardinality.as_deref())?,
            to_label_size: size(e.to_cardinality.as_deref())?,
        });
    }
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        text::draw(&mut scene, m, title, 30.0, y)?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let geometry = layout_geometry(&sizes, &specs, pt(35.0, y), limits)?;
    let bounds = geometry.nodes;
    // Edges first, then opaque nodes keep routes out of node interiors.
    for (e, route) in c.relations.iter().zip(geometry.edges) {
        let points = route.points;
        let dashed = matches!(e.kind, RelationKind::Dependency | RelationKind::Realization);
        scene.line(points.clone(), dashed)?;
        match e.kind {
            RelationKind::Composition | RelationKind::Aggregation => {
                let tip = points[0];
                let next = points[1];
                let dx = next.x - tip.x;
                let dy = next.y - tip.y;
                let length = dx.hypot(dy);
                if length > 0.0 {
                    let ux = dx / length;
                    let uy = dy / length;
                    scene.push(crate::Primitive::Polygon {
                        points: vec![
                            tip,
                            pt(tip.x + ux * 7.0 - uy * 4.0, tip.y + uy * 7.0 + ux * 4.0),
                            pt(tip.x + ux * 14.0, tip.y + uy * 14.0),
                            pt(tip.x + ux * 7.0 + uy * 4.0, tip.y + uy * 7.0 - ux * 4.0),
                        ],
                        fill: if e.kind == RelationKind::Composition {
                            m.presentation.line_color.clone()
                        } else {
                            m.presentation.background_color.clone()
                        },
                    })?;
                }
            }
            RelationKind::Undirected => {}
            _ => head(
                &mut scene,
                points[points.len() - 2],
                points[points.len() - 1],
                matches!(
                    e.kind,
                    RelationKind::Inheritance | RelationKind::Realization
                ),
            )?,
        }
        for (text, rect) in [
            (e.from_cardinality.as_deref(), route.from_label),
            (e.to_cardinality.as_deref(), route.to_label),
            (Some(e.label.as_str()), route.label),
        ] {
            if let (Some(text), Some(rect)) = (text, rect) {
                text::draw(&mut scene, m, text, rect.x, rect.y)?;
            }
        }
    }
    for (id, node) in c.nodes.iter().enumerate() {
        let b = bounds[id];
        scene.node(b, "class")?;
        let label = if node.interface {
            format!("«interface»\n{}", node.label)
        } else {
            node.label.clone()
        };
        text::draw(&mut scene, m, &label, b.x + 14.0, b.y + 10.0)?;
        if !node.members.is_empty() {
            let mut y = b.y + header_heights[id];
            scene.line(vec![pt(b.x, y), pt(b.x + b.width, y)], false)?;
            y += 6.0;
            for member in &node.members {
                text::draw(&mut scene, m, member, b.x + 14.0, y)?;
                y += text::dimensions(m, member)?.1 + 4.0;
            }
        }
    }
    Ok(scene)
}
