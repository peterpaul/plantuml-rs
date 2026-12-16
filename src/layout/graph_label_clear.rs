//! Label rectangles and the label obstacle test shared by edge placement and the clearance pass.
//!
//! The rectangle helpers fix the offsets of placed labels (6 units right of the route's left
//! vertical or port, the band top from `CLEAR`). [`label_hits`] uses the same closed-set rules
//! as the test metric (`tests/common/labels.rs`): a route of another edge touching the rectangle
//! is a hit, a segment of the label's own route entering its open interior is an own cross, and
//! a touching own border is not. Nodes count within `CLEAR`, labels count on touch or overlap.
#![allow(dead_code)]
use super::graph_core::CLEAR;
use crate::{Bounds, Point};

/// Horizontal offset of a label from its route's left vertical or its port.
pub(super) const LABEL_INSET: f64 = 6.0;
/// Tolerance for the open-interior midpoint test and for empty clip intervals.
const EPS: f64 = 1e-9;

/// Label rectangle hanging from a route's left vertical at `left`, with its top at `top`.
pub(super) fn edge_label_rect(left: f64, top: f64, (width, height): (f64, f64)) -> Bounds {
    endpoint_label_rect(left, top, (width, height))
}

/// Label rectangle beside a port (or a left vertical) at `x`, with its top at `y`.
pub(super) fn endpoint_label_rect(x: f64, y: f64, (width, height): (f64, f64)) -> Bounds {
    Bounds {
        x: x + LABEL_INSET,
        y,
        width,
        height,
    }
}

/// What a candidate label rectangle touches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Hits {
    /// Routes of other edges that touch the rectangle (closed sets).
    pub other: usize,
    /// Whether a segment of the label's own route enters the open interior.
    pub own_cross: bool,
    /// Whether a node lies within `CLEAR` of the rectangle.
    pub node: bool,
    /// Whether another label touches or overlaps the rectangle.
    pub label: bool,
}

/// Liang-Barsky clip of segment `a`-`b` against the closed rectangle `r`: the parameter interval
/// `(t0, t1)` inside it, or `None` when the segment misses the rectangle.
fn clip(r: Bounds, a: Point, b: Point) -> Option<(f64, f64)> {
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.width, r.y + r.height);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, a.x - x0),
        (dx, x1 - a.x),
        (-dy, a.y - y0),
        (dy, y1 - a.y),
    ] {
        if p.abs() < EPS {
            if q < 0.0 {
                return None;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return None;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return None;
                }
                t1 = t1.min(t);
            }
        }
    }
    Some((t0, t1))
}

/// Whether segment `a`-`b` touches the closed rectangle (touching counts).
fn segment_touches(r: Bounds, a: Point, b: Point) -> bool {
    clip(r, a, b).is_some()
}

/// Whether segment `a`-`b` enters the open interior of `r`: the clipped part has positive length
/// and its midpoint lies strictly inside, so a segment on the border or at a corner does not.
fn segment_enters_interior(r: Bounds, a: Point, b: Point) -> bool {
    let Some((t0, t1)) = clip(r, a, b) else {
        return false;
    };
    if t1 - t0 <= EPS {
        return false;
    }
    let tm = (t0 + t1) / 2.0;
    let (mx, my) = (a.x + tm * (b.x - a.x), a.y + tm * (b.y - a.y));
    mx > r.x + EPS && mx < r.x + r.width - EPS && my > r.y + EPS && my < r.y + r.height - EPS
}

/// Tests the candidate rectangle `rect` of a label of edge `own` against the current placement.
/// `routes` are `(edge index, polyline)` pairs, `nodes` the node rectangles, `labels` the other
/// placed label rectangles.
pub(crate) fn label_hits(
    rect: Bounds,
    own: usize,
    routes: &[(usize, &[Point])],
    nodes: &[Bounds],
    labels: &[Bounds],
) -> Hits {
    let mut hits = Hits::default();
    for &(edge, points) in routes {
        for w in points.windows(2) {
            if edge == own {
                hits.own_cross |= segment_enters_interior(rect, w[0], w[1]);
            } else if segment_touches(rect, w[0], w[1]) {
                hits.other += 1;
                break;
            }
        }
    }
    hits.node = nodes.iter().any(|n| {
        rect.x < n.x + n.width + CLEAR
            && n.x < rect.x + rect.width + CLEAR
            && rect.y < n.y + n.height + CLEAR
            && n.y < rect.y + rect.height + CLEAR
    });
    hits.label = labels.iter().any(|l| {
        rect.x <= l.x + l.width
            && l.x <= rect.x + rect.width
            && rect.y <= l.y + l.height
            && l.y <= rect.y + rect.height
    });
    hits
}

#[cfg(test)]
mod tests {
    use super::super::graph_core::layout_geometry;
    use super::super::graph_core::test_support::stress_graph;
    use super::*;
    use crate::Limits;
    use crate::domain::scene::pt;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn label_rect_helpers_fix_the_placed_offsets() {
        assert_eq!(
            edge_label_rect(10.0, 20.0, (30.0, 12.0)),
            rect(16.0, 20.0, 30.0, 12.0)
        );
        assert_eq!(
            endpoint_label_rect(10.0, 20.0, (30.0, 12.0)),
            rect(16.0, 20.0, 30.0, 12.0)
        );
    }

    /// Every placed edge label is the rectangle the helper builds from its own size: the size
    /// is the requested label size and the position is the helper's inset of the placed x
    /// (checked to a tolerance, since the placed x is one float addition away from the helper).
    #[test]
    fn label_rect_matches_placed_label() {
        let (sizes, specs) = stress_graph(7, 8, 20);
        let g = layout_geometry(&sizes, &specs, pt(10.0, 10.0), &Limits::default()).unwrap();
        let mut checked = 0;
        for (e, spec) in g.edges.iter().zip(&specs) {
            let Some(size) = spec.label_size else {
                continue;
            };
            let l = e.label.expect("labelled edge has a label");
            assert_eq!((l.width, l.height), size);
            let back = edge_label_rect(l.x - LABEL_INSET, l.y, size);
            assert!((back.x - l.x).abs() < 1e-9 && (back.y - l.y).abs() < 1e-9);
            checked += 1;
        }
        assert!(checked > 0);
    }

    /// A horizontal route of another edge touches the top border of the candidate rectangle;
    /// a far route does not. Touching counts as a hit.
    #[test]
    fn label_hits_counts_touching_route() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        let touching = [p(-5.0, 10.0), p(20.0, 10.0)];
        let far = [p(50.0, 0.0), p(50.0, 40.0)];
        let routes: [(usize, &[Point]); 2] = [(1, &touching), (2, &far)];
        let hits = label_hits(r, 0, &routes, &[], &[]);
        assert_eq!(hits.other, 1, "{hits:?}");
        assert!(!hits.own_cross && !hits.node && !hits.label);
    }

    /// The own route running along the candidate's left border touches but does not enter it,
    /// so it is no own cross. The same own route through the interior is one.
    #[test]
    fn label_hits_ignores_own_border_touch() {
        let r = rect(0.0, 0.0, 10.0, 10.0);
        let border = [p(0.0, -5.0), p(0.0, 15.0)];
        let routes: [(usize, &[Point]); 1] = [(0, &border)];
        let hits = label_hits(r, 0, &routes, &[], &[]);
        assert!(!hits.own_cross, "{hits:?}");
        assert_eq!(hits.other, 0, "{hits:?}");

        let through = [p(5.0, -5.0), p(5.0, 15.0)];
        let routes: [(usize, &[Point]); 1] = [(0, &through)];
        assert!(label_hits(r, 0, &routes, &[], &[]).own_cross);
    }

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }
}
