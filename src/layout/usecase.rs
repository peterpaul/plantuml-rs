use super::geometry::{Route, from_directed, from_grouped};
use super::graph_core::{AttachmentPolicy, GraphEdgeSpec, GraphGeometry, layout_geometry_directed};
use super::graph_groups::{GroupEdgeSpec, GroupSpec, layout_grouped};
use super::graph_notes;
use super::{head, text};
use crate::domain::scene::pt;
use crate::{
    Bounds, Diagnostic, DiagnosticCode, LayoutBackend, Limits, Owner, Primitive, Scene,
    TextMeasurer, UseCaseDiagram, UseCaseLinkKind as Link, UseCaseNodeKind as Kind,
};
/// Horizontal and vertical padding around a boundary label inside its header.
const BOUNDARY_HEADER_PAD: (f64, f64) = (8.0, 4.0);
/// Minimum boundary frame size, also used for an empty boundary.
const MIN_BOUNDARY: (f64, f64) = (120.0, 60.0);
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
    backend: LayoutBackend,
) -> Result<Scene, Diagnostic> {
    match backend {
        #[cfg(feature = "dot-engine")]
        LayoutBackend::GraphvizDot => {
            return crate::layout::dot_engine::usecase::layout(u, title, m, limits);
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
                Some(text::dimensions(&label_m, &l.label)?)
            },
            from_label_size: None,
            to_label_size: None,
            to_ranks_first: l.reversed_arrow,
        });
    }
    graph_notes::extend(&u.notes, &mut sizes, &mut policies, &mut specs, m)?;
    // Notes are top-level: they belong to no boundary.
    let mut node_group: Vec<Option<usize>> = u.nodes.iter().map(|n| n.boundary).collect();
    node_group.resize(sizes.len(), None);
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, y)
        })?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let (geometry, frames) = if u.boundaries.is_empty() {
        (
            layout_geometry_directed(&sizes, &specs, &policies, u.direction, pt(35.0, y), limits)?,
            Vec::new(),
        )
    } else {
        if u.direction != crate::GraphDirection::TopToBottom {
            return Err(Diagnostic::new(
                crate::DiagnosticCode::UnsupportedFeature,
                "left to right direction is unsupported with system boundaries",
            ));
        }
        let mut groups = Vec::with_capacity(u.boundaries.len());
        for boundary in &u.boundaries {
            let (w, h) = text::dimensions(m, &boundary.label)?;
            groups.push(GroupSpec {
                parent: None,
                header_size: (
                    w + 2.0 * BOUNDARY_HEADER_PAD.0,
                    h + 2.0 * BOUNDARY_HEADER_PAD.1,
                ),
                min_size: MIN_BOUNDARY,
            });
        }
        let group_edges: Vec<GroupEdgeSpec> = specs.iter().map(GroupEdgeSpec::from).collect();
        let (geometry, frames): (GraphGeometry, _) = layout_grouped(
            &sizes,
            &node_group,
            &groups,
            &group_edges,
            &policies,
            pt(35.0, y),
            limits,
        )?;
        (geometry, frames)
    };
    // Renderers consume the engine-neutral placement; notes keep the engine edge geometry.
    let placed = if frames.is_empty() {
        from_directed(&geometry)
    } else {
        from_grouped(&geometry, &frames)
    };
    for (k, (boundary, cluster)) in u.boundaries.iter().zip(&placed.clusters).enumerate() {
        scene.with_owner(Owner::Group(k), |scene| {
            scene.rect(cluster.bounds, "none", "system-boundary")?;
            text::draw(
                scene,
                m,
                &boundary.label,
                cluster.header.x + BOUNDARY_HEADER_PAD.0,
                cluster.header.y + BOUNDARY_HEADER_PAD.1,
            )
        })?;
    }
    // Routes are geometrically clear of nodes; drawing them first is presentation only.
    for (i, (l, edge)) in u.links.iter().zip(&placed.edges).enumerate() {
        let Route::Polyline(points) = &edge.route else {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "spline routes are not implemented",
            ));
        };
        let dashed = matches!(l.kind, Link::Dependency | Link::DashedUndirected);
        scene.with_owner(Owner::Edge(i), |scene| {
            scene.line(points.clone(), dashed)?;
            if !matches!(l.kind, Link::Association | Link::DashedUndirected) {
                let last = points.len() - 1;
                head(
                    scene,
                    points[last - 1],
                    points[last],
                    l.kind == Link::Generalization,
                )?;
            }
            Ok(())
        })?;
        if let Some(rect) = edge.label {
            scene.with_owner(Owner::EdgeLabel(i), |scene| {
                text::draw(scene, &label_m, &l.label, rect.x, rect.y)
            })?;
        }
    }
    for (id, (node, b)) in u.nodes.iter().zip(&placed.nodes).enumerate() {
        let cx = b.x + b.width / 2.0;
        scene.with_owner(Owner::Node(id), |scene| {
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
                        text::draw(scene, m, line, cx - lw / 2.0, top)?;
                        top += lh;
                    }
                }
                Kind::Actor => {
                    actor(scene, cx, b.y, &m.presentation.background_color)?;
                    let (w, _) = text::dimensions(m, &node.label)?;
                    text::draw(scene, m, &node.label, cx - w / 2.0, b.y + ACTOR_FIGURE)?;
                }
            }
            Ok(())
        })?;
    }
    graph_notes::draw(
        &mut scene,
        m,
        &u.notes,
        &placed.nodes[u.nodes.len()..],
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
