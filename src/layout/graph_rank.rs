//! Ranking-only acyclic orientation. Semantic edge directions are never changed; cycles
//! are broken in a temporary copy so they spread over several rows.
use super::graph_core::GraphEdgeSpec;
/// Total node order: reverse finishing order of an iterative DFS whose roots and outgoing
/// edges are visited in source order.
fn finishing_order(n: usize, adj: &[Vec<usize>]) -> Vec<usize> {
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    for root in 0..n {
        if seen[root] {
            continue;
        }
        seen[root] = true;
        let mut stack = vec![(root, 0)];
        while let Some((v, index)) = stack.last_mut() {
            if let Some(&next) = adj[*v].get(*index) {
                *index += 1;
                if !seen[next] {
                    seen[next] = true;
                    stack.push((next, 0));
                }
            } else {
                order.push(stack.pop().expect("nonempty").0);
            }
        }
    }
    order.reverse();
    order
}
/// Rows of node indexes. Each node appears exactly once; self edges do not affect ranks.
pub(crate) fn rank_rows(n: usize, edges: &[GraphEdgeSpec]) -> Vec<Vec<usize>> {
    // Ranking-first end of each edge: `from`, or `to` for a reversed class arrow. Only the
    // visit order below uses it, so a hinted edge is placed earlier when the graph allows it.
    let first = |e: &GraphEdgeSpec| if e.to_ranks_first { e.to } else { e.from };
    let second = |e: &GraphEdgeSpec| if e.to_ranks_first { e.from } else { e.to };
    let mut adj = vec![Vec::new(); n];
    for e in edges.iter().filter(|e| e.from != e.to) {
        adj[first(e)].push(second(e));
    }
    let order = finishing_order(n, &adj);
    let mut position = vec![0usize; n];
    for (i, v) in order.iter().enumerate() {
        position[*v] = i;
    }
    // Temporary DAG: every non-self edge points from the earlier to the later node.
    let mut forward = vec![Vec::new(); n];
    let mut backward = vec![Vec::new(); n];
    for e in edges.iter().filter(|e| e.from != e.to) {
        let (a, b) = if position[e.from] < position[e.to] {
            (e.from, e.to)
        } else {
            (e.to, e.from)
        };
        forward[a].push(b);
        backward[b].push(a);
    }
    // Longest path in topological (position) order.
    let mut rank = vec![0usize; n];
    for &v in &order {
        for &next in &forward[v] {
            rank[next] = rank[next].max(rank[v] + 1);
        }
    }
    let mut rows = vec![Vec::new(); rank.iter().copied().max().unwrap_or(0) + 1];
    for id in 0..n {
        rows[rank[id]].push(id);
    }
    // Bounded barycenter sweeps over ranking predecessors, with source-order tie breaks.
    let mut slot = vec![0usize; n];
    for _ in 0..4 {
        for row in &mut rows {
            for (i, id) in row.iter().enumerate() {
                slot[*id] = i;
            }
            row.sort_by_key(|id| {
                let preds = &backward[*id];
                if preds.is_empty() {
                    slot[*id] * 1024
                } else {
                    preds.iter().map(|v| slot[*v]).sum::<usize>() * 1024 / preds.len()
                }
            });
        }
    }
    refine_rows(rows, n, edges, &rank)
}

/// Largest number of adjacent-rank edges for which crossing refinement runs. Larger graphs keep
/// the barycenter order, which bounds the quadratic crossing count.
const REFINE_EDGE_LIMIT: usize = 2000;
/// Refinement rounds. Each round runs a downward and an upward barycenter sweep followed by
/// adjacent transpositions; the best order seen is kept.
const REFINE_ROUNDS: usize = 8;

/// Crossings between adjacent-rank edges, counted on row positions. Edges of one layer pair
/// are compared; shared endpoints and collinear pairs are not crossings.
fn layer_crossings(rows: &[Vec<usize>], edges: &[(usize, usize)], rank: &[usize]) -> usize {
    let mut pos = vec![0usize; rank.len()];
    for row in rows {
        for (i, id) in row.iter().enumerate() {
            pos[*id] = i;
        }
    }
    let mut total = 0;
    for (i, &(u1, l1)) in edges.iter().enumerate() {
        for &(u2, l2) in &edges[i + 1..] {
            if rank[u1] == rank[u2] && crosses(&pos, (u1, l1), (u2, l2)) {
                total += 1;
            }
        }
    }
    total
}

fn crosses(pos: &[usize], e: (usize, usize), f: (usize, usize)) -> bool {
    if e.0 == f.0 || e.1 == f.1 {
        return false;
    }
    let up = pos[e.0] as isize - pos[f.0] as isize;
    let low = pos[e.1] as isize - pos[f.1] as isize;
    up * low < 0
}

/// Barycenter sweep of every row against its neighbours in the adjacent row, top-down or
/// bottom-up. Positions are refreshed after each row, so the neighbour row is always current.
fn barycenter_sweep(rows: &mut [Vec<usize>], nbrs: &[Vec<usize>], downward: bool) {
    let mut slot = vec![0usize; nbrs.len()];
    for row in rows.iter() {
        for (i, id) in row.iter().enumerate() {
            slot[*id] = i;
        }
    }
    let count = rows.len();
    for step in 0..count {
        let r = if downward { step } else { count - 1 - step };
        let row = &mut rows[r];
        row.sort_by_key(|id| {
            let adj = &nbrs[*id];
            if adj.is_empty() {
                slot[*id] * 1024
            } else {
                adj.iter().map(|v| slot[*v]).sum::<usize>() * 1024 / adj.len()
            }
        });
        for (i, id) in row.iter().enumerate() {
            slot[*id] = i;
        }
    }
}

/// Swap adjacent nodes whenever that strictly reduces crossings with their incident edges.
/// Returns whether any swap was made.
fn transpose(rows: &mut [Vec<usize>], inc: &[Vec<(usize, usize)>], rank: &[usize]) -> bool {
    let mut pos = vec![0usize; rank.len()];
    for row in rows.iter() {
        for (i, id) in row.iter().enumerate() {
            pos[*id] = i;
        }
    }
    let pair_cost = |pos: &[usize], a: usize, b: usize| -> usize {
        let mut total = 0;
        for e in &inc[a] {
            for f in &inc[b] {
                if rank[e.0] == rank[f.0] && crosses(pos, *e, *f) {
                    total += 1;
                }
            }
        }
        total
    };
    let mut changed = false;
    for row in rows.iter_mut() {
        for i in 0..row.len().saturating_sub(1) {
            let (a, b) = (row[i], row[i + 1]);
            let before = pair_cost(&pos, a, b);
            pos[a] = i + 1;
            pos[b] = i;
            if pair_cost(&pos, a, b) < before {
                row.swap(i, i + 1);
                changed = true;
            } else {
                pos[a] = i;
                pos[b] = i + 1;
            }
        }
    }
    changed
}

/// Refine the barycenter order by alternating sweeps and transpositions. Only a strictly
/// smaller crossing count replaces the input order, so an input with no crossings is unchanged.
fn refine_rows(
    rows: Vec<Vec<usize>>,
    n: usize,
    edges: &[GraphEdgeSpec],
    rank: &[usize],
) -> Vec<Vec<usize>> {
    let mut layer_edges: Vec<(usize, usize)> = Vec::new();
    let mut inc = vec![Vec::new(); n];
    let mut above = vec![Vec::new(); n];
    let mut below = vec![Vec::new(); n];
    for e in edges.iter().filter(|e| e.from != e.to) {
        let (u, l) = if rank[e.from] < rank[e.to] {
            (e.from, e.to)
        } else {
            (e.to, e.from)
        };
        if rank[l] != rank[u] + 1 {
            continue;
        }
        layer_edges.push((u, l));
        inc[u].push((u, l));
        inc[l].push((u, l));
        below[u].push(l);
        above[l].push(u);
    }
    if layer_edges.len() > REFINE_EDGE_LIMIT {
        return rows;
    }
    let mut best = rows.clone();
    let mut best_cost = layer_crossings(&best, &layer_edges, rank);
    if best_cost == 0 {
        return rows;
    }
    let mut current = rows;
    for _ in 0..REFINE_ROUNDS {
        barycenter_sweep(&mut current, &above, true);
        barycenter_sweep(&mut current, &below, false);
        while transpose(&mut current, &inc, rank) {}
        let cost = layer_crossings(&current, &layer_edges, rank);
        if cost < best_cost {
            best_cost = cost;
            best = current.clone();
        }
        if best_cost == 0 {
            break;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    fn edge(from: usize, to: usize) -> GraphEdgeSpec {
        GraphEdgeSpec {
            from,
            to,
            label_size: None,
            from_label_size: None,
            to_label_size: None,
            to_ranks_first: false,
        }
    }
    fn ranks(n: usize, edges: &[GraphEdgeSpec]) -> Vec<usize> {
        let mut rank = vec![usize::MAX; n];
        for (r, row) in rank_rows(n, edges).iter().enumerate() {
            for id in row {
                assert_eq!(rank[*id], usize::MAX, "node placed twice");
                rank[*id] = r;
            }
        }
        assert!(rank.iter().all(|r| *r != usize::MAX));
        rank
    }
    #[test]
    fn simple_cycle_uses_ten_distinct_ranks() {
        let edges: Vec<_> = (0..10).map(|i| edge(i, (i + 1) % 10)).collect();
        assert_eq!(ranks(10, &edges), (0..10).collect::<Vec<_>>());
        let big: Vec<_> = (0..100).map(|i| edge(i, (i + 1) % 100)).collect();
        assert!(rank_rows(100, &big).iter().all(|r| r.len() == 1));
    }
    #[test]
    fn dags_disconnected_self_and_empty_graphs_rank() {
        assert!(rank_rows(0, &[]).iter().all(Vec::is_empty));
        assert_eq!(
            ranks(3, &[edge(0, 1), edge(0, 2), edge(1, 2)]),
            vec![0, 1, 2]
        );
        assert_eq!(ranks(3, &[edge(1, 1)]), vec![0, 0, 0]);
        let shuffled = [edge(2, 0), edge(0, 1), edge(1, 2), edge(1, 0)];
        assert_eq!(rank_rows(3, &shuffled), rank_rows(3, &shuffled));
    }
    /// Proper crossings between edges that join adjacent rows, counted on row positions.
    fn adjacent_row_crossings(rows: &[Vec<usize>], edges: &[GraphEdgeSpec]) -> usize {
        let mut pos = vec![
            0usize;
            edges
                .iter()
                .map(|e| e.from.max(e.to) + 1)
                .max()
                .unwrap_or(0)
        ];
        let mut rank = vec![0usize; pos.len()];
        for (r, row) in rows.iter().enumerate() {
            for (i, id) in row.iter().enumerate() {
                pos[*id] = i;
                rank[*id] = r;
            }
        }
        let spans: Vec<(usize, usize)> = edges
            .iter()
            .filter(|e| e.from != e.to)
            .map(|e| (e.from, e.to))
            .filter(|&(a, b)| rank[a] + 1 == rank[b] || rank[b] + 1 == rank[a])
            .map(|(a, b)| if rank[a] < rank[b] { (a, b) } else { (b, a) })
            .collect();
        let mut total = 0;
        for (i, &(a1, b1)) in spans.iter().enumerate() {
            for &(a2, b2) in &spans[i + 1..] {
                if rank[a1] == rank[a2]
                    && (pos[a1] as isize - pos[a2] as isize) * (pos[b1] as isize - pos[b2] as isize)
                        < 0
                {
                    total += 1;
                }
            }
        }
        total
    }

    /// Fixture where the four barycenter sweeps leave one avoidable crossing: the current
    /// order is [[0, 1, 2], [4, 3]], while [[0, 2, 1], [4, 3]] is crossing free.
    #[test]
    fn avoidable_crossing_is_removed() {
        let edges = [edge(0, 4), edge(1, 3), edge(2, 3), edge(2, 4)];
        let rows = rank_rows(5, &edges);
        assert_eq!(adjacent_row_crossings(&rows, &edges), 0, "{rows:?}");
    }

    #[test]
    fn deep_graphs_rank_iteratively() {
        let n = 40_000;
        let edges: Vec<_> = (0..n).map(|i| edge(i, (i + 1) % n)).collect();
        assert_eq!(rank_rows(n, &edges).len(), n);
    }
}
