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

/// The jar's logical ascent/descent at `size` (2126/2048 and 450/2048 of the
/// point size; their sum is [`line_height`]). C4 text stacks its baselines
/// with these, not with the TTF face constants `draw_run` uses to position
/// glyphs.
pub(crate) fn jar_ascent(size: f64) -> f64 {
    (LINE_HEIGHT_UNITS - 450.0) / UPEM * size
}

pub(crate) fn jar_descent(size: f64) -> f64 {
    450.0 / UPEM * size
}

/// `SvekUtils.pixelToInches`: six fixed decimals of `pixel / 72`. Java's
/// `String.format("%.6f")` rounds the exact decimal value half-up; Rust's `{:.6}` is
/// half-even and differs on exact ties (the c4 fixtures contain 0.9765625, which the jar
/// prints as `0.976563`). Scaling to integer millionths first reproduces the jar: tie
/// quotients are exact dyadic products, so the comparison is exact.
pub(crate) fn inches(pixel: f64) -> String {
    let scaled = pixel / 72.0 * 1_000_000.0;
    let floor = scaled.floor();
    let units = if scaled - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    } as i64;
    format!("{}.{:06}", units / 1_000_000, units % 1_000_000)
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
#[derive(Clone, Copy)]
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

/// The jar's `getOrderedLinks`/`addLinkNew` ordering, generalized over any model
/// whose links connect two node indices: links sharing an unordered pair group
/// together; a new link is inserted directly after the contiguous run of its
/// group, or appended when the run reaches the end. Returns model indices in
/// emission (and color-allocation) order.
pub(crate) fn ordered_link_indices<T>(
    items: &[T],
    pair: impl Fn(&T) -> (usize, usize),
) -> Vec<usize> {
    let mut order: Vec<usize> = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let target = pair(item);
        let mut placed = false;
        for (position, &other) in order.iter().enumerate() {
            if pair(&items[other]) == target {
                let mut end = position;
                while end < order.len() && pair(&items[order[end]]) == target {
                    end += 1;
                }
                order.insert(end, index);
                placed = true;
                break;
            }
        }
        if !placed {
            order.push(index);
        }
    }
    order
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

/// Extra margin reserved below a diagram title, on top of the ink margin of the
/// achieving ink: the topmost ink lands at `this + ink_margin(achiever)`. Probed:
/// titled class fixtures pin it at y = 45.609 with a node-box achiever (margin 7);
/// titled state fixtures at 44.609 with a pseudostate-glyph achiever (margin 6),
/// so the title block adds a fixed amount rather than pinning an absolute y.
/// (The ink origin above reserves this below the title baseline, so the title
/// never overlaps.)
pub(crate) const TITLE_BLOCK_HEIGHT: f64 = 38.609;
/// Diagram title baseline (probed: 24.533 in every titled reference SVG; the ink
/// origin reserves [`TITLE_BLOCK_HEIGHT`] plus the ink margin below it, so the
/// title never overlaps).
pub(crate) const TITLE_BASELINE: f64 = 24.533;
/// Ink margin when the minimum is achieved by a node box; 6 when a spline control point
/// or a cluster frame achieves it (probed across all fixtures, see EVIDENCE.md).
const NODE_INK_MARGIN: f64 = 7.0;
const OTHER_INK_MARGIN: f64 = 6.0;
/// The graphviz JSON rounds node geometry and `bb` to five significant figures. Because
/// `bb` tightly encloses the drawn ink, the true distance from the `bb` top to the
/// topmost tracked ink is zero, but the rounding can turn that measured distance into a
/// small nonzero value (up to ~0.01 px at diagram scales; probed ≤ 0.006 across the
/// fixture set, see EVIDENCE.md). That artifact shifts every scene y coordinate, and the
/// tight 0.01 tolerance on cardinality anchors cannot absorb it once output rounding is
/// added. Clamp sub-epsilon top distances to zero. The x axis is deliberately left as
/// measured: its parity tolerance is looser (0.02) and `bb_x1` is legitimately negative
/// when splines reach left of the origin (probed: class-class-routing pins at x = -13.27),
/// so zeroing it would be wrong in general. Cluster fixtures achieve `min_top` at 8.0 from
/// edge-label ink the extractor does not track; that value is preserved (8.0 ≫ epsilon).
const INK_TOP_ROUNDING_EPSILON: f64 = 0.02;
/// Cluster header band height and the cluster title baseline below the frame top.
const CLUSTER_HEADER_HEIGHT: f64 = 23.609;
const CLUSTER_TITLE_BASELINE_OFFSET: f64 = 16.533;
/// State composite band height (line height + 5), the corner radius shared by the
/// band and the frame, and the baseline of the centred regular title below the
/// frame top (probed against the reference jar; see EVIDENCE.md).
const STATE_CLUSTER_BAND_HEIGHT: f64 = 22.609375;
const STATE_CLUSTER_RADIUS: f64 = 12.5;
const STATE_CLUSTER_TITLE_BASELINE_OFFSET: f64 = 18.534;
/// Main edge label baseline below the label box centre.
const LABEL_BASELINE_OFFSET: f64 = 5.495;
/// State-family edge-label baseline below the label box top, per the `margin` term: the
/// first line's baseline sits `margin + this` below the box top (`gap + ascent` at the
/// label size: `(2576 - 450) / 2048 · 13`), stepping one line height per line. Equals
/// [`CARDINALITY_BASELINE_OFFSET`]; named separately because the two rules are unrelated
/// in the jar. Added with the state slice.
const STATE_LABEL_BASELINE: f64 = (LINE_HEIGHT_UNITS - 450.0) / UPEM * LABEL_SIZE;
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

/// The spline points of an edge's `_draw_` `b` op, if present and well-formed:
/// the start point followed by cubic control triples (validated later by the
/// segment-shape check in [`extract_placed`]). A malformed or absent `_draw_`
/// returns `None` so the caller falls back to `pos`.
fn draw_points(edge: &serde_json::Value) -> Option<Vec<(f64, f64)>> {
    let draws = edge.get("_draw_")?.as_array()?;
    for draw in draws {
        if get_string(draw, "op") != Some("b") {
            continue;
        }
        let mut points = Vec::new();
        for point in draw.get("points")?.as_array()? {
            let pair = point.as_array()?;
            let (Some(x), Some(y)) = (
                pair.first().and_then(serde_json::Value::as_f64),
                pair.get(1).and_then(serde_json::Value::as_f64),
            ) else {
                return None;
            };
            points.push((x, y));
        }
        return if points.len() >= 4 && (points.len() - 1) % 3 == 0 {
            Some(points)
        } else {
            None
        };
    }
    None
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

fn ink_margin(achiever: Achiever, rect_ink_inset: bool) -> f64 {
    // With the rect inset, rectangle ink is already measured 1 px beyond the
    // box, so the base margin (6) pins a rect achiever at 7.0 as before.
    if rect_ink_inset {
        return OTHER_INK_MARGIN;
    }
    match achiever {
        Achiever::Node => NODE_INK_MARGIN,
        Achiever::Other => OTHER_INK_MARGIN,
    }
}

/// The identity maps a family's `emit` produced, supplied to [`extract_placed`]:
/// `node_uids[i]` is the DOT uid (`shNNNN`) of node `i`, `node_glyphs[i]` whether
/// node `i` is drawn as a pseudostate glyph rather than a node box (glyph ink
/// counts toward the margin as "other" ink), `cluster_frames[i]` the frame name
/// (`clusterN`) of cluster `i`, `cluster_node_ink` whether the family's cluster
/// frame ink counts as node-box ink (margin 7) rather than other ink (margin 6)
/// — state composite frames do (probed: state-composites pins its frame at
/// x = 7.0) while class package frames do not (probed: class-class-packages
/// pins its package rule at x = 6.0), `edge_order[json_position]` the model
/// relation index of that JSON edge, and `edge_endpoints[relation]` the
/// `(dot_start, dot_end)` node indices the JSON edge must connect.
pub(crate) struct PlacedIdentity<'a> {
    pub node_uids: &'a [String],
    pub node_glyphs: &'a [bool],
    pub cluster_frames: &'a [String],
    pub cluster_node_ink: bool,
    /// C4 only: rectangle ink (Box nodes and boundary frames) extends 1 px
    /// beyond the DOT box in the jar's `LimitFinder` (`URectangle` contributes
    /// `x−1`, `y−1`), while Database/Queue silhouettes are paths and
    /// contribute exact edges. When set, `node_rect_ink[i]` marks nodes
    /// drawn as rects and their ink is noted inset by 1.
    pub rect_ink_inset: bool,
    pub node_rect_ink: &'a [bool],
    pub edge_order: &'a [usize],
    pub edge_endpoints: &'a [(usize, usize)],
}

/// Extracts node bounds, cluster frames and spline edges from the graphviz JSON.
/// Everything else (ink origin, flip, spline assembly, cluster header bands) is
/// family-agnostic.
pub(crate) fn extract_placed(
    identity: PlacedIdentity<'_>,
    title: Option<&str>,
    value: &serde_json::Value,
) -> Result<PlacedGraph, Diagnostic> {
    let PlacedIdentity {
        node_uids,
        node_glyphs,
        cluster_frames,
        cluster_node_ink,
        rect_ink_inset,
        node_rect_ink,
        edge_order,
        edge_endpoints,
    } = identity;
    if node_uids.is_empty() && cluster_frames.is_empty() && edge_endpoints.is_empty() {
        // An empty graph: graphviz-pure omits `bb`/`objects` entirely, so
        // there is no geometry to extract (title only, if any).
        return Ok(PlacedGraph {
            nodes: Vec::new(),
            clusters: Vec::new(),
            edges: Vec::new(),
        });
    }
    let Some((_bb_x1, bb_y1, _bb_x2, bb_y2)) = get_string(value, "bb").and_then(parse_quad) else {
        return Err(geometry_error());
    };
    let Some(objects) = value.get("objects").and_then(serde_json::Value::as_array) else {
        return Err(geometry_error());
    };
    // graphviz-pure omits the `edges` array entirely when the graph has
    // no edges.
    let json_edges: &[serde_json::Value] = value
        .get("edges")
        .and_then(serde_json::Value::as_array)
        .map_or(&[], Vec::as_slice);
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
                // Pseudostate glyphs are not node boxes: their ink counts toward the
                // margin as "other" ink (probed: a titled state diagram pins its
                // topmost ink at 44.609 = TITLE_BLOCK_HEIGHT + 6, not + 7).
                let is_rect = node_rect_ink.get(index).copied().unwrap_or(false);
                let achiever = if node_glyphs.get(index).copied().unwrap_or(false) {
                    Achiever::Other
                } else {
                    Achiever::Node
                };
                if rect_ink_inset && is_rect {
                    note(
                        &mut ink,
                        cx - w / 2.0 - 1.0,
                        bb_y2 - (cy + h / 2.0 + 1.0),
                        achiever,
                    );
                } else {
                    note(&mut ink, cx - w / 2.0, bb_y2 - (cy + h / 2.0), achiever);
                }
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
                let achiever = if cluster_node_ink {
                    Achiever::Node
                } else {
                    Achiever::Other
                };
                if rect_ink_inset && cluster_node_ink {
                    note(&mut ink, x1 - 1.0, bb_y2 - (y2 + 1.0), achiever);
                } else {
                    note(&mut ink, x1, bb_y2 - y2, achiever);
                }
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
        // Prefer the `_draw_` `b` (bezier) spline points over `pos`: the jar
        // draws from dot's xdot output, whose spline points carry two decimals,
        // while `pos` is rounded to one decimal (up to 0.05 px off — enough to
        // break the 0.02 spline parity on vertical state-composites edges).
        // Both lists hold the start point followed by cubic control triples.
        let mut points: Vec<(f64, f64)> = draw_points(edge).unwrap_or_default();
        if points.is_empty() {
            let Some(pos_text) = get_string(edge, "pos") else {
                return Err(geometry_error());
            };
            for token in pos_text.split_whitespace() {
                let Some(point) = parse_pair(token) else {
                    return Err(geometry_error());
                };
                points.push(point);
            }
        }
        for point in &points {
            note(&mut ink, point.0, bb_y2 - point.1, Achiever::Other);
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
    let ox = ink_margin(ink.x_achiever, rect_ink_inset) - ink.min_x;
    // See [`INK_TOP_ROUNDING_EPSILON`]: the five-significant-figure JSON can leave a
    // small nonzero top distance that is zero in exact arithmetic; clamp it away.
    let min_top = if ink.min_top.abs() < INK_TOP_ROUNDING_EPSILON {
        0.0
    } else {
        ink.min_top
    };
    let oy = ink_margin(ink.top_achiever, rect_ink_inset) - min_top
        + if title.is_some() {
            TITLE_BLOCK_HEIGHT
        } else {
            0.0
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Marker {
    FilledHead,
    HollowHead,
    /// Filled diamond (composition owner end).
    Diamond,
    /// Hollow diamond (aggregation owner end); same geometry as [`Marker::Diamond`],
    /// filled with the background colour. Added with the object slice.
    HollowDiamond,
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
        Some(Marker::Diamond) | Some(Marker::HollowDiamond) => Some(DIAMOND_LENGTH),
        Some(Marker::HollowHead) => Some(HOLLOW_HEAD_LENGTH),
        // Component reversed arrows carry a filled head at the DOT start, trimmed
        // by its dip like a filled head at the end.
        Some(Marker::FilledHead) => Some(FILLED_HEAD_DIP),
        None => None,
    };
    if let Some(length) = start_len {
        start = shift_point(start, dir_start, length);
        segments.first_mut().expect("non-empty segments")[0] =
            shift_point(segments[0][0], dir_start, length);
    }
    let end_len = match end_marker {
        Some(Marker::FilledHead) => Some(FILLED_HEAD_DIP),
        Some(Marker::HollowHead) => Some(HOLLOW_HEAD_LENGTH),
        // Object diagrams write the DOT edge from the written left-hand name, so an
        // owner-side diamond on a reversed arrow (`A --* B`) lands at the DOT end.
        Some(Marker::Diamond) | Some(Marker::HollowDiamond) => Some(DIAMOND_LENGTH),
        None => None,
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
/// the header band and the title at the family's fixed offsets).
pub(crate) struct CommonCluster<'a> {
    pub label: &'a str,
}

/// Family-specific draw conventions inside the shared renderer, probed against the
/// pinned jar (see EVIDENCE.md). Added with the state slice; exhaustive matches must
/// handle every variant.
pub(crate) enum FamilyStyle {
    /// Class: package-tab cluster frames with a bold left-aligned title; edge labels
    /// drawn as one block at the box margin.
    Class,
    /// State: full-width composite bands (rounded top corners, separator rule) with a
    /// centred regular title; edge labels drawn per line, each line centred in the
    /// label box and the block vertically centred on the single-line baseline, so a
    /// single-line label lands exactly where the class rule places it.
    State,
    /// Component: class-style package-tab clusters (bold left-aligned title), with
    /// edge labels drawn per line like [`FamilyStyle::State`] — probed on
    /// `component-labels`, whose two-line label steps one line height per line
    /// with each line centred in the label box.
    Component,
    /// Object: object diagrams never carry clusters (the emitter prints no
    /// subgraphs), so the cluster arm is unreachable; edge labels are drawn per
    /// line exactly like [`FamilyStyle::State`] — probed on a three-line object
    /// label (per-line centring, first baseline at box top + margin +
    /// `STATE_LABEL_BASELINE`, one line height per line).
    Object,
    /// Use-case: boundary clusters are plain rounded-rect frames (`rx = 2.5`,
    /// no fill) with a bold centred title at `CLUSTER_TITLE_BASELINE_OFFSET` below
    /// the frame top; edge labels are drawn per line exactly like
    /// [`FamilyStyle::State`] — probed against `usecase-boundary` and the labelled
    /// use-case fixtures.
    Usecase,
}

/// A placed edge's family-supplied inputs: the shared renderer draws the spline, the
/// markers, the main label and the cardinality labels at the jar's fixed offsets. The
/// family decides the marker selection, the dash flag and the endpoint owner mapping.
/// A graph-note connector carries `Some(note_index)` so its spline is drawn under
/// `Owner::Note(k)` — the same owner mapping as the orthogonal note path
/// (`layout::graph_notes::draw`) — instead of `Owner::Edge(edge_index)`.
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
    /// Note index for a graph-note connector; `None` for family edges.
    pub note_index: Option<usize>,
}

/// Renders the family-agnostic part of a placed dot-engine graph onto `scene`: the diagram
/// title, every cluster frame + title, and every edge's spline, markers, main label and
/// cardinality labels. The family then draws its own node boxes (z-order: nodes last, as in
/// the reference). `clusters`/`edges` are zipped positionally with `placed.clusters`/
/// `placed.edges`; the family builds one entry per model element in the same order.
///
/// `style` selects the family's probed draw conventions for clusters and edge labels
/// (see [`FamilyStyle`]); the rest of the geometry is family-agnostic.
pub(crate) fn render_placed_common<M: crate::TextMeasurer>(
    scene: &mut Scene,
    title: Option<&str>,
    m: &text::TextLayout<'_, M>,
    placed: &PlacedGraph,
    clusters: &[CommonCluster<'_>],
    edges: &[CommonEdge<'_>],
    style: FamilyStyle,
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
        scene.with_owner(Owner::Group(index), |scene| {
            match style {
                FamilyStyle::Class | FamilyStyle::Component => {
                    let header_width =
                        font_metrics::measure_bold(info.label, font_size).width + 12.0;
                    let header = Bounds {
                        x: cluster.bounds.x,
                        y: cluster.bounds.y,
                        width: header_width,
                        height: CLUSTER_HEADER_HEIGHT,
                    };
                    scene.package(cluster.bounds, header)?;
                    let bold_m = text::bold(m);
                    let baseline = cluster.bounds.y + CLUSTER_TITLE_BASELINE_OFFSET;
                    let top = baseline - text::measure(&bold_m, info.label)?.ascent;
                    text::draw(scene, &bold_m, info.label, cluster.bounds.x + 4.0, top)
                }
                FamilyStyle::State | FamilyStyle::Object => {
                    // Object diagrams never carry clusters (the emitter prints no
                    // subgraphs), so this arm only ever runs for state composites.
                    // Full-width composite: a header band (rounded top corners, node
                    // fill), the frame outline, the separator rule, and a centred
                    // regular title.
                    let band = Bounds {
                        x: cluster.bounds.x,
                        y: cluster.bounds.y,
                        width: cluster.bounds.width,
                        height: STATE_CLUSTER_BAND_HEIGHT,
                    };
                    scene.push(Primitive::RoundedRect {
                        bounds: band,
                        fill: scene.presentation().node_fill.clone(),
                        role: "state-composite-band".into(),
                        radius: STATE_CLUSTER_RADIUS,
                    })?;
                    scene.push(Primitive::RoundedRect {
                        bounds: cluster.bounds,
                        fill: "none".into(),
                        role: "state-composite".into(),
                        radius: STATE_CLUSTER_RADIUS,
                    })?;
                    let separator_y = cluster.bounds.y + STATE_CLUSTER_BAND_HEIGHT;
                    scene.line(
                        vec![
                            pt(cluster.bounds.x, separator_y),
                            pt(cluster.bounds.x + cluster.bounds.width, separator_y),
                        ],
                        false,
                    )?;
                    let metrics = text::measure(m, info.label)?;
                    let x = cluster.bounds.x + (cluster.bounds.width - metrics.width) / 2.0;
                    let baseline = cluster.bounds.y + STATE_CLUSTER_TITLE_BASELINE_OFFSET;
                    let top = baseline - metrics.ascent;
                    text::draw(scene, m, info.label, x, top)
                }
                FamilyStyle::Usecase => {
                    // Boundary frame: a plain rounded rect (rx 2.5, no fill) with a
                    // bold centred title below the frame top (probed: usecase-boundary
                    // pins the frame at x = 7.0 and the title centre on the frame centre).
                    scene.push(Primitive::RoundedRect {
                        bounds: cluster.bounds,
                        fill: "none".into(),
                        role: "usecase-boundary".into(),
                        radius: 2.5,
                    })?;
                    let bold_m = text::bold(m);
                    let metrics = text::measure(&bold_m, info.label)?;
                    let x = cluster.bounds.x + (cluster.bounds.width - metrics.width) / 2.0;
                    let baseline = cluster.bounds.y + CLUSTER_TITLE_BASELINE_OFFSET;
                    let top = baseline - metrics.ascent;
                    text::draw(scene, &bold_m, info.label, x, top)
                }
            }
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
        let owner = match info.note_index {
            Some(note_index) => Owner::Note(note_index),
            None => Owner::Edge(edge_index),
        };
        scene.with_owner(owner, |scene| {
            scene.push(Primitive::Bezier {
                start,
                segments,
                dashed: info.dashed,
            })?;
            if let Some(Marker::Diamond) = info.start_marker {
                diamond_ref(scene, start_tip, dir_start, true)?;
            }
            if let Some(Marker::HollowDiamond) = info.start_marker {
                diamond_ref(scene, start_tip, dir_start, false)?;
            }
            if let Some(Marker::HollowHead) = info.start_marker {
                hollow_head(scene, start_tip, dir_start)?;
            }
            if let Some(Marker::FilledHead) = info.start_marker {
                filled_head(scene, start_tip, dir_start)?;
            }
            if let Some(Marker::FilledHead) = info.end_marker {
                filled_head(scene, end_tip, dir_end)?;
            }
            if let Some(Marker::HollowHead) = info.end_marker {
                hollow_head(scene, end_tip, dir_end)?;
            }
            if let Some(Marker::Diamond) = info.end_marker {
                diamond_ref(scene, end_tip, dir_end, true)?;
            }
            if let Some(Marker::HollowDiamond) = info.end_marker {
                diamond_ref(scene, end_tip, dir_end, false)?;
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
                    match style {
                        FamilyStyle::Class => {
                            let baseline = rect.y + rect.height / 2.0 + LABEL_BASELINE_OFFSET;
                            let top = baseline - text::measure(&label_m, text)?.ascent;
                            text::draw(scene, &label_m, text, rect.x + margin, top)
                        }
                        FamilyStyle::State
                        | FamilyStyle::Component
                        | FamilyStyle::Object
                        | FamilyStyle::Usecase => {
                            // Probed against the pinned jar (see EVIDENCE.md): every line is
                            // centred in the float label box (`max line width + 2·margin`),
                            // and the first baseline sits `margin + this` below the box top,
                            // stepping one line height per line — which reproduces the
                            // single-line rule `rect.y + height/2 + LABEL_BASELINE_OFFSET`
                            // exactly, because the single-line box is `trunc(lh) + 2·margin`
                            // tall.
                            let lines = text.split('\n').collect::<Vec<_>>();
                            let metrics = lines
                                .iter()
                                .map(|line| text::measure(&label_m, line))
                                .collect::<Result<Vec<_>, _>>()?;
                            let box_width =
                                metrics.iter().map(|m| m.width).fold(0.0, f64::max) + 2.0 * margin;
                            let first_baseline = rect.y + margin + STATE_LABEL_BASELINE;
                            let lh = line_height(LABEL_SIZE);
                            for (index, (line, line_metrics)) in
                                lines.iter().zip(&metrics).enumerate()
                            {
                                let x = rect.x + (box_width - line_metrics.width) / 2.0;
                                let baseline = first_baseline + index as f64 * lh;
                                let top = baseline - line_metrics.ascent;
                                text::draw(scene, &label_m, line, x, top)?;
                            }
                            Ok(())
                        }
                    }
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
