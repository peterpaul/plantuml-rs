use super::geometry::{Route, from_directed, from_grouped};
use super::graph_core::{AttachmentPolicy, GraphEdgeSpec, GraphGeometry, layout_geometry_directed};
use super::graph_groups::{GroupEdgeSpec, GroupSpec, layout_grouped};
use super::graph_notes;
use super::{head, text};
use crate::domain::scene::pt;
use crate::{
    Bounds, ComponentDiagram, ComponentLinkKind as Kind, ComponentNodeKind, Diagnostic,
    DiagnosticCode, LayoutBackend, Limits, Owner, Primitive, Scene, TextMeasurer,
};
const PAD: f64 = 14.0;
const ICON_WIDTH: f64 = 12.0;
const ICON_HEIGHT: f64 = 16.0;
/// Tabs protrude left of the icon body.
const TAB: f64 = 4.0;
/// Horizontal space reserved after the label: gap, tabs, icon body and right padding.
const ICON_RESERVE: f64 = 12.0 + TAB + ICON_WIDTH + 10.0;
/// Diameter of a lollipop interface circle; the node box is the circle's bounding square, so
/// Cardinal routes meet the circle boundary.
const INTERFACE_DIAMETER: f64 = 24.0;
/// Gap between an interface circle and its label.
const INTERFACE_GAP: f64 = 6.0;
/// Horizontal and vertical padding around a package label inside its header.
const PACKAGE_HEADER_PAD: (f64, f64) = (8.0, 4.0);
/// Minimum package frame size, also used for an empty package.
const MIN_PACKAGE: (f64, f64) = (80.0, 40.0);
pub(crate) fn layout(
    c: &ComponentDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
    backend: LayoutBackend,
) -> Result<Scene, Diagnostic> {
    match backend {
        #[cfg(feature = "dot-engine")]
        LayoutBackend::GraphvizDot => {
            return crate::layout::dot_engine::component::layout(c, title, m, limits);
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
    let mut sizes = Vec::with_capacity(c.nodes.len());
    for node in &c.nodes {
        if node.kind == ComponentNodeKind::Interface {
            sizes.push((INTERFACE_DIAMETER, INTERFACE_DIAMETER));
            continue;
        }
        let (mut w, mut caption_h) = (0.0, 0.0);
        if let Some(stereotype) = &node.stereotype {
            (w, caption_h) = text::dimensions(m, &format!("«{stereotype}»"))?;
        }
        let (label_w, h) = text::dimensions(m, &node.label)?;
        w = w.max(label_w);
        sizes.push((
            (PAD + w + ICON_RESERVE).max(90.0),
            caption_h + h.max(ICON_HEIGHT) + 20.0,
        ));
    }
    let mut specs = Vec::with_capacity(c.links.len());
    for l in &c.links {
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
            to_ranks_first: false,
        });
    }
    let mut policies: Vec<AttachmentPolicy> = c
        .nodes
        .iter()
        .map(|node| match node.kind {
            ComponentNodeKind::Component => AttachmentPolicy::Spread,
            ComponentNodeKind::Interface => AttachmentPolicy::Cardinal,
        })
        .collect();
    graph_notes::extend(&c.notes, &mut sizes, &mut policies, &mut specs, m)?;
    // Notes are top-level: they belong to no package.
    let mut node_group: Vec<Option<usize>> = c.nodes.iter().map(|n| n.package).collect();
    node_group.resize(sizes.len(), None);
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, y)
        })?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let (geometry, frames) = if c.packages.is_empty() {
        (
            layout_geometry_directed(&sizes, &specs, &policies, c.direction, pt(35.0, y), limits)?,
            Vec::new(),
        )
    } else {
        if c.direction != crate::GraphDirection::TopToBottom {
            return Err(Diagnostic::new(
                crate::DiagnosticCode::UnsupportedFeature,
                "left to right direction is unsupported with packages",
            ));
        }
        let mut groups = Vec::with_capacity(c.packages.len());
        for package in &c.packages {
            let (w, h) = text::dimensions(&text::bold(m), &package.label)?;
            groups.push(GroupSpec {
                parent: None,
                header_size: (
                    w + 2.0 * PACKAGE_HEADER_PAD.0,
                    h + 2.0 * PACKAGE_HEADER_PAD.1,
                ),
                min_size: MIN_PACKAGE,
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
    for (k, (package, cluster)) in c.packages.iter().zip(&placed.clusters).enumerate() {
        scene.with_owner(Owner::Group(k), |scene| {
            scene.package(cluster.bounds, cluster.header)?;
            text::draw(
                scene,
                &text::bold(m),
                &package.label,
                cluster.header.x + PACKAGE_HEADER_PAD.0,
                cluster.header.y + PACKAGE_HEADER_PAD.1,
            )
        })?;
    }
    // Routes are geometrically clear of nodes; drawing them first is presentation only.
    for (i, (l, edge)) in c.links.iter().zip(&placed.edges).enumerate() {
        let Route::Polyline(points) = &edge.route else {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "spline routes are not implemented",
            ));
        };
        let dashed = matches!(l.kind, Kind::Dependency | Kind::DashedUndirected);
        scene.with_owner(Owner::Edge(i), |scene| {
            scene.line(points.clone(), dashed)?;
            if matches!(l.kind, Kind::Directed | Kind::Dependency) {
                head(
                    scene,
                    points[points.len() - 2],
                    points[points.len() - 1],
                    false,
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
    for (id, (node, b)) in c.nodes.iter().zip(&placed.nodes).enumerate() {
        scene.with_owner(Owner::Node(id), |scene| {
            if node.kind == ComponentNodeKind::Interface {
                scene.push(Primitive::Ellipse {
                    bounds: *b,
                    fill: m.presentation.node_fill.clone(),
                })?;
                let (_, h) = text::dimensions(m, &node.label)?;
                let x = b.x + INTERFACE_DIAMETER + INTERFACE_GAP;
                text::draw(
                    scene,
                    m,
                    &node.label,
                    x,
                    b.y + (INTERFACE_DIAMETER - h) / 2.0,
                )?;
                return Ok(());
            }
            scene.node(*b, "component")?;
            let mut top = b.y + 10.0;
            if let Some(stereotype) = &node.stereotype {
                top +=
                    text::draw_centered(scene, m, &format!("«{stereotype}»"), b.x, b.width, top)?;
            }
            text::draw(scene, m, &node.label, b.x + PAD, top)?;
            // Standard component symbol: a body with two tabs, in the reserved header corner.
            let x = b.x + b.width - 10.0 - ICON_WIDTH;
            let y = top;
            let fill = m.presentation.node_fill.clone();
            let icon = |x, y, width, height| Bounds {
                x,
                y,
                width,
                height,
            };
            scene.rect(icon(x, y, ICON_WIDTH, ICON_HEIGHT), &fill, "component-icon")?;
            for offset in [3.0, 9.5] {
                scene.rect(
                    icon(x - TAB, y + offset, 2.0 * TAB, 3.5),
                    &fill,
                    "component-icon",
                )?;
            }
            Ok(())
        })?;
    }
    graph_notes::draw(
        &mut scene,
        m,
        &c.notes,
        &placed.nodes[c.nodes.len()..],
        &geometry.edges[c.links.len()..],
    )?;
    Ok(scene)
}
