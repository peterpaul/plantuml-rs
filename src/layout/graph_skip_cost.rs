//! Crossing cost of track routes and the track order within a gap that minimises it.
//!
//! The modelled routes are rank-skipping routes and the single-track routes (adjacent rank or
//! same row) that share their gaps. The cost of a set of orthogonal polylines is the quadruple
//! `(overlaps, spacing, crossings, length)`, compared lexicographically: segments of different
//! routes that run on top of each other for a positive length are worse than any number of
//! proper crossings, because two merged edges read as one. Parallel segments of different routes
//! closer than `MIN_PARALLEL_GAP` are the next tier (the spacing metric of
//! `docs/layout-quality.md`, "Spacing as layout cost"): a near-overlap ranks above any crossing.
//! Crossings use the same strict geometry as the crossing metric. Length only breaks ties between
//! orders with equal overlaps, spacing and crossings: it is the sum of the varying segments'
//! lengths, quantised to `LENGTH_QUANTUM` units. Track order cannot
//! change bends or surface, so length is the last tie-breaker. Track order is searched by
//! enumerating the permutations of at most `MAX_TRACKS` tracks in one gap; the identity order
//! wins ties.

/// Largest number of tracks in one gap whose order is searched exhaustively.
pub(super) const MAX_TRACKS: usize = 6;

/// Largest number of skip and single-track tracks in one gap whose joint order is searched; a
/// larger gap searches only its skip tracks. Kept below `MAX_TRACKS` because single-track routes
/// make such gaps common (120 instead of 720 orders each).
pub(super) const MAX_MIXED_TRACKS: usize = 5;

/// A point of an orthogonal route polyline.
pub(super) type Point2 = (f64, f64);

/// Track-independent geometry of one route that runs through gap tracks.
#[derive(Clone, Copy, Debug)]
pub(super) struct TrackPath {
    /// Gap of the labelled first track.
    pub(super) first: usize,
    /// Gap of the unlabelled second track of a rank-skipping route; `None` for a single-track
    /// route.
    pub(super) second: Option<usize>,
    /// Source port and the y of the source side.
    pub(super) start: Point2,
    /// Target port and the y of the target side.
    pub(super) end: Point2,
    /// Exterior lane x when the route leaves its local column.
    pub(super) lane: Option<f64>,
    /// Point where a self loop leaves its node's side, before the loop's column; `None` for
    /// other routes. `start` is the loop's column at the exit height.
    pub(super) exit: Option<Point2>,
}

impl TrackPath {
    /// Whether segment `k` of the polyline has an end on this route's track in gap `g`.
    pub(super) fn varies(&self, g: usize, k: usize) -> bool {
        let first = self.first == g;
        let second = self.lane.is_some() && self.second == Some(g);
        // Point indices of the first track's ends: the polyline of a self loop has a leading
        // exit point before its column.
        let (a, b) = if self.exit.is_some() { (2, 3) } else { (1, 2) };
        let on_track = |i: usize| (first && (i == a || i == b)) || (second && (i == 3 || i == 4));
        on_track(k) || on_track(k + 1)
    }

    /// Orthogonal polyline for the given y of the first and second track.
    pub(super) fn polyline(&self, t1: f64, t2: f64) -> Vec<Point2> {
        let ((px, y0), (qx, y1)) = (self.start, self.end);
        if let Some((ex, ey)) = self.exit {
            return vec![(ex, ey), (px, y0), (px, t1), (qx, t1), (qx, y1)];
        }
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

/// Whether two axis-aligned segments are collinear and share a stretch of positive length.
fn segments_overlap(a: (Point2, Point2), b: (Point2, Point2)) -> bool {
    let span = |p: f64, q: f64| (p.min(q), p.max(q));
    let shared = |(a0, a1): (f64, f64), (b0, b1): (f64, f64)| a0.max(b0) < a1.min(b1);
    let horizontal = |s: (Point2, Point2)| s.0.1 == s.1.1;
    let vertical = |s: (Point2, Point2)| s.0.0 == s.1.0;
    (horizontal(a)
        && horizontal(b)
        && a.0.1 == b.0.1
        && shared(span(a.0.0, a.1.0), span(b.0.0, b.1.0)))
        || (vertical(a)
            && vertical(b)
            && a.0.0 == b.0.0
            && shared(span(a.0.1, a.1.1), span(b.0.1, b.1.1)))
}

/// Length quantum of the cost: one unit of route length is `LENGTH_QUANTUM` cost units. The
/// spacing value is quantised the same way.
const LENGTH_QUANTUM: f64 = 64.0;

/// Minimum distance between parallel segments of different routes, in scene units. The same
/// value as `MIN_PARALLEL_GAP` of the spacing metric (`tests/common/spacing.rs`, which cannot
/// import this crate-private constant; keep the two equal). Half the track pitch `TRACK`
/// (`graph_core.rs`).
pub(super) const MIN_PARALLEL_GAP: f64 = 6.0;

/// Cost of a set of routes: overlapping segment pairs first, then the quantised spacing value
/// of parallel near-overlaps, then proper crossings, then the quantised length of the varying
/// segments (the shortest of otherwise equal orders wins).
pub(super) type Cost = (usize, u64, usize, u64);

/// One segment of a modelled route, with the terminal points of its route.
#[derive(Clone, Copy, Debug)]
pub(super) struct Segment {
    pub(super) a: Point2,
    pub(super) b: Point2,
    pub(super) route: usize,
    pub(super) ends: (Point2, Point2),
}

impl Segment {
    /// Bounding box `(min x, min y, max x, max y)`.
    pub(super) fn bounds(&self) -> (f64, f64, f64, f64) {
        (
            self.a.0.min(self.b.0),
            self.a.1.min(self.b.1),
            self.a.0.max(self.b.0),
            self.a.1.max(self.b.1),
        )
    }
}

/// The segments of route `route`'s polyline, in order.
pub(super) fn segments(line: &[Point2], route: usize) -> impl Iterator<Item = Segment> + '_ {
    let ends = (line[0], line[line.len() - 1]);
    line.windows(2).map(move |w| Segment {
        a: w[0],
        b: w[1],
        route,
        ends,
    })
}

/// Perpendicular gap and positive projection overlap of two parallel axis-aligned segments.
/// `None` unless both are horizontal or both vertical, the gap is positive and the projections
/// share a stretch of positive length. Exact overlap (gap zero) is the overlap metric's, not
/// this one's. This is the geometry of the spacing metric (see `docs/layout-quality.md`).
fn parallel_gap(sa: (Point2, Point2), sb: (Point2, Point2)) -> Option<(f64, f64)> {
    let horizontal = |s: (Point2, Point2)| s.0.1 == s.1.1 && s.0.0 != s.1.0;
    let vertical = |s: (Point2, Point2)| s.0.0 == s.1.0 && s.0.1 != s.1.1;
    // Along the segment's axis, the fixed coordinate and the varying one.
    let split = |s: (Point2, Point2)| -> Option<(f64, (f64, f64))> {
        if horizontal(s) {
            Some((s.0.1, (s.0.0.min(s.1.0), s.0.0.max(s.1.0))))
        } else if vertical(s) {
            Some((s.0.0, (s.0.1.min(s.1.1), s.0.1.max(s.1.1))))
        } else {
            None
        }
    };
    let ((fa, (a0, a1)), (fb, (b0, b1))) = (split(sa)?, split(sb)?);
    // Both horizontal or both vertical: the axes must agree.
    if horizontal(sa) != horizontal(sb) {
        return None;
    }
    let gap = (fa - fb).abs();
    let overlap = a1.min(b1) - a0.max(b0);
    (gap > 0.0 && overlap > 0.0).then_some((gap, overlap))
}

/// Quantised spacing value of two segments of different routes: `overlap * (MIN_PARALLEL_GAP -
/// gap)` in `LENGTH_QUANTUM` units when they are closer than `MIN_PARALLEL_GAP`, else zero.
fn spacing_value(sa: (Point2, Point2), sb: (Point2, Point2)) -> u64 {
    match parallel_gap(sa, sb) {
        Some((gap, overlap)) if gap < MIN_PARALLEL_GAP => {
            (overlap * (MIN_PARALLEL_GAP - gap) * LENGTH_QUANTUM).round() as u64
        }
        _ => 0,
    }
}

/// Overlap, spacing value and crossing of two segments of different routes. Segments that both
/// end in a terminal point shared by their two routes (routes converging on one port) are not
/// overlaps.
fn segment_cost(s: &Segment, t: &Segment) -> (usize, u64, usize) {
    if s.route == t.route {
        return (0, 0, 0);
    }
    let terminal = |seg: &Segment, p: Point2| p == seg.ends.0 || p == seg.ends.1;
    let shared_terminal = [s.a, s.b]
        .into_iter()
        .any(|p| (p == t.a || p == t.b) && terminal(s, p) && terminal(t, p));
    let (sa, sb) = ((s.a, s.b), (t.a, t.b));
    (
        usize::from(!shared_terminal && segments_overlap(sa, sb)),
        spacing_value(sa, sb),
        usize::from(segments_cross(sa, sb)),
    )
}

/// Quantised length of one segment.
fn segment_length(s: &Segment) -> u64 {
    let (dx, dy) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
    ((dx * dx + dy * dy).sqrt() * LENGTH_QUANTUM).round() as u64
}

/// Cost of every pair of segments of different routes with at least one `varying` segment:
/// varying segments against each other (each pair once) and against the `fixed` ones. Pairs of
/// fixed segments are left out, so the cost of two orders differs exactly as the full cost does.
/// The length of the varying segments is added once, before the pair scan, so it is complete
/// even when the scan stops. The scan stops once the partial cost reaches `bound`: every
/// component only grows, so the order can no longer win and the returned value is at least
/// `bound`.
pub(super) fn varying_cost(varying: &[Segment], fixed: &[Segment], bound: Option<Cost>) -> Cost {
    let (mut overlaps, mut spacing, mut crossings) = (0, 0, 0);
    let length: u64 = varying.iter().map(segment_length).sum();
    for (i, s) in varying.iter().enumerate() {
        if bound.is_some_and(|b| (overlaps, spacing, crossings, length) >= b) {
            break;
        }
        for t in varying[i + 1..].iter().chain(fixed) {
            let (o, sp, c) = segment_cost(s, t);
            overlaps += o;
            spacing += sp;
            crossings += c;
        }
    }
    (overlaps, spacing, crossings, length)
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
/// `cost` receives a permutation of `0..slots` where position `k` takes slot `perm[k]`, and the
/// best cost so far: a cost that cannot beat it may return any value not below it. The
/// identity is evaluated first and kept on ties; the rest follow in lexicographic order. The
/// identity is returned without search when `slots` is below two or above `MAX_TRACKS`.
pub(super) fn best_order<C: Ord + Copy>(
    slots: usize,
    mut cost: impl FnMut(&[usize], Option<C>) -> C,
) -> Vec<usize> {
    let mut perm: Vec<usize> = (0..slots).collect();
    if !(2..=MAX_TRACKS).contains(&slots) {
        return perm;
    }
    let mut best = perm.clone();
    let mut best_cost = cost(&perm, None);
    while next_permutation(&mut perm) {
        let c = cost(&perm, Some(best_cost));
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

    /// Cost of whole polylines, every segment varying.
    fn cost_involving(lines: &[Vec<Point2>], _: &[bool]) -> Cost {
        let all: Vec<Segment> = lines
            .iter()
            .enumerate()
            .flat_map(|(r, l)| segments(l, r))
            .collect();
        varying_cost(&all, &[], None)
    }

    /// The overlap and crossing components of a cost.
    fn pair(c: Cost) -> (usize, usize) {
        (c.0, c.2)
    }

    fn lane_path(gaps: (usize, usize), start: Point2, end: Point2, lx: f64) -> TrackPath {
        TrackPath {
            first: gaps.0,
            second: Some(gaps.1),
            start,
            end,
            lane: Some(lx),
            exit: None,
        }
    }

    #[test]
    fn nested_lane_routes_do_not_cross() {
        // Both routes leave row 0 through gap 1. The inner route A (lane x 56) ends in row 2 and
        // its source port lies right of the outer route B (lane x 42), which ends in row 3. With
        // B's first track above A's, B's leg stays above A's lane column and A's leg passes below
        // B's source column; the other order crosses both.
        let a = lane_path((1, 2), (115.0, 0.0), (100.0, 40.0), 56.0);
        let b = lane_path((1, 3), (90.0, 0.0), (90.0, 80.0), 42.0);
        let lines = |y_a: f64, y_b: f64| vec![a.polyline(y_a, 30.0), b.polyline(y_b, 60.0)];
        assert_eq!(
            pair(cost_involving(&lines(12.0, 10.0), &[true, true])),
            (0, 0)
        );
        assert_eq!(
            pair(cost_involving(&lines(10.0, 12.0), &[true, true])),
            (0, 2)
        );
    }

    #[test]
    fn collinear_legs_cost_more_than_a_crossing() {
        // A's final drop and B's first column share x 115 between y 22 and 24 when A's second
        // track lies above B's first track; the other order crosses once instead.
        let a = TrackPath {
            first: 1,
            second: Some(2),
            start: (115.0, 0.0),
            end: (115.0, 40.0),
            lane: Some(56.0),
            exit: None,
        };
        let b = TrackPath {
            first: 2,
            second: Some(3),
            start: (115.0, 18.0),
            end: (115.0, 60.0),
            lane: Some(42.0),
            exit: None,
        };
        let lines = |y_a: f64, y_b: f64| vec![a.polyline(10.0, y_a), b.polyline(y_b, 50.0)];
        let merged = cost_involving(&lines(22.0, 24.0), &[true, true]);
        let crossed = cost_involving(&lines(24.0, 22.0), &[true, true]);
        assert_eq!(pair(merged), (1, 0));
        assert_eq!(pair(crossed), (0, 1));
        assert!(pair(crossed) < pair(merged));
    }

    #[test]
    fn parallel_routes_closer_than_the_gap_cost_spacing() {
        // Two vertical runs of different routes overlapping for 10 units, `gap` apart.
        let pair_at = |gap: f64| {
            let lines = [vec![(0.0, 0.0), (0.0, 10.0)], vec![(gap, 0.0), (gap, 10.0)]];
            cost_involving(&lines, &[true, true])
        };
        let close = pair_at(2.0);
        let at_gap = pair_at(MIN_PARALLEL_GAP);
        let expected = (10.0 * (MIN_PARALLEL_GAP - 2.0) * LENGTH_QUANTUM).round() as u64;
        assert_eq!(close.1, expected);
        assert_eq!(at_gap.1, 0);
        assert_eq!((close.0, close.2), (0, 0));
    }

    #[test]
    fn spacing_ranks_between_overlaps_and_crossings() {
        // A parallel pair 2 units apart is worse than a crossing and better than a collinear overlap.
        let parallel = [vec![(0.0, 0.0), (0.0, 10.0)], vec![(2.0, 0.0), (2.0, 10.0)]];
        let merged = [vec![(0.0, 0.0), (0.0, 10.0)], vec![(0.0, 3.0), (0.0, 7.0)]];
        let crossed = [vec![(0.0, 0.0), (0.0, 10.0)], vec![(-5.0, 5.0), (5.0, 5.0)]];
        let spaced = cost_involving(&parallel, &[true, true]);
        assert!(cost_involving(&merged, &[true, true]) > spaced);
        assert!(spaced > cost_involving(&crossed, &[true, true]));
    }

    #[test]
    fn routes_converging_on_one_port_do_not_overlap() {
        let a = vec![(0.0, 0.0), (0.0, 10.0), (20.0, 10.0), (20.0, 30.0)];
        let b = vec![(40.0, 0.0), (40.0, 12.0), (20.0, 12.0), (20.0, 30.0)];
        assert_eq!(pair(cost_involving(&[a, b], &[true, true])), (0, 0));
    }

    #[test]
    fn equal_crossings_prefer_shorter_routes() {
        // Route L is a U whose length grows by two units per unit of track depth, so it wants the
        // track nearer its node. Route S runs through the gap with a constant length for any track
        // between its ends. Neither order crosses, so only the length tells them apart.
        let lines = |t_l: f64, t_s: f64| {
            vec![
                vec![(40.0, 0.0), (40.0, t_l), (60.0, t_l), (60.0, 0.0)],
                vec![(100.0, 0.0), (100.0, t_s), (120.0, t_s), (120.0, 30.0)],
            ]
        };
        // Identity puts the U on the deeper track (20) and the through route on the nearer one.
        let cost = |perm: &[usize]| {
            let tracks = [20.0, 10.0];
            let all = lines(tracks[perm[0]], tracks[perm[1]]);
            cost_involving(&all, &[true, true])
        };
        let identity = cost(&[0, 1]);
        let swapped = cost(&[1, 0]);
        assert_eq!(pair(identity), (0, 0));
        assert_eq!(pair(swapped), (0, 0));
        assert!(swapped.3 < identity.3, "{identity:?} vs {swapped:?}");
        assert_eq!(best_order(2, |p, _| cost(p)), vec![1, 0]);
    }

    #[test]
    fn length_never_outranks_crossings() {
        // The crossing-free order is the longer one: route B detours around route A's open
        // bottom (length 55) while the short order crosses A's right leg once (length 20).
        let a = vec![(0.0, 0.0), (0.0, 10.0), (20.0, 10.0), (20.0, 0.0)];
        let detour = vec![(10.0, 5.0), (10.0, -20.0), (40.0, -20.0)];
        let crossing = vec![(10.0, 5.0), (30.0, 5.0)];
        let free = cost_involving(&[a.clone(), detour], &[true, true]);
        let crossed = cost_involving(&[a, crossing], &[true, true]);
        assert_eq!(pair(free), (0, 0));
        assert_eq!(pair(crossed), (0, 1));
        assert!(free < crossed, "{free:?} vs {crossed:?}");
    }

    #[test]
    fn best_order_prefers_identity_on_ties_and_finds_a_strict_improvement() {
        assert_eq!(best_order(3, |_, _| 7), vec![0, 1, 2]);
        let order = best_order(2, |p, _| usize::from(p == [0, 1]));
        assert_eq!(order, vec![1, 0]);
    }

    #[test]
    fn best_order_skips_search_outside_the_bound() {
        let mut calls = 0;
        let order = best_order(MAX_TRACKS + 1, |_, _| {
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
