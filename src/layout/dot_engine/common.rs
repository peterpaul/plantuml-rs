//! Family-agnostic dot-engine geometry mapping.
//!
//! The dot-engine path reproduces the pinned reference jar's `svek.dot` string per family,
//! runs it through `graphviz-pure`, and maps the JSON geometry onto a [`Scene`]. Everything
//! in this module is *family-agnostic*: it depends only on the graphviz JSON shape, the jar's
//! fixed font/marker/cardinality geometry, and the engine-neutral [`PlacedGraph`] interface —
//! never on any one family's domain model. Each family module (`class`, and the future
//! state/component/object/usecase/c4) keeps its own `emit` (DOT string), color allocation,
//! node-box scene mapping, and marker/cardinality *selection* for its relation kinds, and
//! consumes the shared mapping here.
//!
//! The formulas and constants were probed against the pinned jar and recorded in
//! `tests/reference/dot-engine/EVIDENCE.md`; they are carried verbatim from the class slice
//! (Plan 1) so every family reproduces the same geometry the jar does.

use crate::domain::scene::pt;
use crate::layout::geometry::{PlacedCluster, PlacedEdge, PlacedGraph, Route};
use crate::layout::{font_metrics, text};
use crate::{Bounds, Diagnostic, DiagnosticCode, EdgeEnd, Owner, Point, Primitive, Scene};

/// Line height in font units: logical-font clamped ascent 2059 + descent 450 + hhea
/// line gap 67 (`StringBounderEmbeddedFont.LOGICAL_MIN_ASCENT`/`LOGICAL_MIN_DESCENT`).
const LINE_HEIGHT_UNITS: f64 = 2576.0;
const UPEM: f64 = 2048.0;

/// Edge-label font size. The jar's arrow style carries an implicit `FontSize` default of
/// 13 that applies while the diagram font size is the default (14). Every family's `emit`
/// rejects non-default diagram font sizes, so 13 is the only label size ever emitted; it
/// matches the pinned corpus and the orthogonal layout's `role(13.0)` convention.
pub(crate) const LABEL_SIZE: f64 = 13.0;

/// Line height for `size` font units (shared by label tables and cardinality blocks).
pub(crate) fn line_height(size: f64) -> f64 {
    LINE_HEIGHT_UNITS / UPEM * size
}

/// `SvekUtils.pixelToInches`: fixed six decimals of `pixel / 72`.
pub(crate) fn inches(pixel: f64) -> String {
    format!("{:.6}", pixel / 72.0)
}

/// Java `(int)` cast semantics: truncate toward zero.
pub(crate) fn trunc(value: f64) -> i64 {
    value as i64
}

/// `XColor.toHexRGBColor`: `#%06X` of the low 24 bits.
pub(crate) fn hex_color(color: u32) -> String {
    format!("#{:06X}", color & 0xFFFFFF)
}

/// svek node uid for a color slot: `sh{:04}`.
pub(crate) fn uid(color: u32) -> String {
    format!("sh{color:04}")
}

/// Jar `ColorSequence`: starts at 1, first `value()` returns 2.
pub(crate) struct ColorCounter {
    next: u32,
}

impl ColorCounter {
    pub(crate) fn new() -> Self {
        Self { next: 1 }
    }

    pub(crate) fn value(&mut self) -> u32 {
        self.next += 1;
        self.next
    }
}

/// Maps a `graphviz-pure` error onto the existing [`Diagnostic`] codes: parse failures are
/// `Syntax`, allocation failures are `ResourceLimit`, everything else is `UnsupportedFeature`.
pub(crate) fn map_graphviz_error(error: graphviz_pure::GraphvizError) -> Diagnostic {
    let code = match error.kind() {
        graphviz_pure::GraphvizErrorKind::Syntax => DiagnosticCode::Syntax,
        graphviz_pure::GraphvizErrorKind::Allocation => DiagnosticCode::ResourceLimit,
        _ => DiagnosticCode::UnsupportedFeature,
    };
    Diagnostic::new(code, error.to_string())
}

/// The single `UnsupportedFeature` raised when the JSON geometry is present but malformed
/// (a missing/malformed field the family's `emit` must have produced).
pub(crate) fn geometry_error() -> Diagnostic {
    Diagnostic::new(
        DiagnosticCode::UnsupportedFeature,
        "dot layout produced unexpected geometry",
    )
}

/// Top margin of the ink when a title is present (probed: the topmost ink always lands
/// at y = 45.609 in the reference SVGs).
pub(crate) const TITLED_TOP_MARGIN: f64 = 45.609;
/// Diagram title baseline (probed: 24.533 in every titled reference SVG; the ink
/// origin above reserves TITLED_TOP_MARGIN below it, so the title never overlaps).
pub(crate) const TITLE_BASELINE: f64 = 24.533;
/// Ink margin when the minimum is achieved by a node box; 6 when a spline control point
/// or a cluster frame achieves it (probed across all fixtures, see EVIDENCE.md).
const NODE_INK_MARGIN: f64 = 7.0;
const OTHER_INK_MARGIN: f64 = 6.0;
/// Cluster header band height and the cluster title baseline below the frame top.
const CLUSTER_HEADER_HEIGHT: f64 = 23.609;
const CLUSTER_TITLE_BASELINE_OFFSET: f64 = 16.533;
/// Main edge label baseline below the label box centre.
const LABEL_BASELINE_OFFSET: f64 = 5.495;
/// `SvekEdge` label margin; 6 when the edge is a self-loop.
pub(crate) const LABEL_MARGIN: f64 = 1.0;
pub(crate) const SELF_LABEL_MARGIN: f64 = 6.0;
/// Cardinality baseline below the (collision-resolved) TextBlock origin:
/// `AtomText.drawU` draws at `rectHeight - descent` with the logical clamps
/// (ascent 2059, descent 450, line gap 67), so `2576 - 450` over UPEM.
const CARDINALITY_BASELINE_OFFSET: f64 = (LINE_HEIGHT_UNITS - 450.0) / UPEM * LABEL_SIZE;
/// Node margin in `SvekEdge.manageCollision`: cardinality labels are pushed out
/// of node rectangles expanded by this on every side.
const CARDINALITY_NODE_MARGIN: f64 = 8.0;
/// Reference arrowhead geometry (probed, differs from `layout::head`/`diamond`):
/// filled head base 9 back, half-width 4, dip 5 back; hollow head 18 back, half-width
/// 6; diamond far vertex 12 back, sides 6 back, half-width 4.
const FILLED_HEAD_LENGTH: f64 = 9.0;
const FILLED_HEAD_HALF_WIDTH: f64 = 4.0;
const FILLED_HEAD_DIP: f64 = 5.0;
const HOLLOW_HEAD_LENGTH: f64 = 18.0;
const HOLLOW_HEAD_HALF_WIDTH: f64 = 6.0;
const DIAMOND_LENGTH: f64 = 12.0;
const DIAMOND_HALF_WIDTH: f64 = 4.0;
const DIAMOND_SIDE: f64 = 6.0;

fn parse_pair(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn parse_quad(text: &str) -> Option<(f64, f64, f64, f64)> {
    let mut parts = text.split(',');
    Some((
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ))
}

fn table_dimensions(html: Option<&str>) -> Option<(f64, f64)> {
    let html = html?;
    let width = html
        .split("WIDTH=\"")
        .nth(1)?
        .split('"')
        .next()?
        .parse()
        .ok()?;
    let height = html
        .split("HEIGHT=\"")
        .nth(1)?
        .split('"')
        .next()?
        .parse()
        .ok()?;
    Some((width, height))
}

fn get_string<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

fn get_number(value: &serde_json::Value, key: &str) -> Option<f64> {
    let raw = value.get(key)?;
    raw.as_f64()
        .or_else(|| raw.as_str().and_then(|text| text.parse().ok()))
}

/// A graphviz label box: the `lp`/`*_lp` centre point minus the HTML table's
/// `WIDTH`/`HEIGHT`, converted to a top-left [`Bounds`].
pub(crate) fn label_box(edge: &serde_json::Value, lp_key: &str, html_key: &str) -> Option<Bounds> {
    let lp = get_string(edge, lp_key).and_then(parse_pair)?;
    let (width, height) = table_dimensions(get_string(edge, html_key))?;
    Some(Bounds {
        x: lp.0 - width / 2.0,
        y: lp.1 - height / 2.0,
        width,
        height,
    })
}

/// Which kind of ink achieves an axis minimum (see [`NODE_INK_MARGIN`]).
#[derive(Clone, Copy, PartialEq)]
enum Achiever {
    Node,
    Other,
}

fn ink_margin(achiever: Achiever) -> f64 {
    match achiever {
        Achiever::Node => NODE_INK_MARGIN,
        Achiever::Other => OTHER_INK_MARGIN,
    }
}

/// Extracts node bounds, cluster frames and spline edges from the graphviz JSON.
///
/// The family supplies the identity maps its `emit` produced — `node_uids[i]` is the DOT uid
/// (`shNNNN`) of node `i`, `cluster_frames[i]` the frame name (`clusterN`) of cluster `i`,
/// `edge_order[json_position]` the model relation index of that JSON edge, and
/// `edge_endpoints[relation]` the `(dot_start, dot_end)` node indices the JSON edge must
/// connect — plus the optional diagram `title`. Everything else (ink origin, flip, spline
/// assembly, cluster header bands) is family-agnostic.
pub(crate) fn extract_placed(
    node_uids: &[String],
    cluster_frames: &[String],
    edge_order: &[usize],
    edge_endpoints: &[(usize, usize)],
    title: Option<&str>,
    value: &serde_json::Value,
) -> Result<PlacedGraph, Diagnostic> {
    let Some((_bb_x1, bb_y1, _bb_x2, bb_y2)) = get_string(value, "bb").and_then(parse_quad) else {
        return Err(geometry_error());
    };
    let Some(objects) = value.get("objects").and_then(serde_json::Value::as_array) else {
        return Err(geometry_error());
    };
    let Some(json_edges) = value.get("edges").and_then(serde_json::Value::as_array) else {
        return Err(geometry_error());
    };
    // uid -> model node index; cluster frame name -> model cluster index.
    let mut node_by_uid: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for (index, uid) in node_uids.iter().enumerate() {
        node_by_uid.insert(uid.clone(), index);
    }
    let mut package_by_frame: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    for (index, frame) in cluster_frames.iter().enumerate() {
        package_by_frame.insert(frame.clone(), index);
    }

    // Convert a dot-space point to scene coordinates under the translation, and
    // accumulate the ink minimum (node boxes, real cluster frames, spline points)
    // tracking whether a node box achieves each axis minimum.
    struct Ink {
        min_x: f64,
        min_top: f64,
        x_achiever: Achiever,
        top_achiever: Achiever,
    }
    let mut ink: Option<Ink> = None;
    let note = |ink: &mut Option<Ink>, x: f64, top: f64, achiever: Achiever| match ink.as_mut() {
        None => {
            *ink = Some(Ink {
                min_x: x,
                min_top: top,
                x_achiever: achiever,
                top_achiever: achiever,
            })
        }
        Some(current) => {
            if x < current.min_x {
                current.min_x = x;
                current.x_achiever = achiever;
            }
            if top < current.min_top {
                current.min_top = top;
                current.top_achiever = achiever;
            }
        }
    };

    let mut node_bounds: Vec<Option<Bounds>> = vec![None; node_uids.len()];
    let mut cluster_bounds: Vec<Option<Bounds>> = vec![None; cluster_frames.len()];
    // First pass: raw dot-space extents (untranslated), then translate once the
    // offsets are known.
    struct RawNode {
        center_x: f64,
        center_y: f64,
        width: f64,
        height: f64,
    }
    let mut raw_nodes: Vec<Option<RawNode>> = std::iter::repeat_with(|| None)
        .take(node_uids.len())
        .collect();
    struct RawCluster {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    }
    let mut raw_clusters: Vec<Option<RawCluster>> = std::iter::repeat_with(|| None)
        .take(cluster_frames.len())
        .collect();
    for object in objects {
        if let Some(name) = get_string(object, "name") {
            if let Some(&index) = node_by_uid.get(name) {
                let (Some((cx, cy)), Some(width), Some(height)) = (
                    get_string(object, "pos").and_then(parse_pair),
                    get_number(object, "width"),
                    get_number(object, "height"),
                ) else {
                    return Err(geometry_error());
                };
                let (w, h) = (width * 72.0, height * 72.0);
                note(
                    &mut ink,
                    cx - w / 2.0,
                    bb_y2 - (cy + h / 2.0),
                    Achiever::Node,
                );
                raw_nodes[index] = Some(RawNode {
                    center_x: cx,
                    center_y: cy,
                    width: w,
                    height: h,
                });
            } else if let Some(&index) = package_by_frame.get(name) {
                let Some((x1, y1, x2, y2)) = get_string(object, "bb").and_then(parse_quad) else {
                    return Err(geometry_error());
                };
                note(&mut ink, x1, bb_y2 - y2, Achiever::Other);
                raw_clusters[index] = Some(RawCluster { x1, y1, x2, y2 });
            }
        }
    }
    // Spline points feed the ink minimum too; collect raw point lists first.
    struct RawEdge {
        relation: usize,
        points: Vec<(f64, f64)>,
        label: Option<Bounds>,
        tail_label: Option<Bounds>,
        head_label: Option<Bounds>,
    }
    let mut raw_edges: Vec<RawEdge> = Vec::with_capacity(json_edges.len());
    for (json_index, edge) in json_edges.iter().enumerate() {
        let Some(&relation) = edge_order.get(json_index) else {
            return Err(geometry_error());
        };
        let (dot_start, dot_end) = edge_endpoints[relation];
        let (Some(tail), Some(head)) = (
            edge.get("tail").and_then(serde_json::Value::as_u64),
            edge.get("head").and_then(serde_json::Value::as_u64),
        ) else {
            return Err(geometry_error());
        };
        let tail_obj = objects
            .get(usize::try_from(tail).map_err(|_| geometry_error())?)
            .ok_or_else(geometry_error)?;
        let head_obj = objects
            .get(usize::try_from(head).map_err(|_| geometry_error())?)
            .ok_or_else(geometry_error)?;
        let tail_name = get_string(tail_obj, "name");
        let head_name = get_string(head_obj, "name");
        if node_by_uid.get(tail_name.unwrap_or_default()).copied() != Some(dot_start)
            || node_by_uid.get(head_name.unwrap_or_default()).copied() != Some(dot_end)
        {
            return Err(geometry_error());
        }
        let Some(pos_text) = get_string(edge, "pos") else {
            return Err(geometry_error());
        };
        let mut points: Vec<(f64, f64)> = Vec::new();
        for token in pos_text.split_whitespace() {
            let Some(point) = parse_pair(token) else {
                return Err(geometry_error());
            };
            note(&mut ink, point.0, bb_y2 - point.1, Achiever::Other);
            points.push(point);
        }
        raw_edges.push(RawEdge {
            relation,
            points,
            label: label_box(edge, "lp", "label"),
            tail_label: label_box(edge, "tail_lp", "taillabel"),
            head_label: label_box(edge, "head_lp", "headlabel"),
        });
    }
    let Some(ink) = ink else {
        // No nodes, clusters or edges: an empty scene (title only).
        return Ok(PlacedGraph {
            nodes: Vec::new(),
            clusters: Vec::new(),
            edges: Vec::new(),
        });
    };
    let ox = ink_margin(ink.x_achiever) - ink.min_x;
    let oy = if title.is_some() {
        TITLED_TOP_MARGIN - ink.min_top
    } else {
        ink_margin(ink.top_achiever) - ink.min_top
    };
    let flip = |p: (f64, f64)| pt(p.0 + ox, bb_y2 - p.1 + oy - bb_y1);
    for (index, raw) in raw_nodes.iter().enumerate() {
        let Some(raw) = raw else {
            return Err(geometry_error());
        };
        let top_left = flip((
            raw.center_x - raw.width / 2.0,
            raw.center_y + raw.height / 2.0,
        ));
        node_bounds[index] = Some(Bounds {
            x: top_left.x,
            y: top_left.y,
            width: raw.width,
            height: raw.height,
        });
    }
    for (index, raw) in raw_clusters.iter().enumerate() {
        let Some(raw) = raw else {
            return Err(geometry_error());
        };
        let top_left = flip((raw.x1, raw.y2));
        cluster_bounds[index] = Some(Bounds {
            x: top_left.x,
            y: top_left.y,
            width: raw.x2 - raw.x1,
            height: raw.y2 - raw.y1,
        });
    }
    let convert_box = |b: Bounds| Bounds {
        x: b.x + ox,
        y: bb_y2 - (b.y + b.height) + oy - bb_y1,
        width: b.width,
        height: b.height,
    };
    // JSON edges follow emit order (edge_order); restore model order so render zips
    // relations and edges correctly.
    let mut edges: Vec<Option<PlacedEdge>> = std::iter::repeat_with(|| None)
        .take(edge_endpoints.len())
        .collect();
    for raw in raw_edges {
        if raw.points.len() < 4 || (raw.points.len() - 1) % 3 != 0 {
            return Err(geometry_error());
        }
        let converted: Vec<Point> = raw.points.iter().map(|&p| flip(p)).collect();
        let start = converted[0];
        let mut segments: Vec<[Point; 3]> = Vec::with_capacity(converted.len() / 3);
        for triple in converted[1..].as_chunks::<3>().0 {
            segments.push([triple[0], triple[1], triple[2]]);
        }
        let slot = edges.get_mut(raw.relation).ok_or_else(geometry_error)?;
        if slot.is_some() {
            return Err(geometry_error());
        }
        *slot = Some(PlacedEdge {
            route: Route::Spline { start, segments },
            label: raw.label.map(convert_box),
            from_label: raw.tail_label.map(convert_box),
            to_label: raw.head_label.map(convert_box),
        });
    }
    let edges: Vec<PlacedEdge> = edges
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(geometry_error)?;
    Ok(PlacedGraph {
        nodes: node_bounds
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(geometry_error)?,
        clusters: cluster_bounds
            .into_iter()
            .map(|bounds| {
                bounds.map(|bounds| PlacedCluster {
                    bounds,
                    header: Bounds {
                        x: bounds.x,
                        y: bounds.y,
                        width: 0.0,
                        height: CLUSTER_HEADER_HEIGHT,
                    },
                })
            })
            .collect::<Option<Vec<_>>>()
            .ok_or_else(geometry_error)?,
        edges,
    })
}

/// Strict rectangle overlap, mirroring `XRectangle2D.intersects`.
fn rects_intersect(a: Bounds, b: Bounds) -> bool {
    a.width > 0.0
        && a.height > 0.0
        && b.width > 0.0
        && b.height > 0.0
        && b.x < a.x + a.width
        && b.x + b.width > a.x
        && b.y < a.y + a.height
        && b.y + b.height > a.y
}

/// `PositionableUtils.moveAwayFrom`: slide `label` along the vector from the
/// (margin-expanded) node's centre to the label's centre by the smallest factor
/// found with `max` doubling from 0.1 and exactly five bisection steps, so the
/// label just clears the node. `node` must already carry the margin.
pub(crate) fn move_away_from(node: Bounds, label: Bounds) -> Bounds {
    let delta_x = label.x + label.width / 2.0 - (node.x + node.width / 2.0);
    let delta_y = label.y + label.height / 2.0 - (node.y + node.height / 2.0);
    if delta_x == 0.0 && delta_y == 0.0 {
        // Coincident centres: the jar's search never terminates; keep the label
        // rather than hang.
        return label;
    }
    let shifted = |factor: f64| Bounds {
        x: label.x + delta_x * factor,
        y: label.y + delta_y * factor,
        width: label.width,
        height: label.height,
    };
    let mut max = 0.1;
    while rects_intersect(node, shifted(max)) {
        max *= 2.0;
    }
    let mut min = 0.0;
    for _ in 0..5 {
        let candidate = (min + max) / 2.0;
        if rects_intersect(node, shifted(candidate)) {
            min = candidate;
        } else {
            max = candidate;
        }
    }
    shifted((min + max) / 2.0)
}

/// Resolve a cardinality label's origin against every node, in node order,
/// mirroring `SvekEdge.manageCollision`.
pub(crate) fn resolve_cardinality_origin(block: Bounds, nodes: &[Bounds]) -> Point {
    let mut current = block;
    for node in nodes {
        let expanded = Bounds {
            x: node.x - CARDINALITY_NODE_MARGIN,
            y: node.y - CARDINALITY_NODE_MARGIN,
            width: node.width + 2.0 * CARDINALITY_NODE_MARGIN,
            height: node.height + 2.0 * CARDINALITY_NODE_MARGIN,
        };
        if rects_intersect(expanded, current) {
            current = move_away_from(expanded, current);
        }
    }
    pt(current.x, current.y)
}

/// A reference arrowhead/diamond marker at one end of a spline. The family selects which
/// marker (if any) sits at each end from its relation kinds; the geometry is shared.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Marker {
    FilledHead,
    HollowHead,
    Diamond,
}

/// Unit vector from `from` to `to`; an error when the two coincide.
fn unit(to: Point, from: Point) -> Result<Point, Diagnostic> {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let length = (dx * dx + dy * dy).sqrt();
    if !(length.is_finite() && length > 1e-9) {
        return Err(geometry_error());
    }
    Ok(pt(dx / length, dy / length))
}

fn shift_point(p: Point, dir: Point, length: f64) -> Point {
    pt(p.x - dir.x * length, p.y - dir.y * length)
}

/// Trim the terminal ends by the marker geometry; markers themselves are drawn at the
/// untrimmed dot endpoints (the tips). Trimming moves each endpoint and its adjacent
/// control point by the same vector (the reference spline keeps the remaining curve
/// shape). `dir_start`/`dir_end` are the unit directions computed from the *untrimmed*
/// geometry. Returns the trimmed start point; the trimmed end is `segments.last()[2]`.
pub(crate) fn trim_spline(
    start: Point,
    segments: &mut [[Point; 3]],
    dir_start: Point,
    dir_end: Point,
    start_marker: Option<Marker>,
    end_marker: Option<Marker>,
) -> Point {
    let mut start = start;
    let start_len = match start_marker {
        Some(Marker::Diamond) => Some(DIAMOND_LENGTH),
        Some(Marker::HollowHead) => Some(HOLLOW_HEAD_LENGTH),
        _ => None,
    };
    if let Some(length) = start_len {
        start = shift_point(start, dir_start, length);
        segments.first_mut().expect("non-empty segments")[0] =
            shift_point(segments[0][0], dir_start, length);
    }
    let end_len = match end_marker {
        Some(Marker::FilledHead) => Some(FILLED_HEAD_DIP),
        Some(Marker::HollowHead) => Some(HOLLOW_HEAD_LENGTH),
        _ => None,
    };
    if let Some(length) = end_len {
        let mut end = segments.last().expect("non-empty segments")[2];
        end = shift_point(end, dir_end, length);
        segments.last_mut().expect("non-empty segments")[1] = shift_point(
            segments.last().expect("non-empty segments")[1],
            dir_end,
            length,
        );
        segments.last_mut().expect("non-empty segments")[2] = end;
    }
    start
}

fn filled_head(scene: &mut Scene, tip: Point, dir: Point) -> Result<(), Diagnostic> {
    let perp = pt(-dir.y, dir.x);
    let at = |along: f64, across: f64| {
        pt(
            tip.x - dir.x * along + perp.x * across,
            tip.y - dir.y * along + perp.y * across,
        )
    };
    scene.push(Primitive::Polygon {
        points: vec![
            tip,
            at(FILLED_HEAD_LENGTH, FILLED_HEAD_HALF_WIDTH),
            at(FILLED_HEAD_DIP, 0.0),
            at(FILLED_HEAD_LENGTH, -FILLED_HEAD_HALF_WIDTH),
        ],
        fill: scene.presentation().line_color.clone(),
    })
}

fn hollow_head(scene: &mut Scene, tip: Point, dir: Point) -> Result<(), Diagnostic> {
    let perp = pt(-dir.y, dir.x);
    let at = |along: f64, across: f64| {
        pt(
            tip.x - dir.x * along + perp.x * across,
            tip.y - dir.y * along + perp.y * across,
        )
    };
    scene.push(Primitive::Polygon {
        points: vec![
            tip,
            at(HOLLOW_HEAD_LENGTH, HOLLOW_HEAD_HALF_WIDTH),
            at(HOLLOW_HEAD_LENGTH, -HOLLOW_HEAD_HALF_WIDTH),
        ],
        fill: scene.presentation().background_color.clone(),
    })
}

fn diamond_ref(scene: &mut Scene, tip: Point, dir: Point, filled: bool) -> Result<(), Diagnostic> {
    let perp = pt(-dir.y, dir.x);
    let at = |along: f64, across: f64| {
        pt(
            tip.x - dir.x * along + perp.x * across,
            tip.y - dir.y * along + perp.y * across,
        )
    };
    scene.push(Primitive::Polygon {
        points: vec![
            tip,
            at(DIAMOND_SIDE, DIAMOND_HALF_WIDTH),
            at(DIAMOND_LENGTH, 0.0),
            at(DIAMOND_SIDE, -DIAMOND_HALF_WIDTH),
        ],
        fill: if filled {
            scene.presentation().line_color.clone()
        } else {
            scene.presentation().background_color.clone()
        },
    })
}

/// A placed cluster's family-supplied title text (the shared renderer draws the frame,
/// the header band and the bold title at the jar's fixed offsets).
pub(crate) struct CommonCluster<'a> {
    pub label: &'a str,
}

/// A placed edge's family-supplied inputs: the shared renderer draws the spline, the
/// markers, the main label and the cardinality labels at the jar's fixed offsets. The
/// family decides the marker selection, the dash flag and the endpoint owner mapping.
pub(crate) struct CommonEdge<'a> {
    /// Main edge label text (empty → no label drawn).
    pub label: &'a str,
    /// Model `from`-end cardinality text (None/empty → skipped).
    pub from_cardinality: Option<&'a str>,
    /// Model `to`-end cardinality text.
    pub to_cardinality: Option<&'a str>,
    /// Whether the arrow was written reversed (`to` is the written left-hand name).
    pub reversed: bool,
    /// Node index attached to the model `from` end (endpoint-label owner mapping).
    pub from_node: usize,
    /// Node index attached to the model `to` end.
    pub to_node: usize,
    /// Dashed spline stroke.
    pub dashed: bool,
    /// Marker drawn at the spline start.
    pub start_marker: Option<Marker>,
    /// Marker drawn at the spline end.
    pub end_marker: Option<Marker>,
}

/// Renders the family-agnostic part of a placed dot-engine graph onto `scene`: the diagram
/// title, every cluster frame + bold title, and every edge's spline, markers, main label and
/// cardinality labels. The family then draws its own node boxes (z-order: nodes last, as in
/// the reference). `clusters`/`edges` are zipped positionally with `placed.clusters`/
/// `placed.edges`; the family builds one entry per model element in the same order.
pub(crate) fn render_placed_common<M: crate::TextMeasurer>(
    scene: &mut Scene,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    placed: &PlacedGraph,
    clusters: &[CommonCluster<'_>],
    edges: &[CommonEdge<'_>],
) -> Result<(), Diagnostic> {
    if let Some(title) = title {
        // The jar fixes the title baseline; `draw_title` takes a top, so back the
        // ascent out of it. (The orthogonal path instead draws at a fixed top and
        // pushes the content down afterwards.)
        let first_line = title.split('\n').next().unwrap_or("");
        let top = TITLE_BASELINE - text::measure(&text::bold(m), first_line)?.ascent;
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, top)
        })?;
    }
    let font_size = m.presentation.font_size;
    for (index, (cluster, info)) in placed.clusters.iter().zip(clusters).enumerate() {
        let header_width = font_metrics::measure_bold(info.label, font_size).width + 12.0;
        let header = Bounds {
            x: cluster.bounds.x,
            y: cluster.bounds.y,
            width: header_width,
            height: CLUSTER_HEADER_HEIGHT,
        };
        scene.with_owner(Owner::Group(index), |scene| {
            scene.package(cluster.bounds, header)?;
            let bold_m = text::bold(m);
            let baseline = cluster.bounds.y + CLUSTER_TITLE_BASELINE_OFFSET;
            let top = baseline - text::measure(&bold_m, info.label)?.ascent;
            text::draw(scene, &bold_m, info.label, cluster.bounds.x + 4.0, top)
        })?;
    }
    let label_m = m.role(LABEL_SIZE);
    for (edge_index, (edge, info)) in placed.edges.iter().zip(edges).enumerate() {
        let Route::Spline { start, segments } = &edge.route else {
            return Err(geometry_error());
        };
        if segments.is_empty() {
            return Err(geometry_error());
        }
        let last = segments.last().unwrap();
        let first = segments.first().unwrap();
        let end_tip = last[2];
        let start_tip = *start;
        let dir_end = unit(end_tip, last[1])?;
        let dir_start = unit(start_tip, first[0])?;
        let mut segments = segments.clone();
        let start = trim_spline(
            start_tip,
            &mut segments,
            dir_start,
            dir_end,
            info.start_marker,
            info.end_marker,
        );
        scene.with_owner(Owner::Edge(edge_index), |scene| {
            scene.push(Primitive::Bezier {
                start,
                segments,
                dashed: info.dashed,
            })?;
            if let Some(Marker::Diamond) = info.start_marker {
                diamond_ref(scene, start_tip, dir_start, true)?;
            }
            if let Some(Marker::HollowHead) = info.start_marker {
                hollow_head(scene, start_tip, dir_start)?;
            }
            if let Some(Marker::FilledHead) = info.end_marker {
                filled_head(scene, end_tip, dir_end)?;
            }
            if let Some(Marker::HollowHead) = info.end_marker {
                hollow_head(scene, end_tip, dir_end)?;
            }
            Ok(())
        })?;
        if let Some(rect) = edge.label {
            let text = info.label;
            if !text.is_empty() {
                let margin = if info.from_node == info.to_node {
                    SELF_LABEL_MARGIN
                } else {
                    LABEL_MARGIN
                };
                scene.with_owner(Owner::EdgeLabel(edge_index), |scene| {
                    let baseline = rect.y + rect.height / 2.0 + LABEL_BASELINE_OFFSET;
                    let top = baseline - text::measure(&label_m, text)?.ascent;
                    text::draw(scene, &label_m, text, rect.x + margin, top)
                })?;
            }
        }
        for (text, rect, owner) in [
            (
                if info.reversed {
                    info.to_cardinality
                } else {
                    info.from_cardinality
                },
                edge.from_label,
                Owner::EndpointLabel {
                    edge: edge_index,
                    end: if info.reversed {
                        EdgeEnd::Target
                    } else {
                        EdgeEnd::Source
                    },
                    node: Some(if info.reversed {
                        info.to_node
                    } else {
                        info.from_node
                    }),
                },
            ),
            (
                if info.reversed {
                    info.from_cardinality
                } else {
                    info.to_cardinality
                },
                edge.to_label,
                Owner::EndpointLabel {
                    edge: edge_index,
                    end: if info.reversed {
                        EdgeEnd::Source
                    } else {
                        EdgeEnd::Target
                    },
                    node: Some(if info.reversed {
                        info.from_node
                    } else {
                        info.to_node
                    }),
                },
            ),
        ] {
            if let (Some(text), Some(rect)) = (text, rect)
                && !text.is_empty()
            {
                // `SvekEdge.manageCollision`: the label starts at the dot label
                // box top-left (the min of the first `points=` after the label
                // color in dot's SVG), then is pushed out of every node
                // rectangle expanded by `CARDINALITY_NODE_MARGIN`, in node order.
                let metrics = text::measure(&label_m, text)?;
                let block = Bounds {
                    x: rect.x,
                    y: rect.y,
                    width: metrics.width,
                    height: line_height(LABEL_SIZE).max(10.0),
                };
                let origin = resolve_cardinality_origin(block, &placed.nodes);
                scene.with_owner(owner, |scene| {
                    let baseline = origin.y + CARDINALITY_BASELINE_OFFSET;
                    let top = baseline - metrics.ascent;
                    text::draw(scene, &label_m, text, origin.x, top)
                })?;
            }
        }
    }
    Ok(())
}
