//! Shared geometry assertions for graph-family integration tests.
#![allow(dead_code)]
use plantuml_rs::*;

pub mod crossings;
pub mod labels;
pub mod quality;
pub mod spacing;

/// Debug text of a compiled model with every `SourceSpan` removed, so that arrows of
/// different lengths compare by meaning rather than by source position.
pub fn model_without_spans(model: &impl std::fmt::Debug) -> String {
    let text = format!("{model:?}");
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("span: SourceSpan {") {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        rest = &tail[tail.find('}').expect("span closes") + 1..];
    }
    out.push_str(rest);
    out
}

/// SVG bytes of every diagram in `source`, rendered with default options.
pub fn svg_bytes(source: &str) -> Vec<Vec<u8>> {
    render_svg(source, &Options::default())
        .unwrap()
        .into_iter()
        .map(|artifact| artifact.bytes)
        .collect()
}
const E: f64 = 0.01;
pub fn rects_with_role(scene: &Scene, wanted: &[&str]) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } | Primitive::RoundedRect { bounds, role, .. }
                if wanted.contains(&role.as_str()) =>
            {
                Some(*bounds)
            }
            _ => None,
        })
        .collect()
}
pub fn on_boundary(b: &Bounds, p: Point) -> bool {
    let in_x = p.x >= b.x - E && p.x <= b.x + b.width + E;
    let in_y = p.y >= b.y - E && p.y <= b.y + b.height + E;
    (in_x && ((p.y - b.y).abs() < E || (p.y - b.y - b.height).abs() < E))
        || (in_y && ((p.x - b.x).abs() < E || (p.x - b.x - b.width).abs() < E))
}
/// Whether an axis-aligned segment intersects the rectangle grown by `pad` (negative shrinks).
pub fn segment_hits(b: &Bounds, a: Point, c: Point, pad: f64) -> bool {
    let (x0, x1) = (a.x.min(c.x), a.x.max(c.x));
    let (y0, y1) = (a.y.min(c.y), a.y.max(c.y));
    x1 > b.x - pad && x0 < b.x + b.width + pad && y1 > b.y - pad && y0 < b.y + b.height + pad
}
pub fn rect_gap_at_least(a: &Bounds, b: &Bounds, gap: f64) -> bool {
    a.x + a.width + gap <= b.x + E
        || b.x + b.width + gap <= a.x + E
        || a.y + a.height + gap <= b.y + E
        || b.y + b.height + gap <= a.y + E
}
pub fn assert_nodes_disjoint(nodes: &[Bounds]) {
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[i + 1..] {
            assert!(rect_gap_at_least(a, b, 1.0), "nodes overlap: {a:?} {b:?}");
        }
    }
}
/// Check an edge polyline: correct endpoints, orthogonal segments, no node interior entered,
/// and nonterminal segments clear of every node envelope.
pub fn assert_route(nodes: &[Bounds], points: &[Point], from: usize, to: usize) {
    assert!(points.len() >= 2, "short route {points:?}");
    assert!(
        on_boundary(&nodes[from], points[0]),
        "route does not start on node {from}: {points:?}"
    );
    assert!(
        on_boundary(&nodes[to], *points.last().unwrap()),
        "route does not end on node {to}: {points:?}"
    );
    let last = points.len() - 2;
    for (i, pair) in points.windows(2).enumerate() {
        let (a, c) = (pair[0], pair[1]);
        assert!(
            (a.x - c.x).abs() < E || (a.y - c.y).abs() < E,
            "diagonal segment {a:?} {c:?}"
        );
        for (n, b) in nodes.iter().enumerate() {
            assert!(
                !segment_hits(b, a, c, -E),
                "segment {i} {a:?}-{c:?} enters node {n} {b:?}"
            );
            if i != 0 && i != last {
                assert!(
                    !segment_hits(b, a, c, E),
                    "nonterminal segment {i} {a:?}-{c:?} touches node {n} {b:?}"
                );
            }
        }
    }
}
pub fn text_bounds(scene: &Scene, text: &str) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter(|p| matches!(p, Primitive::Text { text: t, .. } if t == text))
        .map(Primitive::bounds)
        .collect()
}
pub fn assert_label_clear(nodes: &[Bounds], label: &Bounds, gap: f64) {
    for n in nodes {
        assert!(
            rect_gap_at_least(label, n, gap),
            "label {label:?} within {gap} of node {n:?}"
        );
    }
}
pub fn polylines(scene: &Scene) -> Vec<Vec<Point>> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polyline { points, .. } => Some(points.clone()),
            _ => None,
        })
        .collect()
}
/// Polylines with the given dash state.
pub fn polylines_with(scene: &Scene, dashed: bool) -> Vec<Vec<Point>> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polyline { points, dashed: d } if *d == dashed => Some(points.clone()),
            _ => None,
        })
        .collect()
}
pub fn loop_area(points: &[Point]) -> f64 {
    let x0 = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let x1 = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let y0 = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let y1 = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    (x1 - x0) * (y1 - y0)
}
/// Text outside every node envelope: edge labels and endpoint labels.
pub fn edge_texts(scene: &Scene, nodes: &[Bounds]) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter(|p| matches!(p, Primitive::Text { .. }))
        .map(Primitive::bounds)
        .filter(|t| {
            !nodes.iter().any(|n| {
                t.x >= n.x
                    && t.x + t.width <= n.x + n.width
                    && t.y >= n.y
                    && t.y + t.height <= n.y + n.height
            })
        })
        .collect()
}
/// All edge labels are pairwise disjoint, clear nodes by 4 units, and cover no decoration.
pub fn assert_labels_disjoint_and_clear(scene: &Scene, nodes: &[Bounds], title: Option<&str>) {
    let title_bounds: Vec<_> = title.map(|t| text_bounds(scene, t)).unwrap_or_default();
    let labels: Vec<_> = edge_texts(scene, nodes)
        .into_iter()
        .filter(|b| !title_bounds.contains(b))
        .collect();
    let decorations: Vec<_> = scene
        .primitives()
        .iter()
        .filter(|p| matches!(p, Primitive::Polygon { .. }))
        .map(Primitive::bounds)
        .collect();
    for (i, l) in labels.iter().enumerate() {
        assert_label_clear(nodes, l, 4.0);
        for d in &decorations {
            assert!(
                rect_gap_at_least(l, d, 0.0),
                "label {l:?} covers decoration {d:?}"
            );
        }
        for o in &labels[i + 1..] {
            assert!(rect_gap_at_least(l, o, 0.0), "labels overlap {l:?} {o:?}");
        }
    }
}
/// Arrowhead tips (first point of three-point polygons).
pub fn arrow_tips(scene: &Scene) -> Vec<Point> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polygon { points, .. } if points.len() == 3 => Some(points[0]),
            _ => None,
        })
        .collect()
}

/// Asserts every note box (role `note`) is clear of every other box and of every solid route,
/// and that a dashed connector meets it. Returns the note boxes.
pub fn assert_note_boxes_clear(scene: &Scene) -> Vec<Bounds> {
    let notes = rects_with_role(scene, &["note"]);
    assert!(!notes.is_empty(), "missing note box");
    let mut nodes: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } | Primitive::RoundedRect { bounds, role, .. }
                if role != "note" =>
            {
                Some(*bounds)
            }
            Primitive::Package { bounds, .. } => Some(*bounds),
            Primitive::Ellipse { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .collect();
    nodes.retain(|b| !notes.contains(b));
    let connectors = polylines_with(scene, true);
    let solid = polylines_with(scene, false);
    for note in &notes {
        for n in &nodes {
            assert!(
                rect_gap_at_least(note, n, 1.0),
                "note overlaps node: {note:?} {n:?}"
            );
        }
        for route in &solid {
            for w in route.windows(2) {
                assert!(
                    !segment_hits(note, w[0], w[1], 0.0),
                    "route crosses note {note:?}"
                );
            }
        }
        assert!(
            connectors
                .iter()
                .any(|c| c.iter().any(|p| on_boundary(note, *p))),
            "no dashed connector meets note {note:?}"
        );
    }
    notes
}
