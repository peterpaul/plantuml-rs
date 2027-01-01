#![cfg(feature = "dot-engine")]

use plantuml_rs::{DiagnosticCode, LayoutBackend, Limits, Options};
use roxmltree::{Document, NodeType};

const FIXTURES: [&str; 62] = [
    "class-classes",
    "class-class-packages",
    "class-class-routing",
    "class-cyclic-classes",
    "class-accents",
    "state-basic",
    "state-topology",
    "state-self-parallel",
    "state-labels",
    "state-pseudostates",
    "state-composites",
    "state-composite-entry",
    "state-composite-exit",
    "state-declaration-order",
    "component-basic",
    "component-packages",
    "component-topology",
    "component-aliases",
    "component-labels",
    "component-reverse",
    "component-self-parallel",
    "object-basic",
    "object-fields",
    "object-ownership",
    "object-self-parallel",
    "object-topology",
    "object-aliases",
    "object-escapes",
    "usecase-basic",
    "usecase-boundary",
    "usecase-direction",
    "usecase-escapes",
    "usecase-aliases",
    "usecase-labels",
    "usecase-self-parallel",
    "usecase-topology",
    "c4-back-birel",
    "c4-component",
    "c4-component-example",
    "c4-container",
    "c4-container-example",
    "c4-context",
    "c4-edge-wrap",
    "c4-legend",
    "c4-nested-boundaries",
    "c4-person",
    "c4-system",
    "class-notes",
    "state-notes",
    "component-notes",
    "object-notes",
    "usecase-notes",
    "class-lr",
    "class-note-right",
    "component-lr",
    "object-lr",
    "state-lr",
    "usecase-lr",
    "state-note-left",
    "component-note-top",
    "object-note-bottom",
    "usecase-note-right",
];

/// State fixtures use the state draw conventions (rounded-rect node boxes with a
/// `state` role, rect cluster frames, pseudostate glyphs); other families use
/// the class draw conventions unless a family-specific helper applies.
fn is_state(name: &str) -> bool {
    name.starts_with("state-")
}

/// Use-case fixtures draw actor stick figures and enclosing-ellipse use-case nodes
/// (no node rects), and plain rounded-rect boundary cluster frames.
fn is_usecase(name: &str) -> bool {
    name.starts_with("usecase-")
}

fn fixture_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/reference/dot-engine"
    ))
}

fn render_dot(source: &str, options: &Options) -> Result<Vec<u8>, plantuml_rs::Diagnostic> {
    Ok(plantuml_rs::render_svg(source, options)?
        .into_iter()
        .next()
        .expect("one diagram")
        .bytes)
}

fn render_fixture(name: &str) -> Vec<u8> {
    let source = std::fs::read_to_string(fixture_dir().join(format!("{name}.puml"))).unwrap();
    render_dot(
        &source,
        &Options {
            layout: LayoutBackend::GraphvizDot,
            ..Options::default()
        },
    )
    .unwrap_or_else(|d| panic!("{name} failed to render in dot mode: {d}"))
}

fn doc(bytes: &[u8]) -> Document<'_> {
    // roxmltree needs a lifetime tied to the input; leak the string for the test's
    // duration (small fixtures, test process only).
    let text: &'static str = Box::leak(String::from_utf8(bytes.to_vec()).unwrap().into_boxed_str());
    Document::parse(text).expect("parse svg")
}

fn local_name(tag: &str) -> &str {
    tag.rsplit(':').next().unwrap_or(tag)
}

fn attr<'a, 'input>(node: roxmltree::Node<'a, 'input>, name: &str) -> Option<&'a str> {
    node.attribute(name)
}

fn f(node: roxmltree::Node<'_, '_>, name: &str) -> f64 {
    attr(node, name)
        .unwrap_or_else(|| panic!("missing attribute {name}"))
        .parse()
        .unwrap_or_else(|_| panic!("bad float for {name}"))
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn parse_path_bbox(d: &str) -> (f64, f64, f64, f64) {
    // Only M/L/C/A appear in the outlines compared here; extrema are taken over
    // coordinate pairs (endpoints for arcs).
    let mut coords: Vec<(f64, f64)> = Vec::new();
    let mut rest = d;
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        if c.is_ascii_alphabetic() {
            rest = &rest[c.len_utf8()..];
            let mut args: Vec<f64> = Vec::new();
            loop {
                let rest_trim = rest.trim_start_matches(|ch: char| ch.is_whitespace() || ch == ',');
                if rest_trim.is_empty()
                    || rest_trim
                        .chars()
                        .next()
                        .is_some_and(|ch| ch.is_ascii_alphabetic())
                {
                    rest = rest_trim;
                    break;
                }
                match rest_trim
                    .split(|ch: char| ch.is_whitespace() || ch == ',')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                {
                    Ok(v) => {
                        args.push(v);
                        rest = &rest_trim[rest_trim
                            .find(|ch: char| {
                                !(ch.is_ascii_digit()
                                    || ch == '.'
                                    || ch == '-'
                                    || ch == '+'
                                    || ch == 'e'
                                    || ch == 'E')
                            })
                            .unwrap_or(rest_trim.len())..];
                    }
                    Err(_) => break,
                }
            }
            match c {
                'M' | 'L' | 'm' | 'l' => {
                    for pair in args.as_chunks::<2>().0 {
                        coords.push((pair[0], pair[1]));
                    }
                }
                'C' | 'c' => {
                    for pair in args.as_chunks::<2>().0 {
                        coords.push((pair[0], pair[1]));
                    }
                }
                'A' | 'a' => {
                    // rx ry rotation large-arc sweep x y
                    for chunk in args.as_chunks::<7>().0 {
                        coords.push((chunk[5], chunk[6]));
                    }
                }
                _ => {}
            }
        } else if c.is_whitespace() || c == ',' {
            rest = &rest[1..];
        } else {
            break;
        }
    }
    assert!(!coords.is_empty(), "path has no coordinates: {d}");
    let x0 = coords.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let y0 = coords.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let x1 = coords.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
    let y1 = coords.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    (x0, y0, x1 - x0, y1 - y0)
}

type Spline = (f64, f64, Vec<[(f64, f64); 3]>);

fn parse_spline(d: &str) -> Option<Spline> {
    let mut rest = d;
    let mut nums: Vec<f64> = Vec::new();
    let mut is_c = false;
    while !rest.is_empty() {
        let c = rest.chars().next().unwrap();
        if c == 'M' {
            is_c = false;
            rest = &rest[1..];
        } else if c == 'C' {
            is_c = true;
            rest = &rest[1..];
        } else if c.is_whitespace() || c == ',' {
            rest = &rest[1..];
        } else if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' {
            let end = rest
                .find(|ch: char| {
                    !(ch.is_ascii_digit()
                        || ch == '.'
                        || ch == '-'
                        || ch == '+'
                        || ch == 'e'
                        || ch == 'E')
                })
                .unwrap_or(rest.len());
            nums.push(rest[..end].parse().ok()?);
            rest = &rest[end..];
        } else {
            return None;
        }
        let _ = is_c;
    }
    if nums.len() < 8 || !(nums.len() - 2).is_multiple_of(6) {
        return None;
    }
    let mut segments = Vec::new();
    for chunk in nums[2..].as_chunks::<6>().0 {
        segments.push([
            (chunk[0], chunk[1]),
            (chunk[2], chunk[3]),
            (chunk[4], chunk[5]),
        ]);
    }
    Some((nums[0], nums[1], segments))
}

#[derive(Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn close(&self, other: &Rect) -> bool {
        // 0.02: graphviz-pure JSON rounds positions to 3 decimals, so the
        // translation derived from the ink minimum is accurate to ~0.01 px.
        close(self.x, other.x, 0.02)
            && close(self.y, other.y, 0.02)
            && close(self.w, other.w, 0.02)
            && close(self.h, other.h, 0.02)
    }
}

fn our_rects(d: &Document, role: &str, c4: bool) -> Vec<Rect> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() != NodeType::Element {
            continue;
        }
        if local_name(node.tag_name().name()) == "rect" && attr(node, "data-role") == Some(role) {
            out.push(Rect {
                x: f(node, "x"),
                y: f(node, "y"),
                w: f(node, "width"),
                h: f(node, "height"),
            });
        } else if c4 && local_name(node.tag_name().name()) == "polygon" {
            // C4 Database/Queue silhouettes are many-point polygons; the
            // 3-point arrowheads are excluded.
            let points: Vec<(f64, f64)> = attr(node, "points")
                .unwrap()
                .split_whitespace()
                .map(|p| {
                    let mut it = p.split(',');
                    (
                        it.next().unwrap().parse().unwrap(),
                        it.next().unwrap().parse().unwrap(),
                    )
                })
                .collect();
            if points.len() > 4 {
                let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
                let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
                for (x, y) in points {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
                out.push(Rect {
                    x: x0,
                    y: y0,
                    w: x1 - x0,
                    h: y1 - y0,
                });
            }
        }
    }
    out
}

fn ref_rects(d: &Document, c4: bool) -> Vec<Rect> {
    let mut out = Vec::new();
    for g in d.descendants() {
        if g.node_type() == NodeType::Element
            && local_name(g.tag_name().name()) == "g"
            && attr(g, "class") == Some("entity")
        {
            for child in g.children() {
                if child.node_type() != NodeType::Element {
                    continue;
                }
                let name = local_name(child.tag_name().name());
                if name == "rect" || (c4 && name == "path") {
                    // C4 Database/Queue entities are silhouettes drawn as a
                    // first-child `path`; its bbox is the node box.
                    let (x, y, w, h) = if name == "rect" {
                        (
                            f(child, "x"),
                            f(child, "y"),
                            f(child, "width"),
                            f(child, "height"),
                        )
                    } else {
                        parse_path_bbox(attr(child, "d").unwrap())
                    };
                    out.push(Rect { x, y, w, h });
                    break;
                }
            }
        }
    }
    out
}

fn our_clusters(d: &Document, state: bool, usecase: bool, c4: bool) -> Vec<Rect> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() != NodeType::Element {
            continue;
        }
        let name = local_name(node.tag_name().name());
        let (x, y, w, h) = if state {
            // State composite frames are rounded rects (`state-composite` role);
            // the header band is a separate rect with its own role.
            if name == "rect" && attr(node, "data-role") == Some("state-composite") {
                (
                    f(node, "x"),
                    f(node, "y"),
                    f(node, "width"),
                    f(node, "height"),
                )
            } else {
                continue;
            }
        } else if c4 {
            // C4 boundary frames are rects (typed sharp, generic rounded)
            // with the `c4-boundary` role.
            if name == "rect" && attr(node, "data-role") == Some("c4-boundary") {
                (
                    f(node, "x"),
                    f(node, "y"),
                    f(node, "width"),
                    f(node, "height"),
                )
            } else {
                continue;
            }
        } else if usecase {
            // Boundary frames are plain rounded rects (`usecase-boundary` role).
            if name == "rect" && attr(node, "data-role") == Some("usecase-boundary") {
                (
                    f(node, "x"),
                    f(node, "y"),
                    f(node, "width"),
                    f(node, "height"),
                )
            } else {
                continue;
            }
        } else {
            if name == "path" && attr(node, "data-role") == Some("package") {
                parse_path_bbox(attr(node, "d").unwrap())
            } else {
                continue;
            }
        };
        out.push(Rect { x, y, w, h });
    }
    out
}

fn ref_clusters(d: &Document, state: bool, usecase: bool, c4: bool) -> Vec<Rect> {
    let mut out = Vec::new();
    for g in d.descendants() {
        if g.node_type() == NodeType::Element
            && local_name(g.tag_name().name()) == "g"
            && attr(g, "class") == Some("cluster")
        {
            for child in g.children() {
                if child.node_type() != NodeType::Element {
                    continue;
                }
                let name = local_name(child.tag_name().name());
                // State, use-case and C4 clusters carry the frame as a rect
                // child (explicit x/y/width/height); class clusters as the
                // first path child's bbox.
                if (state || usecase || c4) && name == "rect" {
                    out.push(Rect {
                        x: f(child, "x"),
                        y: f(child, "y"),
                        w: f(child, "width"),
                        h: f(child, "height"),
                    });
                    break;
                }
                if !state && !usecase && !c4 && name == "path" {
                    let (x, y, w, h) = parse_path_bbox(attr(child, "d").unwrap());
                    out.push(Rect { x, y, w, h });
                    break;
                }
            }
        }
    }
    out
}

fn our_splines(d: &Document) -> Vec<Spline> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() == NodeType::Element
            && local_name(node.tag_name().name()) == "path"
            && let Some(s) = attr(node, "d").and_then(parse_spline)
        {
            out.push(s);
        }
    }
    out
}

fn ref_splines(d: &Document) -> Vec<Spline> {
    let mut out = Vec::new();
    for g in d.descendants() {
        if g.node_type() == NodeType::Element
            && local_name(g.tag_name().name()) == "g"
            && attr(g, "class") == Some("link")
        {
            for child in g.descendants() {
                if child.node_type() == NodeType::Element
                    && local_name(child.tag_name().name()) == "path"
                    && let Some(s) = attr(child, "d").and_then(parse_spline)
                {
                    out.push(s);
                }
            }
        }
    }
    out
}

fn spline_close(
    a: &(f64, f64, Vec<[(f64, f64); 3]>),
    b: &(f64, f64, Vec<[(f64, f64); 3]>),
) -> bool {
    close(a.0, b.0, 0.02)
        && close(a.1, b.1, 0.02)
        && a.2.len() == b.2.len()
        && a.2.iter().zip(&b.2).all(|(s, t)| {
            s.iter()
                .zip(t.iter())
                .all(|(p, q)| close(p.0, q.0, 0.02) && close(p.1, q.1, 0.02))
        })
}

fn our_polygons(d: &Document, c4: bool) -> Vec<Vec<(f64, f64)>> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() == NodeType::Element && local_name(node.tag_name().name()) == "polygon"
        {
            let points: Vec<(f64, f64)> = attr(node, "points")
                .unwrap()
                .split_whitespace()
                .map(|p| {
                    let mut it = p.split(',');
                    (
                        it.next().unwrap().parse().unwrap(),
                        it.next().unwrap().parse().unwrap(),
                    )
                })
                .collect();
            // C4 Database/Queue silhouettes are many-point polygons; only
            // the 3-point arrowheads are compared here.
            if c4 && points.len() > 4 {
                continue;
            }
            out.push(points);
        }
    }
    out
}

fn ref_polygons(d: &Document, state: bool) -> Vec<Vec<(f64, f64)>> {
    // Link markers in both families; state adds entity glyphs (choice diamonds).
    let classes: &[&str] = if state {
        &["link", "entity"]
    } else {
        &["link"]
    };
    let mut out = Vec::new();
    for g in d.descendants() {
        if g.node_type() == NodeType::Element
            && local_name(g.tag_name().name()) == "g"
            && attr(g, "class").is_some_and(|c| classes.contains(&c))
        {
            for child in g.children() {
                if child.node_type() == NodeType::Element
                    && local_name(child.tag_name().name()) == "polygon"
                {
                    let mut pts: Vec<(f64, f64)> = attr(child, "points")
                        .unwrap()
                        .split(',')
                        .collect::<Vec<_>>()
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| {
                            (
                                pair[0].trim().parse().unwrap(),
                                pair[1].trim().parse().unwrap(),
                            )
                        })
                        .collect();
                    // The reference closes the polygon by repeating the first point.
                    if pts.len() > 1 && pts.first() == pts.last() {
                        pts.pop();
                    }
                    out.push(pts);
                }
            }
        }
    }
    out
}

fn polygon_close(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut used = vec![false; b.len()];
    for p in a {
        let mut found = false;
        for (i, q) in b.iter().enumerate() {
            if !used[i] && close(p.0, q.0, 0.02) && close(p.1, q.1, 0.02) {
                used[i] = true;
                found = true;
                break;
            }
        }
        if !found {
            return false;
        }
    }
    true
}

/// Distance from a point to a segment.
fn point_segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len_sq).clamp(0.0, 1.0)
    };
    let (cx, cy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

/// Whether either endpoint of a spline sits on (within 12 px of) a cluster
/// frame border — the signature of an edge routed to a boundary-endpoint
/// `zaent` glyph node, where the jar's bundled dot and graphviz-pure diverge
/// (see EVIDENCE.md). Non-zaent splines terminate at element boxes and never
/// satisfy this against the fixture's frames.
fn spline_touches_frame(spline: &Spline, frames: &[Rect]) -> bool {
    let end = spline.2.last().map(|seg| seg[2]).unwrap_or((0.0, 0.0));
    let endpoints = [(spline.0, spline.1), end];
    endpoints.iter().any(|&p| {
        frames.iter().any(|f| {
            let corners = [
                (f.x, f.y),
                (f.x + f.w, f.y),
                (f.x + f.w, f.y + f.h),
                (f.x, f.y + f.h),
            ];
            corners
                .windows(2)
                .any(|pair| point_segment_distance(p, pair[0], pair[1]) <= 12.0)
        })
    })
}

/// Pseudostate glyph geometry: `(cx, cy, rx, ry)` of an `<ellipse>`. The same
/// selector works for both documents: ellipses only ever carry glyph geometry.
type Ellipse = (f64, f64, f64, f64);

fn ellipses(d: &Document) -> Vec<Ellipse> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() == NodeType::Element && local_name(node.tag_name().name()) == "ellipse"
        {
            out.push((f(node, "cx"), f(node, "cy"), f(node, "rx"), f(node, "ry")));
        }
    }
    out
}

fn ellipse_close(a: &Ellipse, b: &Ellipse) -> bool {
    close(a.0, b.0, 0.02) && close(a.1, b.1, 0.02) && close(a.2, b.2, 0.02) && close(a.3, b.3, 0.02)
}

/// Fork/join bars: plain 80×8 rects (ours carry the `state-bar` role; the
/// reference draws them strokeless outside any entity `g`).
fn our_bars(d: &Document) -> Vec<Rect> {
    our_rects(d, "state-bar", false)
}

fn ref_bars(d: &Document) -> Vec<Rect> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() == NodeType::Element
            && local_name(node.tag_name().name()) == "rect"
            && attr(node, "width").is_some_and(|w| w.parse::<f64>().is_ok_and(|v| v == 80.0))
            && attr(node, "height").is_some_and(|h| h.parse::<f64>().is_ok_and(|v| v == 8.0))
        {
            out.push(Rect {
                x: f(node, "x"),
                y: f(node, "y"),
                w: f(node, "width"),
                h: f(node, "height"),
            });
        }
    }
    out
}

/// Bipartite multiset matching: every entry in `ours` must pair with a distinct
/// entry in `theirs` within tolerance.
fn assert_multiset_close<T: std::fmt::Debug>(
    ours: &[T],
    theirs: &[T],
    close: impl Fn(&T, &T) -> bool,
    what: &str,
) {
    assert_eq!(
        ours.len(),
        theirs.len(),
        "{what}: count differs: ours {ours:?} theirs {theirs:?}"
    );
    let mut used = vec![false; theirs.len()];
    for o in ours {
        assert!(
            theirs
                .iter()
                .enumerate()
                .any(|(i, t)| !used[i] && close(o, t) && {
                    used[i] = true;
                    true
                }),
            "{what}: no matching reference entry for ours {o:?} in {theirs:?}"
        );
    }
}

#[derive(Debug)]
struct Label {
    text: String,
    x: f64,
    y: f64,
    size: f64,
}

fn labels(d: &Document) -> Vec<Label> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() == NodeType::Element && local_name(node.tag_name().name()) == "text" {
            let text = node.text().unwrap_or("").trim().to_string();
            if text.is_empty() {
                continue;
            }
            out.push(Label {
                text,
                x: f(node, "x"),
                y: f(node, "y"),
                size: attr(node, "font-size").unwrap_or("14").parse().unwrap(),
            });
        }
    }
    out
}

fn title_of(name: &str) -> Option<String> {
    let source = std::fs::read_to_string(fixture_dir().join(format!("{name}.puml"))).unwrap();
    source.lines().find_map(|line| {
        line.trim()
            .strip_prefix("title ")
            .map(str::trim)
            .map(str::to_string)
    })
}

fn assert_rects_equal(ours: &[Rect], theirs: &[Rect], what: &str) {
    assert_eq!(
        ours.len(),
        theirs.len(),
        "{what}: count differs: ours {ours:?} theirs {theirs:?}"
    );
    let mut used = vec![false; theirs.len()];
    for o in ours {
        assert!(
            theirs
                .iter()
                .enumerate()
                .any(|(i, t)| !used[i] && o.close(t) && {
                    used[i] = true;
                    true
                }),
            "{what}: no matching reference rect for ours {o:?} in {theirs:?}"
        );
    }
}

/// Node-rect multiset match ignoring x: for the `-notes` chains the rank rows
/// (y), widths and heights all match the reference, but graphviz-pure places
/// C and D one column right of the jar's bundled dot, so only x diverges.
fn assert_rects_close_ignoring_x(ours: &[Rect], theirs: &[Rect], what: &str) {
    assert_eq!(
        ours.len(),
        theirs.len(),
        "{what}: count differs: ours {ours:?} theirs {theirs:?}"
    );
    let mut used = vec![false; theirs.len()];
    for o in ours {
        assert!(
            theirs.iter().enumerate().any(|(i, t)| {
                !used[i]
                    && close(o.y, t.y, 0.02)
                    && close(o.w, t.w, 0.02)
                    && close(o.h, t.h, 0.02)
                    && {
                        used[i] = true;
                        true
                    }
            }),
            "{what}: no reference rect with matching y/w/h for ours {o:?} in {theirs:?}"
        );
    }
}

/// Ellipse multiset match ignoring cx: use-case ellipses match the reference
/// in cy, rx and ry, but C and D carry the same one-column x shift as rects.
fn assert_ellipses_close_ignoring_cx(ours: &[Ellipse], theirs: &[Ellipse], what: &str) {
    assert_eq!(
        ours.len(),
        theirs.len(),
        "{what}: count differs: ours {ours:?} theirs {theirs:?}"
    );
    let mut used = vec![false; theirs.len()];
    for o in ours {
        assert!(
            theirs.iter().enumerate().any(|(i, t)| {
                !used[i]
                    && close(o.1, t.1, 0.02)
                    && close(o.2, t.2, 0.02)
                    && close(o.3, t.3, 0.02)
                    && {
                        used[i] = true;
                        true
                    }
            }),
            "{what}: no reference ellipse with matching cy/rx/ry for ours {o:?} in {theirs:?}"
        );
    }
}

/// Our note boxes: `role == "note"` rects render as folded-corner paths.
fn our_note_rects(d: &Document) -> Vec<Rect> {
    let mut out = Vec::new();
    for node in d.descendants() {
        if node.node_type() == NodeType::Element
            && local_name(node.tag_name().name()) == "path"
            && attr(node, "data-role") == Some("note")
        {
            let (x, y, w, h) = parse_path_bbox(attr(node, "d").unwrap());
            out.push(Rect { x, y, w, h });
        }
    }
    out
}

/// Note-box dimensions for a `-notes` chain: the last four `shape=rect` node
/// lines of the reference `.dot` (notes print after all family nodes; these
/// fixtures have no clusters), converted from inches to pixels.
fn ref_note_dimensions(name: &str) -> Vec<(f64, f64)> {
    let dot = std::fs::read_to_string(fixture_dir().join(format!("{name}.dot"))).unwrap();
    let mut dims: Vec<(f64, f64)> = Vec::new();
    for line in dot.lines() {
        if let Some((w, h)) = line
            .split_once("[shape=rect,label=\"\",width=")
            .and_then(|(_, r)| r.split_once(",height="))
            .and_then(|(w, r)| {
                let h = r.split(',').next()?;
                Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?))
            })
        {
            dims.push((w * 72.0, h * 72.0));
        }
    }
    dims.into_iter()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// Spline match ignoring x: `object-note-bottom` diverges from the reference
/// by a uniform x translation only (y coordinates and shape match exactly).
fn spline_close_ignoring_x(
    a: &(f64, f64, Vec<[(f64, f64); 3]>),
    b: &(f64, f64, Vec<[(f64, f64); 3]>),
) -> bool {
    close(a.1, b.1, 0.02)
        && a.2.len() == b.2.len()
        && a.2
            .iter()
            .zip(&b.2)
            .all(|(s, t)| s.iter().zip(t.iter()).all(|(p, q)| close(p.1, q.1, 0.02)))
}

/// Polygon (arrowhead) match ignoring x: same uniform-x-translation
/// divergence as [`spline_close_ignoring_x`].
fn polygon_close_ignoring_x(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(p, q)| close(p.1, q.1, 0.02))
}

fn assert_geometry(name: &str) {
    // The five `-notes` fixtures are four-node chains with four notes. Their
    // DOT is byte-identical (per-family `fixture_dot_equality`), but
    // graphviz-pure orders the multi-node note ranks differently from the
    // jar's bundled dot: the rank rows (y), box sizes and label baselines
    // still match, while C and D sit one column (55 px) right of the
    // reference. Assertions below are narrowed accordingly for `-notes`
    // (see EVIDENCE.md, "Geometry divergence"): x/cx placement, spline
    // geometry and arrowheads are exempted there; everything else — counts,
    // y/w/h, cy/rx/ry, cluster frames, title baseline, label y/size, and
    // note-box dimensions — is still asserted against the reference. The
    // single-note fixtures assert strictly except for the connector-spline
    // representation, except `object-note-bottom`, which diverges by a
    // uniform x translation only.
    let note_chain = name.ends_with("-notes");
    // `object-note-bottom` is the one single-note fixture whose geometry
    // diverges, by a uniform x translation only (see EVIDENCE.md).
    let x_divergent = note_chain || name == "object-note-bottom";
    let ours_bytes = render_fixture(name);
    let theirs_bytes = std::fs::read(fixture_dir().join(format!("{name}.svg"))).unwrap();
    let ours = doc(&ours_bytes);
    let theirs = doc(&theirs_bytes);
    let state = is_state(name);
    let is_component = name.starts_with("component-");
    let is_object = name.starts_with("object-");
    let is_usecase = is_usecase(name);
    let is_c4 = name.starts_with("c4-");
    let ours_rects = our_rects(
        &ours,
        if state {
            "state"
        } else if is_component {
            "component"
        } else if is_object {
            "object"
        } else if is_c4 {
            "c4-element"
        } else {
            "class"
        },
        is_c4,
    );
    let theirs_rects = ref_rects(&theirs, is_c4);
    if x_divergent {
        assert_rects_close_ignoring_x(&ours_rects, &theirs_rects, "node rects");
        if note_chain {
            // Note-box dimensions against the reference `.dot` (inches → px):
            // positions diverge with the rank ordering, but sizing is exact.
            let ours_notes = our_note_rects(&ours);
            let theirs_notes = ref_note_dimensions(name);
            assert_eq!(
                ours_notes.len(),
                theirs_notes.len(),
                "{name}: note rect count ours {ours_notes:?} reference DOT {theirs_notes:?}"
            );
            let mut used = vec![false; theirs_notes.len()];
            for o in &ours_notes {
                assert!(
                    theirs_notes.iter().enumerate().any(|(i, (w, h))| {
                        !used[i] && close(o.w, *w, 0.02) && close(o.h, *h, 0.02) && {
                            used[i] = true;
                            true
                        }
                    }),
                    "{name}: note rect {o:?} has no matching reference DOT dimension in {theirs_notes:?}"
                );
            }
        }
    } else {
        assert_rects_equal(&ours_rects, &theirs_rects, "node rects");
    }
    // Component packages use the class package-tab cluster rendering; use-case
    // and C4 boundaries are plain rect frames (rect children of `g.cluster`).
    assert_rects_equal(
        &our_clusters(&ours, state, is_usecase, is_c4),
        &ref_clusters(&theirs, state, is_usecase, is_c4),
        "cluster frames",
    );
    // Glyph ellipses: state pseudostates, component lollipop interfaces and the
    // use-case actor heads / use-case entities. (Class references carry icon
    // ellipses that the class path draws as other primitives, so class fixtures
    // are excluded.)
    if state || is_component || is_usecase {
        if x_divergent {
            assert_ellipses_close_ignoring_cx(&ellipses(&ours), &ellipses(&theirs), "ellipses");
        } else {
            assert_multiset_close(
                &ellipses(&ours),
                &ellipses(&theirs),
                ellipse_close,
                "ellipses",
            );
        }
    }
    if state {
        assert_rects_equal(&our_bars(&ours), &ref_bars(&theirs), "fork/join bars");
    }
    // c4-container-example and c4-context: the jar's bundled dot routes
    // only the edges to boundary-endpoint (`zaent`) glyph nodes differently
    // from graphviz-pure (same DOT; see EVIDENCE.md). The exemption below is
    // scoped to frame-adjacent splines only — every other spline, and the
    // arrowheads on them, is compared strictly at 0.02.
    let zaent_fixture = matches!(name, "c4-container-example" | "c4-context");
    let zaent_frames = ref_clusters(&theirs, state, is_usecase, is_c4);
    // Single-note fixtures (`<family>-note-<side>`): the family spline(s)
    // match the reference exactly; ours carries one extra dashed connector
    // spline where the reference folds the connector into the note spike.
    let single_note = name.contains("-note-");
    let (ours_splines, theirs_splines) = (our_splines(&ours), ref_splines(&theirs));
    if single_note {
        assert_eq!(
            ours_splines.len(),
            theirs_splines.len() + 1,
            "{name}: spline count ours {ours_splines:?} theirs {theirs_splines:?}"
        );
        let mut used = vec![false; ours_splines.len()];
        for t in &theirs_splines {
            assert!(
                ours_splines.iter().enumerate().any(|(i, o)| {
                    !used[i]
                        && (if x_divergent {
                            spline_close_ignoring_x(o, t)
                        } else {
                            spline_close(o, t)
                        })
                        && {
                            used[i] = true;
                            true
                        }
                }),
                "{name}: no matching ours spline for reference {t:?}"
            );
        }
    } else if note_chain {
        // Note-chain splines: ours draws 3 family edges then 4 dashed note
        // connectors; the reference folds three connectors into note spikes
        // and draws only the far right-note connector as a spline, so counts
        // differ (7 vs 4) and B->C / C->D inherit the C/D x shift. Only the
        // A->B family spline (first in both documents) matches exactly;
        // assert that one strictly and exempt the rest.
        assert_eq!(
            ours_splines.len(),
            7,
            "{name}: note-chain spline count (3 family + 4 note connectors)"
        );
        assert_eq!(
            theirs_splines.len(),
            4,
            "{name}: reference spline count (3 family + 1 far-note solid spline)"
        );
        assert!(
            spline_close(&ours_splines[0], &theirs_splines[0]),
            "{name}: A->B spline ours {:?} theirs {:?}",
            ours_splines[0],
            theirs_splines[0]
        );
    } else if zaent_fixture {
        // Partition by frame adjacency: strict (non-zaent) splines must
        // match one-for-one at 0.02; only the frame-adjacent (`zaent`)
        // splines are exempt — and their counts are pinned (1 in
        // c4-context, 2 in c4-container-example), so a newly diverging
        // non-zaent spline fails here rather than being absorbed.
        let expected_exempt = if name == "c4-context" { 1 } else { 2 };
        let (strict_ours, exempt_ours): (Vec<_>, Vec<_>) = ours_splines
            .iter()
            .partition(|s| !spline_touches_frame(s, &zaent_frames));
        let (strict_theirs, exempt_theirs): (Vec<_>, Vec<_>) = theirs_splines
            .iter()
            .partition(|s| !spline_touches_frame(s, &zaent_frames));
        assert_eq!(
            exempt_ours.len(),
            expected_exempt,
            "{name}: frame-adjacent (zaent) spline count ours {exempt_ours:?}"
        );
        assert_eq!(
            exempt_theirs.len(),
            expected_exempt,
            "{name}: frame-adjacent (zaent) spline count theirs {exempt_theirs:?}"
        );
        assert_eq!(
            strict_ours.len(),
            strict_theirs.len(),
            "{name}: strict spline count ours {strict_ours:?} theirs {strict_theirs:?}"
        );
        let mut used = vec![false; strict_theirs.len()];
        for o in &strict_ours {
            assert!(
                strict_theirs
                    .iter()
                    .enumerate()
                    .any(|(i, t)| !used[i] && spline_close(o, t) && {
                        used[i] = true;
                        true
                    }),
                "{name}: no matching reference spline for non-zaent ours {o:?}"
            );
        }
    } else {
        assert_eq!(
            ours_splines.len(),
            theirs_splines.len(),
            "{name}: spline count ours {ours_splines:?} theirs {theirs_splines:?}"
        );
        let mut used = vec![false; theirs_splines.len()];
        for o in &ours_splines {
            assert!(
                theirs_splines
                    .iter()
                    .enumerate()
                    .any(|(i, t)| !used[i] && spline_close(o, t) && {
                        used[i] = true;
                        true
                    }),
                "{name}: no matching reference spline for ours {o:?}"
            );
        }
    }
    let (ours_polys, theirs_polys) = (our_polygons(&ours, is_c4), ref_polygons(&theirs, state));
    if note_chain {
        // Arrowheads inherit the C/D x shift (except A->B's, which matches
        // exactly); counts still agree (note connectors carry no markers).
        assert_eq!(
            ours_polys.len(),
            theirs_polys.len(),
            "{name}: arrowhead/diamond count ours {ours_polys:?} theirs {theirs_polys:?}"
        );
        if !ours_polys.is_empty() {
            assert!(
                polygon_close(&ours_polys[0], &theirs_polys[0]),
                "{name}: A->B arrowhead ours {:?} theirs {:?}",
                ours_polys[0],
                theirs_polys[0]
            );
        }
    } else if x_divergent {
        // object-note-bottom: same uniform x translation as the splines.
        assert_eq!(
            ours_polys.len(),
            theirs_polys.len(),
            "{name}: arrowhead/diamond count ours {ours_polys:?} theirs {theirs_polys:?}"
        );
        let mut used = vec![false; theirs_polys.len()];
        for o in &ours_polys {
            assert!(
                theirs_polys.iter().enumerate().any(|(i, t)| !used[i]
                    && polygon_close_ignoring_x(o, t)
                    && {
                        used[i] = true;
                        true
                    }),
                "{name}: no matching reference arrowhead (y only) for ours {o:?}"
            );
        }
    }
    // Arrowheads sit on spline endpoints, so they inherit the divergence
    // of frame-adjacent (`zaent`) splines only. Greedy strict matching at
    // 0.02 must leave at most `expected_exempt` (the pinned frame-adjacent
    // spline count) unmatched on each side; positional matching is
    // impossible because BiRel draws two arrowheads for one spline.
    else if zaent_fixture {
        assert_eq!(
            ours_polys.len(),
            theirs_polys.len(),
            "{name}: arrowhead/diamond count ours {ours_polys:?} theirs {theirs_polys:?}"
        );
        let expected_exempt = if name == "c4-context" { 1 } else { 2 };
        let mut used = vec![false; theirs_polys.len()];
        let mut unmatched_ours = 0;
        for o in &ours_polys {
            if !theirs_polys.iter().enumerate().any(|(i, t)| {
                !used[i] && polygon_close(o, t) && {
                    used[i] = true;
                    true
                }
            }) {
                unmatched_ours += 1;
            }
        }
        let unmatched_theirs = used.iter().filter(|u| !**u).count();
        assert!(
            unmatched_ours <= expected_exempt && unmatched_theirs <= expected_exempt,
            "{name}: {unmatched_ours} ours / {unmatched_theirs} reference arrowheads \
             unmatched, more than the {expected_exempt} frame-adjacent (zaent) splines"
        );
    } else {
        assert_eq!(
            ours_polys.len(),
            theirs_polys.len(),
            "{name}: arrowhead/diamond count ours {ours_polys:?} theirs {theirs_polys:?}"
        );
        let mut used = vec![false; theirs_polys.len()];
        for o in &ours_polys {
            assert!(
                theirs_polys
                    .iter()
                    .enumerate()
                    .any(|(i, t)| !used[i] && polygon_close(o, t) && {
                        used[i] = true;
                        true
                    }),
                "{name}: no matching reference arrowhead/diamond for ours {o:?} in {theirs_polys:?}"
            );
        }
    }
    // Label anchors, excluding the diagram title (asserted separately below).
    let title = title_of(name);
    let mut theirs_labels: Vec<Label> = labels(&theirs)
        .into_iter()
        .filter(|l| Some(&l.text) != title.as_ref())
        .collect();
    let mut ours_labels: Vec<Label> = labels(&ours)
        .into_iter()
        .filter(|l| Some(&l.text) != title.as_ref())
        .collect();
    // The diagram title: the jar fixes its baseline at 24.533 in every titled
    // reference (the ink origin reserves TITLED_TOP_MARGIN below it); x is
    // centred on our canvas by Scene::centre_titles, so only the baseline
    // is asserted here.
    if let Some(title) = &title {
        let ours_title = labels(&ours)
            .into_iter()
            .find(|l| &l.text == title)
            .unwrap_or_else(|| panic!("{name}: title {title:?} missing from ours"));
        let theirs_title = labels(&theirs)
            .into_iter()
            .find(|l| &l.text == title)
            .unwrap_or_else(|| panic!("{name}: title {title:?} missing from reference"));
        assert!(
            close(ours_title.y, theirs_title.y, 0.01),
            "{name}: title baseline ours {} reference {}",
            ours_title.y,
            theirs_title.y
        );
        // C4 titles are centred on the layout frame by the dot layout itself
        // (no `centre_titles` pass), so x is asserted too.
        if is_c4 {
            assert!(
                close(ours_title.x, theirs_title.x, 0.01),
                "{name}: title x ours {} reference {}",
                ours_title.x,
                theirs_title.x
            );
        }
    }
    assert_eq!(
        ours_labels.len(),
        theirs_labels.len(),
        "{name}: label count ours {ours_labels:?} theirs {theirs_labels:?}"
    );
    for t in theirs_labels.drain(..) {
        // Cardinality anchors (quoted endpoint cardinalities such as "1", "many",
        // "1..*" and "4") are placed by the precise `resolve_cardinality_origin`
        // rule and hold the tight 0.01 tolerance; other edge labels use 0.02.
        let is_cardinality = t.size == 13.0
            && (t.text == "1" || t.text == "many" || t.text == "1..*" || t.text == "4");
        // C4 edge labels sit on graphviz-pure `lp` values rounded to five
        // significant figures (e.g. 1019.5), worth up to ~0.03 px.
        let tol = if is_cardinality {
            0.01
        } else if is_c4 {
            0.03
        } else {
            0.02
        };
        // Note-chain and object-note-bottom labels match in text, size and
        // baseline y (including note text baselines); only x diverges.
        let pos = ours_labels.iter().position(|o| {
            o.text == t.text
                && close(o.size, t.size, 0.01)
                && close(o.y, t.y, tol)
                && (x_divergent || close(o.x, t.x, tol))
        });
        assert!(
            pos.is_some(),
            "{name}: label {t:?} not found within {tol} in ours {ours_labels:?}"
        );
        ours_labels.remove(pos.unwrap());
    }
}

#[test]
fn geometry_equality() {
    for name in FIXTURES {
        assert_geometry(name);
    }
}

/// Every `-notes` fixture is a chain A-B-C-D with notes, in order, left of A,
/// right of B, top of C (block form) and bottom of D. The note box must sit on
/// the requested side of its target box (within 0.02) — left/right notes share
/// the target's y-band, top/bottom notes sit wholly above/below — and every
/// primitive drawn under `Owner::Note(k)` must belong to note `k` (rect, text
/// and the dashed connector spline; the same owner mapping the orthogonal
/// note path uses), while family links keep `Owner::Edge`.
#[test]
fn note_side_placement_and_owners() {
    use plantuml_rs::adapters::memory::DenyIncludes;
    use plantuml_rs::{Bounds, BundledFont, Owner, Pipeline, Primitive, SourceDocument};

    let cases: [(&str, &str); 5] = [
        ("class-notes", "class"),
        ("state-notes", "state"),
        ("component-notes", "component"),
        ("object-notes", "object"),
        ("usecase-notes", "usecase"),
    ];
    for (name, role) in cases {
        let source = std::fs::read_to_string(fixture_dir().join(format!("{name}.puml"))).unwrap();
        let pipeline = Pipeline::new(
            vec![SourceDocument::new(name, source)],
            Options {
                layout: LayoutBackend::GraphvizDot,
                ..Options::default()
            },
        )
        .unwrap()
        .preprocess(&DenyIncludes)
        .unwrap()
        .parse()
        .unwrap()
        .validate()
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
        let scene = &pipeline.scenes()[0];

        // Family node box for model node `index`: the first rect/rounded-rect
        // under `Owner::Node(index)` with the family role. Use-case nodes are
        // ellipses; an actor's first ellipse is its 16×16 head, from which the
        // box is rebuilt with the 27 px minimum actor width (label "A").
        let node_box = |index: usize| -> Bounds {
            for (i, prim) in scene.primitives().iter().enumerate() {
                if scene.owner(i) != Some(Owner::Node(index)) {
                    continue;
                }
                match prim {
                    Primitive::Rect {
                        bounds, role: r, ..
                    }
                    | Primitive::RoundedRect {
                        bounds, role: r, ..
                    } if *r == role => {
                        return *bounds;
                    }
                    Primitive::Ellipse { bounds, .. } if role == "usecase" => {
                        if bounds.width == 16.0 && bounds.height == 16.0 {
                            return Bounds {
                                x: bounds.x + bounds.width / 2.0 - 13.5,
                                y: bounds.y,
                                width: 27.0,
                                height: 60.0 + 17.609375,
                            };
                        }
                        return *bounds;
                    }
                    _ => {}
                }
            }
            panic!("{name}: no node box for node {index}");
        };

        // Note primitives, grouped by their `Owner::Note(k)`: the note rect,
        // its text, and exactly one dashed connector spline (the same owner
        // mapping as the orthogonal path, which draws the connector line
        // under `Owner::Note(k)`).
        let mut note_boxes: Vec<Option<Bounds>> = vec![None; 4];
        let mut note_texts: Vec<Vec<(f64, f64)>> = vec![Vec::new(); 4];
        let mut note_connectors = [0usize; 4];
        let mut family_edge_splines = 0usize;
        for (i, prim) in scene.primitives().iter().enumerate() {
            match scene.owner(i) {
                Some(Owner::Note(k)) => match prim {
                    Primitive::Rect { bounds, role, .. } if role == "note" => {
                        assert!(note_boxes[k].is_none(), "{name}: duplicate note rect {k}");
                        note_boxes[k] = Some(*bounds);
                    }
                    Primitive::Text { position, .. } => {
                        note_texts[k].push((position.x, position.y))
                    }
                    Primitive::Bezier { dashed, .. } if *dashed => {
                        note_connectors[k] += 1;
                    }
                    other => panic!("{name}: unexpected note primitive {other:?} under Note({k})"),
                },
                Some(Owner::Edge(_)) => {
                    if matches!(prim, Primitive::Bezier { .. }) {
                        family_edge_splines += 1;
                    }
                }
                _ => {}
            }
        }
        for (k, count) in note_connectors.iter().enumerate() {
            assert_eq!(
                *count, 1,
                "{name}: note {k} must have exactly one dashed connector under Owner::Note({k})"
            );
        }
        assert_eq!(
            family_edge_splines, 3,
            "{name}: the three family links must keep Owner::Edge splines"
        );
        let note_boxes: Vec<Bounds> = note_boxes
            .into_iter()
            .map(|bounds| bounds.unwrap_or_else(|| panic!("{name}: missing note rect")))
            .collect();
        for (k, texts) in note_texts.iter().enumerate() {
            assert!(
                !texts.is_empty(),
                "{name}: note {k} has no text under Owner::Note({k})"
            );
            assert!(
                close(texts[0].0, note_boxes[k].x + 6.0, 0.02),
                "{name}: note {k} first text x {} should be box x + 6",
                texts[0].0
            );
        }
        // Sides, in fixture order: left of A, right of B, top of C, bottom of D.
        let targets: Vec<Bounds> = (0..4).map(node_box).collect();
        let note = note_boxes[0];
        let target = targets[0];
        assert!(
            note.x + note.width <= target.x + 0.02,
            "{name}: left note {note:?} must end at or before target {target:?}"
        );
        assert!(
            note.y + note.height / 2.0 >= target.y - 0.02
                && note.y + note.height / 2.0 <= target.y + target.height + 0.02,
            "{name}: left note {note:?} must share the target's y-band {target:?}"
        );
        let note = note_boxes[1];
        let target = targets[1];
        assert!(
            note.x >= target.x + target.width - 0.02,
            "{name}: right note {note:?} must start at or after target {target:?}"
        );
        assert!(
            note.y + note.height / 2.0 >= target.y - 0.02
                && note.y + note.height / 2.0 <= target.y + target.height + 0.02,
            "{name}: right note {note:?} must share the target's y-band {target:?}"
        );
        let note = note_boxes[2];
        let target = targets[2];
        assert!(
            note.y + note.height <= target.y + 0.02,
            "{name}: top note {note:?} must end at or above target {target:?}"
        );
        let note = note_boxes[3];
        let target = targets[3];
        assert!(
            note.y >= target.y + target.height - 0.02,
            "{name}: bottom note {note:?} must start at or below target {target:?}"
        );
    }
}

/// A composite whose transitions are all internal collapses in the reference
/// jar (single frame node, no cluster/children/edges in the DOT — probed
/// 2026-12-31, EVIDENCE.md), so dot mode rejects it with `UnsupportedFeature`
/// instead of diverging silently; orthogonal mode still renders it. The
/// discriminator is boundary-crossing, not statement order or first-mention:
/// exit-only and entry-only transitions cluster in the jar and render in dot
/// mode.
#[test]
fn dot_mode_rejects_self_contained_composite() {
    for source in [
        // Transition first, first-mentioning A.
        "@startuml\nstate L {\n  [*] --> A\n  state A\n  state B\n  A --> B\n}\n@enduml\n",
        // Declared first, internal transition only (case B shape).
        "@startuml\nstate L {\n  state A\n  A --> B\n}\n@enduml\n",
        // All states declared, internal transition only.
        "@startuml\nstate L {\n  state A\n  state B\n  A --> B\n}\n@enduml\n",
    ] {
        let error = render_dot(
            source,
            &Options {
                layout: LayoutBackend::GraphvizDot,
                ..Options::default()
            },
        )
        .expect_err("self-contained composite must be rejected in dot mode");
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature, "{error}");
        assert!(
            render_dot(source, &Options::default()).is_ok(),
            "orthogonal mode must still render the self-contained composite"
        );
    }

    // Entry-only crossing (A outside, B inside): clusters in the jar, so
    // dot mode renders it (pinned by the state-composite-entry fixture).
    let source = "@startuml\nstate A\nstate L {\n  A --> B\n}\n@enduml\n";
    assert!(
        render_dot(
            source,
            &Options {
                layout: LayoutBackend::GraphvizDot,
                ..Options::default()
            },
        )
        .is_ok(),
        "entry composite must render in dot mode"
    );
}

/// A block-level state referenced inside a composite stays outside it
/// (probed: the jar keeps `A` outside the cluster in
/// `state A / state L { A --> B }`); only first-mentioned states join it.
#[test]
fn entry_shape_keeps_outside_state_outside_composite() {
    use plantuml_rs::adapters::memory::DenyIncludes;
    use plantuml_rs::{Diagram, Pipeline, SourceDocument};
    let source = "@startuml\nstate A\nstate L {\n  A --> B\n}\n@enduml\n";
    let validated = Pipeline::new(
        vec![SourceDocument::new("entry", source)],
        Options::default(),
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap();
    let Diagram::State(model) = &validated.diagrams()[0].model else {
        panic!("entry shape is not a state diagram");
    };
    let a = model
        .nodes
        .iter()
        .find(|n| n.alias.as_deref() == Some("A"))
        .unwrap();
    let b = model
        .nodes
        .iter()
        .find(|n| n.alias.as_deref() == Some("B"))
        .unwrap();
    assert_eq!(a.composite, None, "A was declared at block level");
    assert_eq!(b.composite, Some(0), "B was first-mentioned inside L");
}

/// Person sprites are drawn for every Person, caption or not. The
/// shoulders rect (`c4-glyph`) sits at box_top + 38 (inset 10 + shoulder
/// offset 28) when stereotypes are hidden, and one caption line lower
/// (box_top + 38 + 15.09375) when the «person» caption is shown.
#[test]
fn c4_person_sprites_present_and_positioned() {
    for (name, persons, caption_shown) in [
        ("c4-context", 3usize, false),
        ("c4-container-example", 1, false),
        ("c4-person", 2, true),
        ("c4-system", 0, true),
    ] {
        let ours_bytes = render_fixture(name);
        let ours = doc(&ours_bytes);
        // Element sprites are 52 px; the legend's 13 px person sprites
        // (shoulders 10.25 px wide) are filtered out.
        let glyphs: Vec<Rect> = our_rects(&ours, "c4-glyph", false)
            .into_iter()
            .filter(|g| g.w > 20.0)
            .collect();
        assert_eq!(
            glyphs.len(),
            persons,
            "{name}: expected {persons} person glyphs, got {glyphs:?}"
        );
        let boxes = our_rects(&ours, "c4-element", true);
        let expected = 38.0 + if caption_shown { 15.09375 } else { 0.0 };
        for glyph in &glyphs {
            let owner = boxes
                .iter()
                .find(|b| {
                    close(b.x + b.w / 2.0, glyph.x + 20.846, 0.02)
                        && close(glyph.y - b.y, expected, 0.02)
                })
                .unwrap_or_else(|| {
                    panic!(
                        "{name}: no element box owns glyph {glyph:?} at offset {expected} (boxes {boxes:?})"
                    )
                });
            assert!(
                close(glyph.y - owner.y, expected, 0.02),
                "{name}: glyph {glyph:?} offset from box top should be {expected}, box {owner:?}"
            );
        }
    }
}

/// Element-less C4 diagrams render in dot mode, titled or not: with no nodes,
/// clusters or edges the layout frame's max X folds to 0.0 (not
/// `f64::NEG_INFINITY`), so the title x stays finite instead of failing in
/// `Scene::push` as a `ResourceLimit`.
#[test]
fn c4_empty_diagrams_render_in_dot_mode() {
    let options = Options {
        layout: LayoutBackend::GraphvizDot,
        ..Options::default()
    };
    let titled = render_dot(
        "@startuml\n!include <C4/C4_Context>\ntitle Empty context\n@enduml\n",
        &options,
    );
    assert!(
        titled.is_ok(),
        "titled element-less C4 must render in dot mode: {titled:?}"
    );
    let untitled = render_dot("@startuml\n!include <C4/C4_Context>\n@enduml\n", &options);
    assert!(
        untitled.is_ok(),
        "untitled element-less C4 must render in dot mode: {untitled:?}"
    );
}

/// The dot-engine C4 title carries `Owner::Title`, exactly as the orthogonal
/// path maps it; it is pre-centred (jar LF position) so `centre_titles` does
/// not re-centre it on the canvas width (the x parity is asserted against the
/// reference in `assert_geometry`).
#[test]
fn c4_dot_title_has_title_owner() {
    use plantuml_rs::adapters::memory::DenyIncludes;
    use plantuml_rs::{BundledFont, Owner, Pipeline, Primitive, SourceDocument};

    let source = std::fs::read_to_string(fixture_dir().join("c4-context.puml")).unwrap();
    let pipeline = Pipeline::new(
        vec![SourceDocument::new("c4-context", source)],
        Options {
            layout: LayoutBackend::GraphvizDot,
            ..Options::default()
        },
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    let scene = &pipeline.scenes()[0];
    let titles: Vec<&Primitive> = scene
        .primitives()
        .iter()
        .enumerate()
        .filter(|(i, prim)| {
            scene.owner(*i) == Some(Owner::Title) && matches!(prim, Primitive::Text { .. })
        })
        .map(|(_, prim)| prim)
        .collect();
    assert!(
        !titles.is_empty(),
        "c4-context dot-mode scene must carry Text primitives under Owner::Title"
    );
}

#[test]
fn dot_mode_is_deterministic() {
    for name in FIXTURES {
        let first = render_fixture(name);
        let second = render_fixture(name);
        assert_eq!(
            first, second,
            "{name}: dot-mode output is not byte-identical across renders"
        );
    }
}

#[test]
fn dot_mode_accent_labels() {
    let bytes = render_fixture("class-accents");
    let svg = String::from_utf8(bytes).unwrap();
    assert!(
        svg.contains("créer(): void"),
        "accented member missing from SVG"
    );
    assert!(
        svg.contains("Facture Émise"),
        "accented class name missing from SVG"
    );
    assert_geometry("class-accents");
}

#[test]
fn dot_mode_respects_limits() {
    // A 10,000-node class graph over an elements budget of 1,000 must be rejected
    // with a ResourceLimit diagnostic (mapped on our side; graphviz-pure has no
    // limits API), and must never panic.
    let mut source = String::from("@startuml\n");
    for i in 0..10_000 {
        source.push_str(&format!("class C{i}\n"));
    }
    source.push_str("@enduml\n");
    let limits = Limits {
        elements: 1_000,
        ..Limits::default()
    };
    let result = render_dot(
        &source,
        &Options {
            layout: LayoutBackend::GraphvizDot,
            limits,
            ..Options::default()
        },
    );
    let err = result.expect_err("over-budget dot-mode render must be rejected");
    assert_eq!(
        err.code,
        DiagnosticCode::ResourceLimit,
        "unexpected diagnostic: {err}"
    );
    // A small graph over a tiny budget is rejected the same way.
    let err = render_dot(
        "@startuml\nclass A\nclass B\nA --> B\n@enduml",
        &Options {
            layout: LayoutBackend::GraphvizDot,
            limits: Limits {
                elements: 2,
                ..Limits::default()
            },
            ..Options::default()
        },
    )
    .expect_err("small over-budget render must be rejected");
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}

#[test]
fn deeply_nested_packages_do_not_overflow_dot_mode() {
    // Mirrors graph_groups.rs `deep_group_trees_are_iterative`: a small stack makes
    // any recursion over the 10,000-level package tree overflow, so dot-mode
    // allocation/emission must traverse packages with an explicit stack (the
    // unit test `emit_deeply_nested_packages_is_iterative` proves `emit` itself
    // handles this depth). The input is well inside the default element budget.
    // graphviz-pure's own DOT parser has a fixed parse-stack depth and rejects
    // nesting this deep with a `Syntax` diagnostic, so a successful render is
    // impossible through the dependency; the regression here is that the
    // pipeline returns that diagnostic instead of aborting on stack overflow.
    let worker = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let depth: usize = 10_000;
            let mut source = String::from("@startuml\n");
            for k in 0..depth {
                source.push_str(&format!("package P{k} {{\n"));
                source.push_str(&format!("class C{k}\n"));
            }
            for _ in 0..depth {
                source.push_str("}\n");
            }
            source.push_str("@enduml\n");
            let result = render_dot(
                &source,
                &Options {
                    layout: LayoutBackend::GraphvizDot,
                    ..Options::default()
                },
            );
            let err = result.expect_err("graphviz-pure cannot parse 10,000-deep nesting");
            assert_eq!(
                err.code,
                DiagnosticCode::Syntax,
                "unexpected diagnostic: {err}"
            );
        })
        .unwrap();
    worker.join().expect("no stack overflow");
}

#[test]
fn deeply_nested_composites_do_not_overflow_dot_mode() {
    // The state parser bounds composite nesting at 16 levels; at that limit the
    // dot-engine path must traverse the cluster tree with explicit stacks (the
    // unit test `emit_deeply_nested_composites_is_iterative` proves `emit`
    // itself handles far deeper trees), so a 256 KB stack must either render
    // the diagram or return a clean diagnostic — never overflow.
    let worker = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let mut source = String::from("@startuml\n");
            for k in 0..16 {
                source.push_str(&format!("state L{k} {{\n  state A{k}\n"));
            }
            for _ in 0..16 {
                source.push_str("}\n");
            }
            source.push_str("@enduml\n");
            let result = render_dot(
                &source,
                &Options {
                    layout: LayoutBackend::GraphvizDot,
                    ..Options::default()
                },
            );
            if let Err(diagnostic) = &result {
                assert!(
                    matches!(
                        diagnostic.code,
                        DiagnosticCode::Syntax
                            | DiagnosticCode::ResourceLimit
                            | DiagnosticCode::UnsupportedFeature
                    ),
                    "unexpected diagnostic: {diagnostic}"
                );
            }
        })
        .unwrap();
    worker.join().expect("no stack overflow");
}

#[test]
fn composite_depth_beyond_the_limit_is_rejected() {
    // 17 levels exceeds the state parser's composite-depth limit: the frontend
    // rejects it with ResourceLimit before any backend runs.
    let mut source = String::from("@startuml\n");
    for k in 0..17 {
        source.push_str(&format!("state L{k} {{\n  state A{k}\n"));
    }
    for _ in 0..17 {
        source.push_str("}\n");
    }
    source.push_str("@enduml\n");
    let err = render_dot(
        &source,
        &Options {
            layout: LayoutBackend::GraphvizDot,
            ..Options::default()
        },
    )
    .expect_err("17-level composite nesting must be rejected");
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}

#[test]
fn deeply_nested_component_packages_do_not_overflow_dot_mode() {
    // Component packages are flat in the frontend: a second nested `package`
    // is rejected with UnsupportedFeature before any backend runs. On a
    // 256 KB stack the pipeline must return that clean diagnostic rather
    // than overflow, and dot-engine allocation/emission iterate packages
    // with plain loops (the unit test `emit_many_packages_is_iterative`
    // proves `emit` itself handles 10,000 packages at this stack size).
    let worker = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let depth: usize = 10_000;
            let mut source = String::from("@startuml\n");
            for k in 0..depth {
                source.push_str(&format!("package P{k} {{\n"));
                source.push_str(&format!("component C{k}\n"));
            }
            for _ in 0..depth {
                source.push_str("}\n");
            }
            source.push_str("@enduml\n");
            let result = render_dot(
                &source,
                &Options {
                    layout: LayoutBackend::GraphvizDot,
                    ..Options::default()
                },
            );
            let err = result.expect_err("nested component packages must be rejected");
            assert!(
                matches!(
                    err.code,
                    DiagnosticCode::Syntax
                        | DiagnosticCode::ResourceLimit
                        | DiagnosticCode::UnsupportedFeature
                ),
                "unexpected diagnostic: {err}"
            );
        })
        .unwrap();
    worker.join().expect("no stack overflow");
}

#[test]
fn deeply_nested_usecase_boundaries_do_not_overflow_dot_mode() {
    // Use-case system boundaries are flat in the frontend: a second nested
    // `rectangle` block is rejected with UnsupportedFeature before any backend
    // runs. On a 256 KB stack the pipeline must return that clean diagnostic
    // rather than overflow, and the dot-engine boundary allocation/emission
    // iterate clusters with plain loops (the unit test
    // `emit_many_boundaries_is_iterative` proves `emit` itself handles 10,000
    // boundaries at this stack size).
    let worker = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(|| {
            let depth: usize = 10_000;
            let mut source = String::from("@startuml\n");
            for k in 0..depth {
                source.push_str(&format!("rectangle \"B{k}\" as B{k} {{\n"));
                source.push_str(&format!("usecase \"U{k}\"\n"));
            }
            for _ in 0..depth {
                source.push_str("}\n");
            }
            source.push_str("@enduml\n");
            let result = render_dot(
                &source,
                &Options {
                    layout: LayoutBackend::GraphvizDot,
                    ..Options::default()
                },
            );
            let err = result.expect_err("nested use-case boundaries must be rejected");
            assert!(
                matches!(
                    err.code,
                    DiagnosticCode::Syntax
                        | DiagnosticCode::ResourceLimit
                        | DiagnosticCode::UnsupportedFeature
                ),
                "unexpected diagnostic: {err}"
            );
        })
        .unwrap();
    worker.join().expect("no stack overflow");
}

#[test]
fn dot_mode_rejects_usecase_stereotype_labels() {
    // The jar converts `<<include>>`-style stereotype text in link labels to
    // «include» and measures the label table on the converted text (probed;
    // see the dot-engine evidence). The dot engine renders labels as plain
    // text, so the construct cannot reproduce the jar's DOT: dot mode must
    // fail loudly with UnsupportedFeature instead of silently diverging.
    let err = render_dot(
        "@startuml\nusecase A\nusecase B\nA ..> B : <<include>>\n@enduml\n",
        &Options {
            layout: LayoutBackend::GraphvizDot,
            ..Options::default()
        },
    )
    .expect_err("stereotype link labels must be rejected in dot mode");
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}
