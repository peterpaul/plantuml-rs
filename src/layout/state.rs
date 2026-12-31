use super::geometry::{Route, from_directed, from_grouped};
use super::graph_core::{AttachmentPolicy, GraphEdgeSpec, layout_geometry_directed};
use super::graph_groups::{GroupEdgeSpec, GroupGeometry, GroupSpec, layout_grouped};
use super::graph_notes;
use super::{head, text};
use crate::domain::scene::pt;
use crate::{
    Bounds, Diagnostic, DiagnosticCode, GraphDirection, LayoutBackend, Limits, Owner, Point,
    Primitive, Scene, StateDiagram, StateNodeKind, TextMeasurer,
};
const INITIAL: f64 = 18.0;
const FINAL: f64 = 22.0;
/// Decision diamond size, matching the activity decision minimum for an unlabeled node.
const CHOICE: (f64, f64) = (90.0, 64.0);
/// Fork and join bar size.
const BAR: (f64, f64) = (80.0, 8.0);
/// Minimum size of a composite state frame, including an empty one.
const COMPOSITE_MIN: (f64, f64) = (96.0, 48.0);
/// Moves a route's end onto the diamond outline of a choice node. Routes leave the node's
/// rectangle envelope along axis-aligned segments; the end point slides along that segment
/// to where the diamond edge crosses it, so the segment stays outside the diamond.
fn clip_to_diamond(points: &mut [Point], end: usize, neighbor: usize, b: Bounds) {
    let (cx, cy) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    let (a, h) = (b.width / 2.0, b.height / 2.0);
    let (p, q) = (points[end], points[neighbor]);
    if (p.x - q.x).abs() < 1e-9 {
        let d = (p.x - cx).abs() / a;
        let y = if p.y <= cy {
            cy - h * (1.0 - d)
        } else {
            cy + h * (1.0 - d)
        };
        points[end] = pt(p.x, y);
    } else if (p.y - q.y).abs() < 1e-9 {
        let d = (p.y - cy).abs() / h;
        let x = if p.x <= cx {
            cx - a * (1.0 - d)
        } else {
            cx + a * (1.0 - d)
        };
        points[end] = pt(x, p.y);
    }
}

/// Lays out a diagram with composite states through the shared compound engine. Each node
/// belongs to its composite (or none); note nodes added after the states stay at block level.
fn composite_layout(
    s: &StateDiagram,
    sizes: &[(f64, f64)],
    specs: &[GraphEdgeSpec],
    policies: &[AttachmentPolicy],
    m: &text::TextLayout<'_, impl TextMeasurer>,
    origin: Point,
    limits: &Limits,
) -> Result<(super::graph_core::GraphGeometry, Vec<GroupGeometry>), Diagnostic> {
    if s.direction != GraphDirection::TopToBottom {
        return Err(Diagnostic::new(
            crate::DiagnosticCode::UnsupportedFeature,
            "left to right direction with composite states is not implemented",
        ));
    }
    let mut groups = Vec::with_capacity(s.composites.len());
    for composite in &s.composites {
        let (w, h) = text::dimensions(m, &composite.label)?;
        groups.push(GroupSpec {
            parent: composite.parent,
            header_size: (w + 28.0, h + 16.0),
            min_size: COMPOSITE_MIN,
        });
    }
    let node_group: Vec<Option<usize>> = (0..sizes.len())
        .map(|id| s.nodes.get(id).and_then(|n| n.composite))
        .collect();
    let edges: Vec<GroupEdgeSpec> = specs.iter().map(GroupEdgeSpec::from).collect();
    layout_grouped(
        sizes,
        &node_group,
        &groups,
        &edges,
        policies,
        origin,
        limits,
    )
}

pub(crate) fn layout(
    s: &StateDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
    backend: LayoutBackend,
) -> Result<Scene, Diagnostic> {
    match backend {
        #[cfg(feature = "dot-engine")]
        LayoutBackend::GraphvizDot => {
            return crate::layout::dot_engine::state::layout(s, title, m, limits);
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
    let mut sizes = Vec::with_capacity(s.nodes.len());
    let mut headers = Vec::with_capacity(s.nodes.len());
    for node in &s.nodes {
        let StateNodeKind::Simple {
            label,
            descriptions,
        } = &node.kind
        else {
            let size = match node.kind {
                StateNodeKind::Initial => (INITIAL, INITIAL),
                StateNodeKind::Final | StateNodeKind::End => (FINAL, FINAL),
                StateNodeKind::Choice => CHOICE,
                StateNodeKind::Fork | StateNodeKind::Join => BAR,
                StateNodeKind::Simple { .. } => unreachable!("simple states return above"),
            };
            sizes.push(size);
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
                Some(text::dimensions(&label_m, &t.label)?)
            },
            from_label_size: None,
            to_label_size: None,
            to_ranks_first: false,
        });
    }
    let mut policies = vec![AttachmentPolicy::Spread; sizes.len()];
    graph_notes::extend(&s.notes, &mut sizes, &mut policies, &mut specs, m)?;
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, y)
        })?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let (geometry, frames) = if s.composites.is_empty() {
        let geometry =
            layout_geometry_directed(&sizes, &specs, &policies, s.direction, pt(35.0, y), limits)?;
        (geometry, Vec::new())
    } else {
        composite_layout(s, &sizes, &specs, &policies, m, pt(35.0, y), limits)?
    };
    // Renderers consume the engine-neutral placement; notes keep the engine edge geometry.
    let mut placed = if frames.is_empty() {
        from_directed(&geometry)
    } else {
        from_grouped(&geometry, &frames)
    };
    for (k, (cluster, composite)) in placed.clusters.iter().zip(&s.composites).enumerate() {
        scene.with_owner(Owner::Group(k), |scene| {
            scene.push(Primitive::Rect {
                bounds: cluster.bounds,
                fill: m.presentation.background_color.clone(),
                role: "state-composite".into(),
            })?;
            text::draw(
                scene,
                m,
                &composite.label,
                cluster.header.x + 14.0,
                cluster.header.y + 8.0,
            )
        })?;
    }
    let boxes = placed.nodes.clone();
    for (t, edge) in s.transitions.iter().zip(&mut placed.edges) {
        // Choice diamonds clip axis-aligned routes; spline routes are rejected before drawing.
        let Route::Polyline(points) = &mut edge.route else {
            continue;
        };
        let last = points.len() - 1;
        if matches!(s.nodes[t.from].kind, StateNodeKind::Choice) {
            clip_to_diamond(points, 0, 1, boxes[t.from]);
        }
        if matches!(s.nodes[t.to].kind, StateNodeKind::Choice) {
            clip_to_diamond(points, last, last - 1, boxes[t.to]);
        }
    }
    // Routes are geometrically clear of nodes; drawing them first is presentation only.
    for (i, (t, edge)) in s.transitions.iter().zip(&placed.edges).enumerate() {
        let Route::Polyline(points) = &edge.route else {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "spline routes are not implemented",
            ));
        };
        scene.with_owner(Owner::Edge(i), |scene| {
            scene.line(points.clone(), false)?;
            head(
                scene,
                points[points.len() - 2],
                points[points.len() - 1],
                false,
            )
        })?;
        if let Some(rect) = edge.label {
            scene.with_owner(Owner::EdgeLabel(i), |scene| {
                text::draw(scene, &label_m, &t.label, rect.x, rect.y)
            })?;
        }
    }
    let line = m.presentation.line_color.clone();
    for (id, node) in s.nodes.iter().enumerate() {
        let b = placed.nodes[id];
        scene.with_owner(Owner::Node(id), |scene| {
            match &node.kind {
                StateNodeKind::Initial => scene.push(Primitive::Ellipse {
                    bounds: b,
                    fill: line.clone(),
                })?,
                StateNodeKind::Choice => scene.push(Primitive::Polygon {
                    points: vec![
                        pt(b.x + b.width / 2.0, b.y),
                        pt(b.x + b.width, b.y + b.height / 2.0),
                        pt(b.x + b.width / 2.0, b.y + b.height),
                        pt(b.x, b.y + b.height / 2.0),
                    ],
                    fill: m.presentation.node_fill.clone(),
                })?,
                StateNodeKind::Fork | StateNodeKind::Join => scene.push(Primitive::Rect {
                    bounds: b,
                    fill: line.clone(),
                    role: "state-bar".into(),
                })?,
                StateNodeKind::Final | StateNodeKind::End => {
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
                    text::draw(scene, m, label, b.x + 14.0, b.y + 8.0)?;
                    if !descriptions.is_empty() {
                        let mut y = b.y + headers[id];
                        scene.line(vec![pt(b.x, y), pt(b.x + b.width, y)], false)?;
                        y += 7.0;
                        for d in descriptions {
                            text::draw(scene, m, &d.text, b.x + 14.0, y)?;
                            y += text::dimensions(m, &d.text)?.1;
                        }
                    }
                }
            }
            Ok(())
        })?;
    }
    graph_notes::draw(
        &mut scene,
        m,
        &s.notes,
        &placed.nodes[s.nodes.len()..],
        &geometry.edges[s.transitions.len()..],
    )?;
    Ok(scene)
}
