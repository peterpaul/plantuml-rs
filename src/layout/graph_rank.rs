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
    let mut adj = vec![Vec::new(); n];
    for e in edges.iter().filter(|e| e.from != e.to) {
        adj[e.from].push(e.to);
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
    rows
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
    #[test]
    fn deep_graphs_rank_iteratively() {
        let n = 40_000;
        let edges: Vec<_> = (0..n).map(|i| edge(i, (i + 1) % n)).collect();
        assert_eq!(rank_rows(n, &edges).len(), n);
    }
}
