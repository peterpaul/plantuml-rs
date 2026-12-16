//! Exterior lane allocation: routes share a lane only when their closed gap-index
//! intervals are disjoint.
use std::cmp::Reverse;
use std::collections::BinaryHeap;
#[derive(Clone, Copy, Debug)]
pub(crate) struct LaneInterval {
    pub start_gap: usize,
    pub end_gap: usize,
    pub edge: usize,
}
/// Whether the closed gap intervals of two routes interleave: each one starts strictly before
/// the other ends and neither contains the other. Two exterior-lane routes on one side whose
/// intervals interleave cross at least once, because the later route leaves a row that the
/// earlier route encloses between its lane and its end; on opposite sides they need not cross.
pub(crate) fn interleaved(a: &LaneInterval, b: &LaneInterval) -> bool {
    let span = |i: &LaneInterval| (i.start_gap.min(i.end_gap), i.start_gap.max(i.end_gap));
    let ((s1, e1), (s2, e2)) = (span(a), span(b));
    (s1 < s2 && s2 <= e1 && e1 < e2) || (s2 < s1 && s1 <= e2 && e2 < e1)
}
/// `(edge index, lane index)` in input order. Intervals are taken in stable
/// `(start, end, edge)` order and receive the lowest free zero-based lane.
pub(crate) fn assign_lanes(intervals: &[LaneInterval]) -> Vec<(usize, usize)> {
    let normalized: Vec<_> = intervals
        .iter()
        .map(|i| {
            (
                i.start_gap.min(i.end_gap),
                i.start_gap.max(i.end_gap),
                i.edge,
            )
        })
        .collect();
    let mut order: Vec<usize> = (0..intervals.len()).collect();
    order.sort_by_key(|i| normalized[*i]);
    let mut active: BinaryHeap<Reverse<(usize, usize)>> = BinaryHeap::new();
    let mut free: BinaryHeap<Reverse<usize>> = BinaryHeap::new();
    let mut lanes = 0;
    let mut result = vec![(0, 0); intervals.len()];
    for i in order {
        let (start, end, edge) = normalized[i];
        // Closed intervals: a lane is free only after an interval that ended before `start`.
        while let Some(Reverse((last, lane))) = active.peek().copied()
            && last < start
        {
            active.pop();
            free.push(Reverse(lane));
        }
        let lane = free.pop().map_or_else(
            || {
                lanes += 1;
                lanes - 1
            },
            |Reverse(lane)| lane,
        );
        active.push(Reverse((end, lane)));
        result[i] = (edge, lane);
    }
    // Lanes are conflict-free, so any permutation of whole lanes stays valid. Lanes whose
    // longest route spans the most gaps go outermost, so a nested route does not cut the lane
    // of the route that encloses it.
    let mut longest = vec![0usize; lanes];
    for (i, &(_, lane)) in result.iter().enumerate() {
        let (start, end, _) = normalized[i];
        longest[lane] = longest[lane].max(end - start);
    }
    let mut ranked: Vec<usize> = (0..lanes).collect();
    ranked.sort_by_key(|&lane| (longest[lane], lane));
    let mut new_index = vec![0usize; lanes];
    for (rank, &lane) in ranked.iter().enumerate() {
        new_index[lane] = rank;
    }
    for entry in &mut result {
        entry.1 = new_index[entry.1];
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    fn intervals(spans: &[(usize, usize)]) -> Vec<LaneInterval> {
        spans
            .iter()
            .enumerate()
            .map(|(edge, (start_gap, end_gap))| LaneInterval {
                start_gap: *start_gap,
                end_gap: *end_gap,
                edge,
            })
            .collect()
    }
    fn lanes(spans: &[(usize, usize)]) -> Vec<usize> {
        assign_lanes(&intervals(spans))
            .into_iter()
            .enumerate()
            .map(|(i, (edge, lane))| {
                assert_eq!(edge, i, "outputs keep input order");
                lane
            })
            .collect()
    }
    #[test]
    fn interleaving_requires_partial_overlap() {
        let pair = |a: (usize, usize), b: (usize, usize)| {
            let v = intervals(&[a, b]);
            interleaved(&v[0], &v[1])
        };
        assert!(pair((1, 2), (2, 3)));
        assert!(pair((3, 2), (1, 2)));
        assert!(pair((1, 4), (3, 6)));
        assert!(!pair((1, 4), (2, 3)), "nested");
        assert!(!pair((1, 3), (1, 4)), "shared start");
        assert!(!pair((1, 4), (2, 4)), "shared end");
        assert!(!pair((1, 2), (3, 4)), "disjoint");
    }
    #[test]
    fn disjoint_detours_reuse_one_lane() {
        assert_eq!(lanes(&[(1, 2), (3, 4), (5, 6), (7, 8)]), vec![0; 4]);
        assert_eq!(lanes(&[(7, 8), (3, 4), (1, 2), (6, 5)]), vec![0; 4]);
    }
    #[test]
    fn touching_or_overlapping_intervals_keep_distinct_lanes() {
        assert_eq!(lanes(&[(1, 3), (3, 5)]), vec![0, 1]);
        assert_eq!(lanes(&[(3, 5), (1, 3)]), vec![1, 0]);
        assert_eq!(lanes(&[(1, 4), (2, 3), (5, 6), (4, 9)]), vec![0, 1, 0, 1]);
        assert_eq!(lanes(&[(2, 2), (2, 2)]), vec![0, 1]);
        assert!(assign_lanes(&[]).is_empty());
    }
}
