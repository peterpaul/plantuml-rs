//! Crossing cost of rank-skipping routes and the track order within a gap that minimises it.
//!
//! The cost counts proper crossings between the orthogonal polylines of skip routes, with the
//! same strict geometry as the crossing metric. Track order is searched by enumerating the
//! permutations of at most `MAX_TRACKS` skip tracks in one gap; the identity order wins ties.

/// Largest number of skip tracks in one gap whose order is searched exhaustively.
pub(super) const MAX_TRACKS: usize = 6;

/// A point of an orthogonal route polyline.
pub(super) type Point2 = (f64, f64);

/// Track-independent geometry of one rank-skipping route.
#[derive(Clone, Copy, Debug)]
pub(super) struct SkipPath {
    /// Gap of the labelled first track.
    pub(super) first: usize,
    /// Gap of the unlabelled second track.
    pub(super) second: usize,
    /// Source port and the y of the source side.
    pub(super) start: Point2,
    /// Target port and the y of the target side.
    pub(super) end: Point2,
    /// Exterior lane x when the route leaves its local column.
    pub(super) lane: Option<f64>,
}

impl SkipPath {
    /// Orthogonal polyline for the given y of the first and second track.
    pub(super) fn polyline(&self, t1: f64, t2: f64) -> Vec<Point2> {
        let ((px, y0), (qx, y1)) = (self.start, self.end);
        match self.lane {
            Some(lx) => vec![(px, y0), (px, t1), (lx, t1), (lx, t2), (qx, t2), (qx, y1)],
            None => vec![(px, y0), (px, t1), (qx, t1), (qx, y1)],
        }
    }
}

/// Whether two axis-aligned segments cross properly (strictly inside both).
fn segments_cross(a: (Point2, Point2), b: (Point2, Point2)) -> bool {
    let horizontal = |s: (Point2, Point2)| s.0.1 == s.1.1 && s.0.0 != s.1.0;
    let vertical = |s: (Point2, Point2)| s.0.0 == s.1.0 && s.0.1 != s.1.1;
    let (h, v) = if horizontal(a) && vertical(b) {
        (a, b)
    } else if vertical(a) && horizontal(b) {
        (b, a)
    } else {
        return false;
    };
    let (x0, x1) = (h.0.0.min(h.1.0), h.0.0.max(h.1.0));
    let (y0, y1) = (v.0.1.min(v.1.1), v.0.1.max(v.1.1));
    let (x, y) = (v.0.0, h.0.1);
    x0 < x && x < x1 && y0 < y && y < y1
}

/// Proper crossings between the segments of two polylines.
fn polyline_crossings(a: &[Point2], b: &[Point2]) -> usize {
    let mut total = 0;
    for sa in a.windows(2) {
        for sb in b.windows(2) {
            total += usize::from(segments_cross((sa[0], sa[1]), (sb[0], sb[1])));
        }
    }
    total
}

/// Crossings between polylines `i` and `j` for every pair where at least one is `touched`.
/// Pairs are counted once; the scan is bounded by `lines.len()` per touched polyline.
pub(super) fn crossings_involving(lines: &[Vec<Point2>], touched: &[bool]) -> usize {
    let mut total = 0;
    for i in (0..lines.len()).filter(|&i| touched[i]) {
        for j in 0..lines.len() {
            if j == i || (touched[j] && j < i) {
                continue;
            }
            total += polyline_crossings(&lines[i], &lines[j]);
        }
    }
    total
}

/// Advances `p` to the next permutation in lexicographic order; false after the last one.
fn next_permutation(p: &mut [usize]) -> bool {
    let Some(i) = (1..p.len()).rev().find(|&i| p[i - 1] < p[i]) else {
        return false;
    };
    let Some(j) = (i..p.len()).rev().find(|&j| p[j] > p[i - 1]) else {
        return false;
    };
    p.swap(i - 1, j);
    p[i..].reverse();
    true
}

/// Chooses the slot permutation with the lowest cost.
///
/// `cost` receives a permutation of `0..slots` where position `k` takes slot `perm[k]`. The
/// identity is evaluated first and kept on ties; the rest follow in lexicographic order. The
/// identity is returned without search when `slots` is below two or above `MAX_TRACKS`.
pub(super) fn best_order(slots: usize, mut cost: impl FnMut(&[usize]) -> usize) -> Vec<usize> {
    let mut perm: Vec<usize> = (0..slots).collect();
    if !(2..=MAX_TRACKS).contains(&slots) {
        return perm;
    }
    let mut best = perm.clone();
    let mut best_cost = cost(&perm);
    while next_permutation(&mut perm) {
        let c = cost(&perm);
        if c < best_cost {
            best_cost = c;
            best = perm.clone();
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lane_path(first: usize, second: usize, px: f64, qx: f64, lx: f64) -> SkipPath {
        SkipPath {
            first,
            second,
            start: (px, 0.0),
            end: (qx, 100.0),
            lane: Some(lx),
        }
    }

    #[test]
    fn nested_lane_routes_do_not_cross() {
        // Shared gap 2: A's second track is y_a, B's first track is y_b. B's leg at y_b spans
        // x 42..115 and crosses A's lane column (x 56, y 10..y_a) only when y_b lies above y_a.
        let a = lane_path(1, 2, 115.0, 115.0, 56.0);
        let b = lane_path(2, 3, 115.0, 115.0, 42.0);
        let lines = |y_a: f64, y_b: f64| vec![a.polyline(10.0, y_a), b.polyline(y_b, 30.0)];
        assert_eq!(crossings_involving(&lines(22.0, 20.0), &[true, true]), 1);
        assert_eq!(crossings_involving(&lines(20.0, 22.0), &[true, true]), 0);
    }

    #[test]
    fn best_order_prefers_identity_on_ties_and_finds_a_strict_improvement() {
        assert_eq!(best_order(3, |_| 7), vec![0, 1, 2]);
        let order = best_order(2, |p| usize::from(p == [0, 1]));
        assert_eq!(order, vec![1, 0]);
    }

    #[test]
    fn best_order_skips_search_outside_the_bound() {
        let mut calls = 0;
        let order = best_order(MAX_TRACKS + 1, |_| {
            calls += 1;
            0
        });
        assert_eq!(calls, 0);
        assert_eq!(order, (0..=MAX_TRACKS).collect::<Vec<_>>());
    }

    #[test]
    fn permutations_cover_every_order_once() {
        let mut seen = Vec::new();
        let mut p: Vec<usize> = (0..4).collect();
        seen.push(p.clone());
        while next_permutation(&mut p) {
            seen.push(p.clone());
        }
        assert_eq!(seen.len(), 24);
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), 24);
    }
}
