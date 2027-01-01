//! C4 renderer: palette-filled elements, dashed nested boundaries, open-headed relations and
//! an optional legend, drawn with existing scene primitives on the compound graph geometry.
//!
//! Every text run is measured and drawn with the same effective style. Boundaries are group
//! bands of [`layout_grouped`]; relation ends on a boundary attach to its border.
use super::geometry::{Route, from_grouped};
use super::graph_core::AttachmentPolicy;
use super::graph_groups::{GraphEnd, GroupEdgeSpec, GroupSpec, layout_grouped};
use super::text::{self, Run, TextLayout, draw_run, measure_run, wrap};
use crate::domain::scene::pt;
use crate::{
    Bounds, C4BoundaryKind, C4Diagram, C4Element, C4ElementKind, C4Endpoint, C4Shape, Diagnostic,
    DiagnosticCode, FontStyle, FontWeight, LayoutBackend, Limits, Owner, Point, Primitive, Scene,
    TextMeasurer, TextMetrics,
};
use std::f64::consts::PI;
/// Horizontal and vertical padding between an element outline and its text.
const PAD_X: f64 = 16.0;
const PAD_Y: f64 = 12.0;
/// Vertical gap between text lines.
const LINE_GAP: f64 = 4.0;
/// Descriptions wrap greedily at this measured width.
const WRAP_WIDTH: f64 = 200.0;
const MIN_WIDTH: f64 = 120.0;
const RADIUS: f64 = 10.0;
/// Person glyph size relative to the base font size.
const GLYPH_WIDTH: f64 = 1.6;
const GLYPH_HEIGHT: f64 = 1.6;
const NAME_SCALE: f64 = 1.15;
const SMALL_SCALE: f64 = 0.85;
/// Segments per half ellipse of a cylinder outline.
const ARC_STEPS: usize = 16;
/// Open arrowhead length and half width; the same corridor as the filled heads.
const HEAD_LENGTH: f64 = 9.0;
const HEAD_HALF: f64 = 4.5;
/// Minimum size of a boundary band; empty boundaries get a placeholder of this size.
const MIN_BOUNDARY: (f64, f64) = (160.0, 60.0);
/// Distance between the graph and the legend, and the legend's inner padding.
const LEGEND_GAP: f64 = 40.0;
const LEGEND_PAD: f64 = 10.0;
const WHITE: &str = "#FFFFFF";
const BLACK: &str = "#000000";
/// Fill of every external element (`*_Ext`).
const EXTERNAL: &str = "#999999";
fn fill(kind: C4ElementKind, external: bool) -> &'static str {
    match (external, kind) {
        (true, _) => EXTERNAL,
        (false, C4ElementKind::Person) => "#08427B",
        (false, C4ElementKind::System) => "#1168BD",
        (false, C4ElementKind::Container) => "#438DD5",
        (false, C4ElementKind::Component) => "#85BBF0",
    }
}
fn text_color(e: &C4Element) -> &'static str {
    if e.kind == C4ElementKind::Component && !e.external {
        BLACK
    } else {
        WHITE
    }
}
fn run(text: &str, size_scale: f64, weight: FontWeight, style: FontStyle) -> Run {
    Run {
        text: text.into(),
        size_scale,
        weight,
        style,
        color: None,
    }
}
fn bold(text: &str, size_scale: f64) -> Run {
    run(text, size_scale, FontWeight::Bold, FontStyle::Normal)
}
fn italic(text: &str, size_scale: f64) -> Run {
    run(text, size_scale, FontWeight::Regular, FontStyle::Italic)
}
fn regular(text: &str, size_scale: f64) -> Run {
    run(text, size_scale, FontWeight::Regular, FontStyle::Normal)
}
/// Measured lines of styled text, stacked with [`LINE_GAP`].
struct Block {
    lines: Vec<(Run, TextMetrics)>,
    width: f64,
    height: f64,
}
impl Block {
    fn new() -> Self {
        Self {
            lines: Vec::new(),
            width: 0.0,
            height: 0.0,
        }
    }
    fn push(&mut self, m: &TextLayout<'_, impl TextMeasurer>, r: Run) -> Result<(), Diagnostic> {
        let metrics = measure_run(m, &r)?;
        if !self.lines.is_empty() {
            self.height += LINE_GAP;
        }
        self.width = self.width.max(metrics.width);
        self.height += metrics.ascent + metrics.descent;
        self.lines.push((r, metrics));
        Ok(())
    }
    /// Each line of `text` as its own run.
    fn push_lines(
        &mut self,
        m: &TextLayout<'_, impl TextMeasurer>,
        text: &str,
        make: impl Fn(&str) -> Run,
    ) -> Result<(), Diagnostic> {
        for line in text.split('\n') {
            self.push(m, make(line))?;
        }
        Ok(())
    }
    fn size(&self) -> (f64, f64) {
        (self.width, self.height)
    }
    /// Draws the lines from `top`, centered on `center` or left-aligned at `left`.
    fn draw(
        &self,
        scene: &mut Scene,
        m: &TextLayout<'_, impl TextMeasurer>,
        center: Option<f64>,
        left: f64,
        top: f64,
    ) -> Result<(), Diagnostic> {
        let mut y = top;
        for (r, metrics) in &self.lines {
            let x = center.map_or(left, |c| c - metrics.width / 2.0);
            draw_run(scene, m, r, x, y)?;
            y += metrics.ascent + metrics.descent + LINE_GAP;
        }
        Ok(())
    }
}
/// Measured element: text, glyph space and outline size.
struct ElementBox {
    text: Block,
    /// Height reserved above the name for the person glyph.
    glyph: f64,
    /// Cylinder cap radius along the cylinder axis.
    cap: f64,
    size: (f64, f64),
}
/// Caption drawn above the name, using the `«...»` convention of other families.
fn stereotype_caption(kind: C4ElementKind) -> Option<&'static str> {
    match kind {
        C4ElementKind::Person => Some("«person»"),
        C4ElementKind::System => Some("«system»"),
        C4ElementKind::Container | C4ElementKind::Component => None,
    }
}

fn element_box(
    e: &C4Element,
    m: &TextLayout<'_, impl TextMeasurer>,
    font: f64,
) -> Result<ElementBox, Diagnostic> {
    let color = Some(text_color(e).to_string());
    let colored = |mut r: Run| {
        r.color = color.clone();
        r
    };
    let mut text = Block::new();
    if let Some(caption) = stereotype_caption(e.kind) {
        text.push(m, colored(italic(caption, SMALL_SCALE)))?;
    }
    text.push_lines(m, &e.label, |l| colored(bold(l, NAME_SCALE)))?;
    if let Some(t) = &e.technology {
        text.push_lines(m, &format!("[{t}]"), |l| colored(italic(l, SMALL_SCALE)))?;
    }
    if let Some(d) = &e.description {
        for line in wrap(m, d, WRAP_WIDTH, &regular("", 1.0))? {
            text.push(m, colored(regular(&line, 1.0)))?;
        }
    }
    let (glyph, glyph_width) = if e.kind == C4ElementKind::Person {
        (GLYPH_HEIGHT * font + LINE_GAP, GLYPH_WIDTH * font)
    } else {
        (0.0, 0.0)
    };
    let cap = if e.shape == C4Shape::Box {
        0.0
    } else {
        (0.5 * font).clamp(5.0, 24.0)
    };
    let (w, h) = text.size();
    let size = match e.shape {
        C4Shape::Box => (
            (w.max(glyph_width) + 2.0 * PAD_X).max(MIN_WIDTH),
            h + glyph + 2.0 * PAD_Y,
        ),
        C4Shape::Database => (
            (w + 2.0 * PAD_X).max(MIN_WIDTH),
            h + 2.0 * PAD_Y + 3.0 * cap,
        ),
        C4Shape::Queue => (
            (w + 2.0 * PAD_X + 3.0 * cap).max(MIN_WIDTH),
            h + 2.0 * PAD_Y,
        ),
    };
    Ok(ElementBox {
        text,
        glyph,
        cap,
        size,
    })
}
/// Points of an elliptic arc from angle `from` to `to` (inclusive).
fn arc(center: Point, rx: f64, ry: f64, from: f64, to: f64) -> impl Iterator<Item = Point> {
    (0..=ARC_STEPS).map(move |i| {
        let t = from + (to - from) * i as f64 / ARC_STEPS as f64;
        pt(center.x + rx * t.cos(), center.y + ry * t.sin())
    })
}
fn draw_element(
    scene: &mut Scene,
    m: &TextLayout<'_, impl TextMeasurer>,
    e: &C4Element,
    eb: &ElementBox,
    b: Bounds,
    font: f64,
) -> Result<(), Diagnostic> {
    let fill = fill(e.kind, e.external).to_string();
    let cap = eb.cap;
    let (center, top) = match e.shape {
        C4Shape::Box => {
            scene.push(Primitive::RoundedRect {
                bounds: b,
                fill: fill.clone(),
                role: "c4-element".into(),
                radius: RADIUS,
            })?;
            (b.x + b.width / 2.0, b.y + PAD_Y + eb.glyph)
        }
        C4Shape::Database => {
            let a = b.width / 2.0;
            let cx = b.x + a;
            let top = pt(cx, b.y + cap);
            let bottom = pt(cx, b.y + b.height - cap);
            // Silhouette: lower arc of the bottom cap, then upper arc of the top cap.
            let mut points: Vec<Point> = arc(bottom, a, cap, PI, 0.0).collect();
            points.extend(arc(top, a, cap, 0.0, -PI));
            scene.push(Primitive::Polygon { points, fill })?;
            // Lid: the visible lower arc of the top cap.
            scene.line(arc(top, a, cap, PI, 0.0).collect(), false)?;
            (cx, b.y + 2.0 * cap + PAD_Y)
        }
        C4Shape::Queue => {
            let half = b.height / 2.0;
            let cy = b.y + half;
            let left = pt(b.x + cap, cy);
            let right = pt(b.x + b.width - cap, cy);
            // Silhouette: left arc of the left cap, then right arc of the right cap.
            let mut points: Vec<Point> = arc(left, cap, half, 1.5 * PI, 0.5 * PI).collect();
            points.extend(arc(right, cap, half, 0.5 * PI, -0.5 * PI));
            scene.push(Primitive::Polygon { points, fill })?;
            // Lid: the visible left arc of the right cap.
            scene.line(arc(right, cap, half, 1.5 * PI, 0.5 * PI).collect(), false)?;
            (b.x + cap + (b.width - 3.0 * cap) / 2.0, b.y + PAD_Y)
        }
    };
    if e.kind == C4ElementKind::Person {
        // Head and shoulders in the reserved glyph space above the name.
        let color = text_color(e).to_string();
        let y = b.y + PAD_Y;
        scene.push(Primitive::Ellipse {
            bounds: Bounds {
                x: center - 0.4 * font,
                y,
                width: 0.8 * font,
                height: 0.8 * font,
            },
            fill: color.clone(),
        })?;
        scene.push(Primitive::RoundedRect {
            bounds: Bounds {
                x: center - GLYPH_WIDTH / 2.0 * font,
                y: y + 0.9 * font,
                width: GLYPH_WIDTH * font,
                height: 0.7 * font,
            },
            fill: color,
            role: "c4-glyph".into(),
            radius: 0.35 * font,
        })?;
    }
    eb.text.draw(scene, m, Some(center), 0.0, top)
}
/// Open arrowhead: two wings meeting at `to`, pointing along `from -> to`.
fn open_head(scene: &mut Scene, from: Point, to: Point) -> Result<(), Diagnostic> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = dx.hypot(dy);
    if length < 0.01 {
        return Ok(());
    }
    let (ux, uy) = (dx / length, dy / length);
    let wing = |side: f64| {
        pt(
            to.x - ux * HEAD_LENGTH - uy * HEAD_HALF * side,
            to.y - uy * HEAD_LENGTH + ux * HEAD_HALF * side,
        )
    };
    scene.line(vec![wing(1.0), to, wing(-1.0)], false)
}
fn boundary_caption(kind: &C4BoundaryKind) -> Option<String> {
    match kind {
        C4BoundaryKind::Enterprise => Some("[enterprise]".into()),
        C4BoundaryKind::System => Some("[system]".into()),
        C4BoundaryKind::Container => Some("[container]".into()),
        C4BoundaryKind::Generic(t) if t.is_empty() => None,
        C4BoundaryKind::Generic(t) => Some(format!("[{t}]")),
    }
}
fn end(e: C4Endpoint) -> GraphEnd {
    match e {
        C4Endpoint::Element(i) => GraphEnd::Node(i),
        C4Endpoint::Boundary(k) => GraphEnd::Group(k),
    }
}
fn closed(b: Bounds) -> Vec<Point> {
    let (r, d) = (b.x + b.width, b.y + b.height);
    vec![pt(b.x, b.y), pt(r, b.y), pt(r, d), pt(b.x, d), pt(b.x, b.y)]
}
pub(crate) fn layout(
    c: &C4Diagram,
    title: Option<&str>,
    m: &TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
    backend: LayoutBackend,
) -> Result<Scene, Diagnostic> {
    match backend {
        #[cfg(feature = "dot-engine")]
        LayoutBackend::GraphvizDot => {
            return crate::layout::dot_engine::c4::layout(c, title, m, limits);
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
    let font = m.presentation.font_size;
    let mut boxes = Vec::with_capacity(c.elements.len());
    for e in &c.elements {
        boxes.push(element_box(e, m, font)?);
    }
    let mut headers = Vec::with_capacity(c.boundaries.len());
    let mut groups = Vec::with_capacity(c.boundaries.len());
    for b in &c.boundaries {
        let mut header = Block::new();
        header.push_lines(m, &b.label, |l| bold(l, 1.0))?;
        if let Some(caption) = boundary_caption(&b.kind) {
            header.push(m, regular(&caption, SMALL_SCALE))?;
        }
        groups.push(GroupSpec {
            parent: b.parent,
            header_size: header.size(),
            min_size: MIN_BOUNDARY,
        });
        headers.push(header);
    }
    let mut labels = Vec::with_capacity(c.relations.len());
    let mut edges = Vec::with_capacity(c.relations.len());
    for r in &c.relations {
        let mut label = Block::new();
        if !r.label.is_empty() {
            label.push_lines(m, &r.label, |l| bold(l, 1.0))?;
        }
        if let Some(t) = &r.technology {
            label.push_lines(m, &format!("[{t}]"), |l| italic(l, SMALL_SCALE))?;
        }
        if let Some(d) = &r.description {
            label.push_lines(m, d, |l| regular(l, 1.0))?;
        }
        edges.push(GroupEdgeSpec {
            from: end(r.from),
            to: end(r.to),
            label_size: (!label.lines.is_empty()).then(|| label.size()),
            from_label_size: None,
            to_label_size: None,
            to_ranks_first: false,
        });
        labels.push(label);
    }
    let sizes: Vec<_> = boxes.iter().map(|b| b.size).collect();
    let node_group: Vec<_> = c.elements.iter().map(|e| e.boundary).collect();
    // Cylinders take routes at side midpoints, which lie on their curved outline.
    let attachments: Vec<_> = c
        .elements
        .iter()
        .map(|e| match e.shape {
            C4Shape::Box => AttachmentPolicy::Spread,
            C4Shape::Database | C4Shape::Queue => AttachmentPolicy::Cardinal,
        })
        .collect();
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, y)
        })?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let origin_y = y;
    let (geometry, frames) = layout_grouped(
        &sizes,
        &node_group,
        &groups,
        &edges,
        &attachments,
        pt(35.0, y),
        limits,
    )?;
    // Renderers consume the engine-neutral placement.
    let placed = from_grouped(&geometry, &frames);
    for (k, (cluster, header)) in placed.clusters.iter().zip(&headers).enumerate() {
        scene.with_owner(Owner::Group(k), |scene| {
            scene.line(closed(cluster.bounds), true)?;
            header.draw(scene, m, None, cluster.header.x, cluster.header.y)
        })?;
    }
    // Routes first; opaque elements are drawn over their terminal points.
    for (i, ((r, edge), label)) in c
        .relations
        .iter()
        .zip(&placed.edges)
        .zip(&labels)
        .enumerate()
    {
        let Route::Polyline(points) = &edge.route else {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "spline routes are not implemented",
            ));
        };
        let n = points.len();
        scene.with_owner(Owner::Edge(i), |scene| {
            scene.line(points.clone(), false)?;
            open_head(scene, points[n - 2], points[n - 1])?;
            if r.bidirectional {
                open_head(scene, points[1], points[0])?;
            }
            Ok(())
        })?;
        if let Some(rect) = edge.label {
            scene.with_owner(Owner::EdgeLabel(i), |scene| {
                label.draw(scene, m, Some(rect.x + rect.width / 2.0), 0.0, rect.y)
            })?;
        }
    }
    for (id, ((e, eb), b)) in c.elements.iter().zip(&boxes).zip(&placed.nodes).enumerate() {
        scene.with_owner(Owner::Node(id), |scene| {
            draw_element(scene, m, e, eb, *b, font)
        })?;
    }
    if c.legend {
        scene.with_owner(Owner::Legend, |scene| legend(scene, c, m, origin_y))?;
    }
    Ok(scene)
}
/// A legend to the right of everything drawn so far, listing each element and boundary kind
/// used, in a fixed order.
fn legend(
    scene: &mut Scene,
    c: &C4Diagram,
    m: &TextLayout<'_, impl TextMeasurer>,
    top: f64,
) -> Result<(), Diagnostic> {
    use C4ElementKind::*;
    let mut entries: Vec<(String, Option<&'static str>)> = Vec::new();
    for kind in [Person, System, Container, Component] {
        for external in [false, true] {
            if c.elements
                .iter()
                .any(|e| e.kind == kind && e.external == external)
            {
                let name = match kind {
                    Person => "person",
                    System => "system",
                    Container => "container",
                    Component => "component",
                };
                let name = if external {
                    format!("external {name}")
                } else {
                    name.to_string()
                };
                entries.push((name, Some(fill(kind, external))));
            }
        }
    }
    let boundary_kinds = [
        "enterprise boundary",
        "system boundary",
        "container boundary",
        "boundary",
    ];
    for (i, name) in boundary_kinds.into_iter().enumerate() {
        let used = c.boundaries.iter().any(|b| {
            i == match b.kind {
                C4BoundaryKind::Enterprise => 0,
                C4BoundaryKind::System => 1,
                C4BoundaryKind::Container => 2,
                C4BoundaryKind::Generic(_) => 3,
            }
        });
        if used {
            entries.push((name.to_string(), None));
        }
    }
    let heading = bold("Legend", 1.0);
    let heading_metrics = measure_run(m, &heading)?;
    let mut rows = Vec::with_capacity(entries.len());
    for (name, swatch) in entries {
        let r = regular(&name, 1.0);
        let metrics = measure_run(m, &r)?;
        rows.push((r, metrics, swatch));
    }
    let swatch_width = 1.8 * m.presentation.font_size;
    let text_width = rows.iter().map(|r| r.1.width).fold(0.0, f64::max);
    let width = 2.0 * LEGEND_PAD
        + heading_metrics
            .width
            .max(swatch_width + LEGEND_PAD + text_width);
    let line = |t: &TextMetrics| t.ascent + t.descent;
    let height = 2.0 * LEGEND_PAD
        + line(&heading_metrics)
        + rows.iter().map(|r| LINE_GAP + line(&r.1)).sum::<f64>();
    let content_right = scene
        .primitives()
        .iter()
        .map(|p| {
            let b = p.bounds();
            b.x + b.width
        })
        .fold(0.0, f64::max);
    let x = content_right + LEGEND_GAP;
    let frame = Bounds {
        x,
        y: top,
        width,
        height,
    };
    let background = m.presentation.background_color.clone();
    scene.rect(frame, &background, "c4-legend")?;
    let mut y = top + LEGEND_PAD;
    draw_run(scene, m, &heading, x + LEGEND_PAD, y)?;
    y += line(&heading_metrics);
    for (r, metrics, swatch) in &rows {
        y += LINE_GAP;
        let rect = Bounds {
            x: x + LEGEND_PAD,
            y,
            width: swatch_width,
            height: line(metrics),
        };
        match swatch {
            Some(fill) => scene.push(Primitive::RoundedRect {
                bounds: rect,
                fill: (*fill).into(),
                role: "c4-legend-swatch".into(),
                radius: rect.height.min(RADIUS) / 2.0,
            })?,
            None => scene.line(closed(rect), true)?,
        }
        draw_run(scene, m, r, x + 2.0 * LEGEND_PAD + swatch_width, y)?;
        y += line(metrics);
    }
    Ok(())
}
