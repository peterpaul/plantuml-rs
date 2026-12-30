use super::geometry::{Route, from_directed, from_grouped};
use super::graph_core::{AttachmentPolicy, GraphEdgeSpec, GraphGeometry, layout_geometry_directed};
use super::graph_groups::{GroupEdgeSpec, GroupSpec, layout_grouped};
use super::graph_notes;
use super::{diamond, head, text};
use crate::domain::model::{Visibility, split_visibility};
use crate::domain::scene::pt;
use crate::domain::scene::{FontStyle, FontWeight};
use crate::{
    Bounds, ClassDiagram, ClassKind, Diagnostic, DiagnosticCode, EdgeEnd, GraphDirection,
    LayoutBackend, Limits, Owner, Primitive, RelationKind, Scene, TextMeasurer,
};
use text::Run;
/// Width of the visibility icon column, added to every member row when any member has a sign.
/// PlantUML 1.2026.10 puts member text 14 units further right in such a compartment.
const ICON_COLUMN: f64 = 14.0;
/// Left pad of a class member row inside the box (ours; the jar uses 6).
const ROW_PAD: f64 = 14.0;
/// Horizontal and vertical padding around a package label inside its header.
const PACKAGE_HEADER_PAD: (f64, f64) = (8.0, 4.0);
/// Minimum package frame size, also used for an empty package.
const MIN_PACKAGE: (f64, f64) = (80.0, 40.0);
pub(crate) fn layout(
    c: &ClassDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
    backend: LayoutBackend,
) -> Result<Scene, Diagnostic> {
    match backend {
        #[cfg(feature = "dot-engine")]
        LayoutBackend::GraphvizDot => {
            return crate::layout::dot_engine::class::layout(c, title, m, limits);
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
    let mut sizes = Vec::with_capacity(c.nodes.len());
    let mut header_heights = Vec::with_capacity(c.nodes.len());
    for node in &c.nodes {
        let (w, h) = header_size(m, node)?;
        header_heights.push(h + 20.0);
        let mut width = w;
        let mut height = h + 20.0;
        let column = if members_have_signs(node) {
            ICON_COLUMN
        } else {
            0.0
        };
        for member in &node.members {
            let (_, text) = member_parts(node, member);
            let (w, h) = text::dimensions(m, text)?;
            width = width.max(w + column);
            height += h + 4.0;
        }
        sizes.push((
            width.max(70.0) + 28.0,
            height + if node.members.is_empty() { 0.0 } else { 12.0 },
        ));
    }
    let mut specs = Vec::with_capacity(c.relations.len());
    let label_m = m.role(13.0);
    for e in &c.relations {
        let size = |text: Option<&str>| text.map(|t| text::dimensions(&label_m, t)).transpose();
        specs.push(GraphEdgeSpec {
            from: e.from,
            to: e.to,
            label_size: size((!e.label.is_empty()).then_some(e.label.as_str()))?,
            from_label_size: size(e.from_cardinality.as_deref())?,
            to_label_size: size(e.to_cardinality.as_deref())?,
            to_ranks_first: e.reversed_arrow,
        });
    }
    let mut policies = vec![AttachmentPolicy::Spread; sizes.len()];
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
        if c.direction != GraphDirection::TopToBottom {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "left to right direction is unsupported with packages",
            ));
        }
        let mut groups = Vec::with_capacity(c.packages.len());
        for package in &c.packages {
            let (w, h) = text::dimensions(&text::bold(m), &package.label)?;
            groups.push(GroupSpec {
                parent: package.parent,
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
    let bounds = placed.nodes;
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
    // Edges first, then opaque nodes keep routes out of node interiors.
    for (i, (e, edge)) in c.relations.iter().zip(&placed.edges).enumerate() {
        let Route::Polyline(points) = &edge.route else {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "spline routes are not implemented",
            ));
        };
        let dashed = matches!(
            e.kind,
            RelationKind::Dependency | RelationKind::Realization | RelationKind::DashedUndirected
        );
        scene.with_owner(Owner::Edge(i), |scene| {
            scene.line(points.clone(), dashed)?;
            match e.kind {
                RelationKind::Composition | RelationKind::Aggregation => diamond(
                    scene,
                    points[0],
                    points[1],
                    e.kind == RelationKind::Composition,
                )?,
                RelationKind::Undirected | RelationKind::DashedUndirected => {}
                _ => head(
                    scene,
                    points[points.len() - 2],
                    points[points.len() - 1],
                    matches!(
                        e.kind,
                        RelationKind::Inheritance | RelationKind::Realization
                    ),
                )?,
            }
            Ok(())
        })?;
        for (text, rect, owner) in [
            (
                e.from_cardinality.as_deref(),
                edge.from_label,
                Owner::EndpointLabel {
                    edge: i,
                    end: EdgeEnd::Source,
                    node: Some(e.from),
                },
            ),
            (
                e.to_cardinality.as_deref(),
                edge.to_label,
                Owner::EndpointLabel {
                    edge: i,
                    end: EdgeEnd::Target,
                    node: Some(e.to),
                },
            ),
            (Some(e.label.as_str()), edge.label, Owner::EdgeLabel(i)),
        ] {
            if let (Some(text), Some(rect)) = (text, rect) {
                scene.with_owner(owner, |scene| {
                    text::draw(scene, &label_m, text, rect.x, rect.y)
                })?;
            }
        }
    }
    for (id, node) in c.nodes.iter().enumerate() {
        let b = bounds[id];
        scene.with_owner(Owner::Node(id), |scene| {
            scene.node(b, "class")?;
            draw_header(scene, m, node, b)?;
            if !node.members.is_empty() {
                let mut y = b.y + header_heights[id];
                scene.line(vec![pt(b.x, y), pt(b.x + b.width, y)], false)?;
                y += 6.0;
                let column = if members_have_signs(node) {
                    ICON_COLUMN
                } else {
                    0.0
                };
                for member in &node.members {
                    let (visibility, text) = member_parts(node, member);
                    let (_, h) = text::dimensions(m, text)?;
                    if let Some(visibility) = visibility {
                        let method = text.contains('(');
                        let cy = y + (h - 4.0) / 2.0;
                        draw_visibility(scene, visibility, method, b.x + ROW_PAD + 5.0, cy)?;
                    }
                    text::draw(scene, m, text, b.x + ROW_PAD + column, y)?;
                    y += h + 4.0;
                }
            }
            Ok(())
        })?;
    }
    graph_notes::draw(
        &mut scene,
        m,
        &c.notes,
        &bounds[c.nodes.len()..],
        &geometry.edges[c.relations.len()..],
    )?;
    Ok(scene)
}

/// Measured header of a class node. Without a stereotype this is the historical single text
/// block (`«interface»` line and name). With a stereotype the captions are stacked: optional
/// `«interface»` (left), then the centered `«stereotype»`, then the name.
fn header_size(
    m: &text::TextLayout<'_, impl TextMeasurer>,
    node: &crate::ClassNode,
) -> Result<(f64, f64), Diagnostic> {
    let Some(stereotype) = &node.stereotype else {
        if node.kind == ClassKind::AbstractClass {
            return name_dimensions(m, &node.label);
        }
        let label = if node.interface {
            format!("«interface»\n{}", node.label)
        } else {
            node.label.clone()
        };
        return text::dimensions(m, &label);
    };
    let (mut width, mut height) = (0.0_f64, 0.0);
    let mut parts = vec![format!("«{stereotype}»"), node.label.clone()];
    if node.interface {
        parts.insert(0, "«interface»".into());
    }
    for (index, part) in parts.iter().enumerate() {
        let (w, h) = if index + 1 == parts.len() && node.kind == ClassKind::AbstractClass {
            name_dimensions(m, part)?
        } else {
            text::dimensions(m, part)?
        };
        width = width.max(w);
        height += h;
    }
    Ok((width, height))
}

/// Italic run for an abstract class name; measured and drawn with the same style.
fn name_run(text: &str) -> Run {
    Run {
        text: text.into(),
        size_scale: 1.0,
        weight: FontWeight::Regular,
        style: FontStyle::Italic,
        color: None,
    }
}

fn name_dimensions(
    m: &text::TextLayout<'_, impl TextMeasurer>,
    text: &str,
) -> Result<(f64, f64), Diagnostic> {
    let metrics = text::measure_run(m, &name_run(text))?;
    Ok((metrics.width, metrics.ascent + metrics.descent + 4.0))
}

fn draw_name(
    scene: &mut Scene,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    text: &str,
    x: f64,
    top: f64,
) -> Result<(), Diagnostic> {
    text::draw_run(scene, m, &name_run(text), x, top).map(|_| ())
}

fn draw_header(
    scene: &mut Scene,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    node: &crate::ClassNode,
    b: crate::Bounds,
) -> Result<(), Diagnostic> {
    let is_abstract = node.kind == ClassKind::AbstractClass;
    let Some(stereotype) = &node.stereotype else {
        if is_abstract {
            return draw_name(scene, m, &node.label, b.x + 14.0, b.y + 10.0);
        }
        let label = if node.interface {
            format!("«interface»\n{}", node.label)
        } else {
            node.label.clone()
        };
        return text::draw(scene, m, &label, b.x + 14.0, b.y + 10.0);
    };
    let mut y = b.y + 10.0;
    if node.interface {
        let (_, h) = text::dimensions(m, "«interface»")?;
        text::draw(scene, m, "«interface»", b.x + 14.0, y)?;
        y += h;
    }
    y += text::draw_centered(scene, m, &format!("«{stereotype}»"), b.x, b.width, y)?;
    if is_abstract {
        draw_name(scene, m, &node.label, b.x + 14.0, y)
    } else {
        text::draw(scene, m, &node.label, b.x + 14.0, y)
    }
}

/// Visibility and text of a member row. Enum members are literal lines, so they carry no sign.
fn member_parts<'a>(node: &crate::ClassNode, member: &'a str) -> (Option<Visibility>, &'a str) {
    if node.kind == ClassKind::Enum {
        (None, member)
    } else {
        split_visibility(member)
    }
}

/// True when a node has a signed member, so every row of its compartment uses the icon column.
fn members_have_signs(node: &crate::ClassNode) -> bool {
    node.members
        .iter()
        .any(|member| member_parts(node, member).0.is_some())
}

/// Draws a visibility icon centred at `(cx, cy)`. Fields are outlined and methods are filled, as
/// in PlantUML. The icon uses the diagram line colour; the jar's per-sign stroke is not set.
fn draw_visibility(
    scene: &mut Scene,
    visibility: Visibility,
    method: bool,
    cx: f64,
    cy: f64,
) -> Result<(), Diagnostic> {
    let fill = |colour: &str| {
        if method {
            colour.to_string()
        } else {
            "none".to_string()
        }
    };
    match visibility {
        Visibility::Public => scene.push(Primitive::Ellipse {
            bounds: Bounds {
                x: cx - 3.0,
                y: cy - 3.0,
                width: 6.0,
                height: 6.0,
            },
            fill: fill("#84BE84"),
        }),
        Visibility::Private => scene.push(Primitive::Rect {
            bounds: Bounds {
                x: cx - 3.0,
                y: cy - 3.0,
                width: 6.0,
                height: 6.0,
            },
            fill: fill("#F24D5C"),
            role: "visibility".into(),
        }),
        Visibility::Protected => scene.push(Primitive::Polygon {
            points: vec![
                pt(cx, cy - 4.0),
                pt(cx + 4.0, cy),
                pt(cx, cy + 4.0),
                pt(cx - 4.0, cy),
            ],
            fill: fill("#FFFF44"),
        }),
        Visibility::Package => scene.push(Primitive::Polygon {
            points: vec![
                pt(cx, cy - 3.0),
                pt(cx + 4.0, cy + 3.0),
                pt(cx - 4.0, cy + 3.0),
            ],
            fill: fill("#4177AF"),
        }),
    }
}
