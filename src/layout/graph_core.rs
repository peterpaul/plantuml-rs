//! Family-independent measured graph geometry: ranks, placement, routes and label rectangles.
//!
//! Inputs are measured rectangular node envelopes and directed endpoint indexes. Family
//! adapters own glyphs, line styles, decorations and text emission.
use crate::domain::scene::pt;
use crate::{Bounds, Diagnostic, DiagnosticCode, Limits, Point};
use std::collections::VecDeque;
pub(crate) struct GraphEdgeSpec {
    pub from: usize,
    pub to: usize,
    pub label_size: Option<(f64, f64)>,
    pub from_label_size: Option<(f64, f64)>,
    pub to_label_size: Option<(f64, f64)>,
}
#[derive(Debug)]
pub(crate) struct EdgeGeometry {
    pub points: Vec<Point>,
    pub label: Option<Bounds>,
    pub from_label: Option<Bounds>,
    pub to_label: Option<Bounds>,
}
#[derive(Debug)]
pub(crate) struct GraphGeometry {
    pub nodes: Vec<Bounds>,
    pub edges: Vec<EdgeGeometry>,
}
/// Iterative Kosaraju decomposition keeps deep user graphs off the native call stack.
fn components(adj: &[Vec<usize>], rev: &[Vec<usize>]) -> (Vec<usize>, usize) {
    let n = adj.len();
    let mut seen = vec![false; n];
    let mut order = Vec::with_capacity(n);
    for root in 0..n {
        if seen[root] {
            continue;
        }
        seen[root] = true;
        let mut stack = vec![(root, 0)];
        while let Some((v, index)) = stack.last_mut() {
            if *index < adj[*v].len() {
                let next = adj[*v][*index];
                *index += 1;
                if !seen[next] {
                    seen[next] = true;
                    stack.push((next, 0));
                }
            } else {
                let (v, _) = stack.pop().expect("nonempty");
                order.push(v);
            }
        }
    }
    let mut component = vec![usize::MAX; n];
    let mut count = 0;
    for &root in order.iter().rev() {
        if component[root] != usize::MAX {
            continue;
        }
        component[root] = count;
        let mut stack = vec![root];
        while let Some(v) = stack.pop() {
            for &next in &rev[v] {
                if component[next] == usize::MAX {
                    component[next] = count;
                    stack.push(next);
                }
            }
        }
        count += 1;
    }
    (component, count)
}
fn valid_size(size: (f64, f64)) -> bool {
    size.0.is_finite() && size.1.is_finite() && size.0 >= 0.0 && size.1 >= 0.0
}
fn check_inputs(sizes: &[(f64, f64)], edges: &[GraphEdgeSpec]) -> Result<(), Diagnostic> {
    if !sizes.iter().copied().all(valid_size) {
        return Err(Diagnostic::new(
            DiagnosticCode::InvalidMetrics,
            "graph node size must be finite and nonnegative",
        ));
    }
    for e in edges {
        if e.from >= sizes.len() || e.to >= sizes.len() {
            return Err(Diagnostic::new(
                DiagnosticCode::UnknownIdentifier,
                "graph edge endpoint does not name a node",
            ));
        }
        if ![e.label_size, e.from_label_size, e.to_label_size]
            .into_iter()
            .flatten()
            .all(valid_size)
        {
            return Err(Diagnostic::new(
                DiagnosticCode::InvalidMetrics,
                "graph label size must be finite and nonnegative",
            ));
        }
    }
    Ok(())
}
/// Rows from the strongly connected component condensation, ordered by bounded barycenter sweeps.
fn rows(n: usize, edges: &[GraphEdgeSpec]) -> Vec<Vec<usize>> {
    let mut adj = vec![Vec::new(); n];
    let mut rev = adj.clone();
    for e in edges {
        adj[e.from].push(e.to);
        rev[e.to].push(e.from);
    }
    let (comp, count) = components(&adj, &rev);
    let mut dag = vec![Vec::new(); count];
    let mut indegree = vec![0usize; count];
    for e in edges {
        let a = comp[e.from];
        let b = comp[e.to];
        if a != b {
            dag[a].push(b);
            indegree[b] += 1;
        }
    }
    let mut queue: VecDeque<_> = (0..count).filter(|i| indegree[*i] == 0).collect();
    let mut rank = vec![0usize; count];
    while let Some(v) = queue.pop_front() {
        for &next in &dag[v] {
            rank[next] = rank[next].max(rank[v] + 1);
            indegree[next] -= 1;
            if indegree[next] == 0 {
                queue.push_back(next);
            }
        }
    }
    let mut rows = vec![Vec::new(); rank.iter().copied().max().unwrap_or(0) + 1];
    for id in 0..n {
        rows[rank[comp[id]]].push(id);
    }
    let mut position = vec![0usize; n];
    for _ in 0..4 {
        for row in &mut rows {
            for (i, id) in row.iter().enumerate() {
                position[*id] = i;
            }
            row.sort_by_key(|id| {
                let sum = rev[*id].iter().map(|v| position[*v]).sum::<usize>();
                if rev[*id].is_empty() {
                    position[*id] * 1024
                } else {
                    sum * 1024 / rev[*id].len()
                }
            });
        }
    }
    rows
}
pub(crate) fn layout_geometry(
    sizes: &[(f64, f64)],
    edges: &[GraphEdgeSpec],
    origin: Point,
    limits: &Limits,
) -> Result<GraphGeometry, Diagnostic> {
    check_inputs(sizes, edges)?;
    let n = sizes.len();
    let rows = rows(n, edges);
    let mut max_card_height: f64 = 0.0;
    let mut max_card_width: f64 = 0.0;
    let mut max_label_width: f64 = 70.0;
    for e in edges {
        max_label_width = max_label_width.max(e.label_size.map_or(0.0, |s| s.0));
        for (w, h) in [e.from_label_size, e.to_label_size].into_iter().flatten() {
            max_card_height = max_card_height.max(h);
            max_card_width = max_card_width.max(w);
        }
    }
    let label_gap = max_label_width.max(max_card_width) + 40.0;
    let row_gap = (max_card_height * 2.0 + 30.0).max(110.0);
    let mut y = origin.y;
    let mut bounds = vec![Bounds::default(); n];
    for row in rows {
        let mut x = origin.x;
        let mut row_h: f64 = 0.0;
        for id in row {
            let (w, h) = sizes[id];
            bounds[id] = Bounds {
                x,
                y,
                width: w,
                height: h,
            };
            x += w + label_gap;
            row_h = row_h.max(h);
        }
        y += row_h + row_gap;
    }
    let mut result = Vec::with_capacity(edges.len());
    for (index, e) in edges.iter().enumerate() {
        let a = bounds[e.from];
        let b = bounds[e.to];
        let ax = a.x + a.width / 2.0;
        let bx = b.x + b.width / 2.0;
        let lane = 24.0 + (index % 5) as f64 * 12.0;
        let points = if e.from == e.to {
            vec![
                pt(a.x + a.width, a.y + a.height * 0.35),
                pt(a.x + a.width + lane, a.y + a.height * 0.35),
                pt(a.x + a.width + lane, a.y + a.height + lane),
                pt(ax, a.y + a.height + lane),
                pt(ax, a.y + a.height),
            ]
        } else if (a.y - b.y).abs() < 1.0 {
            let route_y = (a.y + a.height).max(b.y + b.height) + lane;
            vec![
                pt(ax, a.y + a.height),
                pt(ax, route_y),
                pt(bx, route_y),
                pt(bx, b.y + b.height),
            ]
        } else if a.y < b.y {
            let mid = (a.y + a.height + b.y) / 2.0;
            vec![
                pt(ax, a.y + a.height),
                pt(ax, mid),
                pt(bx, mid),
                pt(bx, b.y),
            ]
        } else {
            let mid = (b.y + b.height + a.y) / 2.0;
            vec![
                pt(ax, a.y),
                pt(ax, mid),
                pt(bx, mid),
                pt(bx, b.y + b.height),
            ]
        };
        let end_label = |size: Option<(f64, f64)>, endpoint: Point, next: Point| {
            size.map(|(width, height)| Bounds {
                x: endpoint.x + 10.0,
                y: if next.y < endpoint.y {
                    (endpoint.y - height - 5.0).max(5.0)
                } else {
                    endpoint.y + 5.0
                },
                width,
                height,
            })
        };
        let last = points.len() - 1;
        result.push(EdgeGeometry {
            label: e.label_size.map(|(width, height)| Bounds {
                x: points[1].x + 8.0,
                y: points[1].y + 5.0,
                width,
                height,
            }),
            from_label: end_label(e.from_label_size, points[0], points[1]),
            to_label: end_label(e.to_label_size, points[last], points[last - 1]),
            points,
        });
    }
    let _ = limits;
    Ok(GraphGeometry {
        nodes: bounds,
        edges: result,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn edge(from: usize, to: usize) -> GraphEdgeSpec {
        GraphEdgeSpec {
            from,
            to,
            label_size: Some((30.0, 12.0)),
            from_label_size: None,
            to_label_size: None,
        }
    }
    fn touches(b: &Bounds, p: Point) -> bool {
        let e = 0.01;
        let in_x = p.x >= b.x - e && p.x <= b.x + b.width + e;
        let in_y = p.y >= b.y - e && p.y <= b.y + b.height + e;
        (in_x && ((p.y - b.y).abs() < e || (p.y - b.y - b.height).abs() < e))
            || (in_y && ((p.x - b.x).abs() < e || (p.x - b.x - b.width).abs() < e))
    }
    #[test]
    fn geometry_results_keep_input_indexes() {
        let sizes = [(80.0, 40.0), (120.0, 60.0), (60.0, 30.0), (90.0, 50.0)];
        // Deliberately not in topological or index order.
        let specs = [edge(2, 3), edge(0, 1), edge(3, 0), edge(1, 2), edge(0, 2)];
        let g = layout_geometry(&sizes, &specs, pt(10.0, 10.0), &Limits::default()).unwrap();
        assert_eq!(g.nodes.len(), sizes.len());
        assert_eq!(g.edges.len(), specs.len());
        for (b, (w, h)) in g.nodes.iter().zip(sizes) {
            assert_eq!((b.width, b.height), (w, h));
        }
        for (e, spec) in g.edges.iter().zip(&specs) {
            assert!(touches(&g.nodes[spec.from], e.points[0]));
            assert!(touches(&g.nodes[spec.to], *e.points.last().unwrap()));
            assert!(e.label.is_some());
            assert!(e.from_label.is_none() && e.to_label.is_none());
        }
    }
    #[test]
    fn geometry_rejects_invalid_indexes_and_metrics() {
        let limits = Limits::default();
        let sizes = [(10.0, 10.0), (10.0, 10.0)];
        let err = layout_geometry(&sizes, &[edge(0, 2)], pt(0.0, 0.0), &limits).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
        for bad in [(f64::NAN, 1.0), (-1.0, 1.0), (1.0, f64::INFINITY)] {
            let err = layout_geometry(&[bad, (1.0, 1.0)], &[edge(0, 1)], pt(0.0, 0.0), &limits)
                .unwrap_err();
            assert_eq!(err.code, DiagnosticCode::InvalidMetrics);
        }
        let mut labelled = edge(0, 1);
        labelled.to_label_size = Some((f64::NAN, 2.0));
        let err = layout_geometry(&sizes, &[labelled], pt(0.0, 0.0), &limits).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::InvalidMetrics);
    }
}
