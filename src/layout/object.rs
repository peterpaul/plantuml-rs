use super::geometry::{Route, from_directed};
use super::graph_core::{AttachmentPolicy, GraphEdgeSpec, layout_geometry_directed};
use super::graph_notes;
use super::{diamond, head, text};
use crate::domain::scene::pt;
use crate::{
    Diagnostic, DiagnosticCode, EdgeEnd, LayoutBackend, Limits, ObjectDiagram,
    ObjectLinkKind as Kind, Owner, Scene, TextMeasurer,
};
const PAD: f64 = 14.0;
/// Underlines sit this far below each header baseline.
const UNDERLINE: f64 = 2.0;
/// Space between a map's key column and its value column.
const GAP: f64 = 12.0;

/// Measured map body: key column width and each row's height, in source order.
struct Table {
    key_width: f64,
    rows: Vec<f64>,
}
pub(crate) fn layout(
    o: &ObjectDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
    backend: LayoutBackend,
) -> Result<Scene, Diagnostic> {
    match backend {
        #[cfg(feature = "dot-engine")]
        LayoutBackend::GraphvizDot => {
            return crate::layout::dot_engine::object::layout(o, title, m, limits);
        }
        // Unreachable: `Pipeline::new` rejects `GraphvizDot` without the feature.
        #[cfg(not(feature = "dot-engine"))]
        LayoutBackend::GraphvizDot => {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "dot-engine layout backend is not compiled in; rebuild with --features dot-engine",
            ));
        }
        LayoutBackend::Orthogonal => {}
    }
    let label_m = m.role(13.0);
    let mut sizes = Vec::with_capacity(o.nodes.len());
    let mut headers = Vec::with_capacity(o.nodes.len());
    let mut tables = Vec::with_capacity(o.nodes.len());
    for node in &o.nodes {
        let (mut width, mut h) = text::dimensions(m, &node.label)?;
        if let Some(stereotype) = &node.stereotype {
            let (w, caption_h) = text::dimensions(m, &format!("«{stereotype}»"))?;
            width = width.max(w);
            h += caption_h;
        }
        let header = h + 20.0;
        let mut height = header;
        if !node.fields.is_empty() {
            height += 12.0;
            for f in &node.fields {
                let (w, h) = text::dimensions(m, &f.text)?;
                width = width.max(w);
                height += h;
            }
        }
        let mut table = None;
        if !node.entries.is_empty() {
            let mut key_width: f64 = 0.0;
            let mut value_width: f64 = 0.0;
            let mut rows = Vec::with_capacity(node.entries.len());
            for e in &node.entries {
                let (kw, kh) = text::dimensions(m, &e.key)?;
                let (vw, vh) = text::dimensions(m, &e.value)?;
                key_width = key_width.max(kw);
                value_width = value_width.max(vw);
                rows.push(kh.max(vh));
            }
            width = width.max(key_width + GAP + value_width);
            height += 12.0 + rows.iter().sum::<f64>();
            table = Some(Table { key_width, rows });
        }
        sizes.push((width.max(70.0) + 2.0 * PAD, height));
        headers.push(header);
        tables.push(table);
    }
    let mut specs = Vec::with_capacity(o.links.len());
    for l in &o.links {
        let size = |t: Option<&str>| t.map(|t| text::dimensions(&label_m, t)).transpose();
        specs.push(GraphEdgeSpec {
            from: l.from,
            to: l.to,
            label_size: size((!l.label.is_empty()).then_some(l.label.as_str()))?,
            from_label_size: size(l.from_cardinality.as_deref())?,
            to_label_size: size(l.to_cardinality.as_deref())?,
            to_ranks_first: l.reversed_arrow,
        });
    }
    let mut policies = vec![AttachmentPolicy::Spread; sizes.len()];
    graph_notes::extend(&o.notes, &mut sizes, &mut policies, &mut specs, m)?;
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, y)
        })?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let geometry =
        layout_geometry_directed(&sizes, &specs, &policies, o.direction, pt(35.0, y), limits)?;
    // Renderers consume the engine-neutral placement; notes keep the engine edge geometry.
    let placed = from_directed(&geometry);
    // Routes are geometrically clear of nodes; drawing them first is presentation only.
    for (i, (l, edge)) in o.links.iter().zip(&placed.edges).enumerate() {
        let Route::Polyline(points) = &edge.route else {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "spline routes are not implemented",
            ));
        };
        let dashed = matches!(l.kind, Kind::Dependency | Kind::DashedAssociation);
        scene.with_owner(Owner::Edge(i), |scene| {
            scene.line(points.clone(), dashed)?;
            let last = points.len() - 1;
            match l.kind {
                Kind::Directed | Kind::Dependency => {
                    head(scene, points[last - 1], points[last], false)?
                }
                Kind::Composition | Kind::Aggregation => {
                    diamond(scene, points[0], points[1], l.kind == Kind::Composition)?
                }
                Kind::Association | Kind::DashedAssociation => {}
            }
            Ok(())
        })?;
        for (text, rect, owner) in [
            (
                l.from_cardinality.as_deref(),
                edge.from_label,
                Owner::EndpointLabel {
                    edge: i,
                    end: EdgeEnd::Source,
                    node: Some(l.from),
                },
            ),
            (
                l.to_cardinality.as_deref(),
                edge.to_label,
                Owner::EndpointLabel {
                    edge: i,
                    end: EdgeEnd::Target,
                    node: Some(l.to),
                },
            ),
            (Some(l.label.as_str()), edge.label, Owner::EdgeLabel(i)),
        ] {
            if let (Some(text), Some(rect)) = (text, rect) {
                scene.with_owner(owner, |scene| {
                    text::draw(scene, &label_m, text, rect.x, rect.y)
                })?;
            }
        }
    }
    for (id, node) in o.nodes.iter().enumerate() {
        let b = placed.nodes[id];
        scene.with_owner(Owner::Node(id), |scene| {
            scene.node(b, "object")?;
            // Each measured header line is underlined; fields are not.
            let mut y = b.y + 10.0;
            if let Some(stereotype) = &node.stereotype {
                y += text::draw_centered(scene, m, &format!("«{stereotype}»"), b.x, b.width, y)?;
            }
            for line in node.label.split('\n') {
                let metrics = text::measure(m, line)?;
                text::draw(scene, m, line, b.x + PAD, y)?;
                let base = y + metrics.ascent + UNDERLINE;
                if metrics.width > 0.0 {
                    scene.line(
                        vec![pt(b.x + PAD, base), pt(b.x + PAD + metrics.width, base)],
                        false,
                    )?;
                }
                y += metrics.ascent + metrics.descent + 4.0;
            }
            if !node.fields.is_empty() {
                let mut y = b.y + headers[id];
                scene.line(vec![pt(b.x, y), pt(b.x + b.width, y)], false)?;
                y += 6.0;
                for f in &node.fields {
                    text::draw(scene, m, &f.text, b.x + PAD, y)?;
                    y += text::dimensions(m, &f.text)?.1;
                }
            }
            if let Some(table) = &tables[id] {
                // Map rows: key at the left padding, value after the key column, one divider.
                let top = b.y + headers[id];
                scene.line(vec![pt(b.x, top), pt(b.x + b.width, top)], false)?;
                let value_x = b.x + PAD + table.key_width + GAP;
                let mut y = top + 6.0;
                for (entry, row) in node.entries.iter().zip(&table.rows) {
                    text::draw(scene, m, &entry.key, b.x + PAD, y)?;
                    text::draw(scene, m, &entry.value, value_x, y)?;
                    y += row;
                }
                let divider = b.x + PAD + table.key_width + GAP / 2.0;
                scene.line(vec![pt(divider, top), pt(divider, y)], false)?;
            }
            Ok(())
        })?;
    }
    graph_notes::draw(
        &mut scene,
        m,
        &o.notes,
        &placed.nodes[o.nodes.len()..],
        &geometry.edges[o.links.len()..],
    )?;
    Ok(scene)
}
