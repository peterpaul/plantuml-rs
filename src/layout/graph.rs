use super::{head, text};
use crate::domain::scene::pt;
use crate::{Bounds, ClassDiagram, Diagnostic, Limits, RelationKind, Scene, TextMeasurer};
use std::collections::VecDeque;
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
pub(crate) fn layout(
    c: &ClassDiagram,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let n = c.nodes.len();
    let mut adj = vec![Vec::new(); n];
    let mut rev = adj.clone();
    for e in &c.relations {
        adj[e.from].push(e.to);
        rev[e.to].push(e.from);
    }
    let (comp, count) = components(&adj, &rev);
    let mut dag = vec![Vec::new(); count];
    let mut indegree = vec![0usize; count];
    for e in &c.relations {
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
    let mut sizes = Vec::with_capacity(n);
    let mut header_heights = Vec::with_capacity(n);
    for node in &c.nodes {
        let label = if node.interface {
            format!("«interface»\n{}", node.label)
        } else {
            node.label.clone()
        };
        let (w, h) = text::dimensions(m, &label)?;
        header_heights.push(h + 20.0);
        let mut width = w;
        let mut height = h + 20.0;
        for member in &node.members {
            let (w, h) = text::dimensions(m, member)?;
            width = width.max(w);
            height += h + 4.0;
        }
        sizes.push((
            width.max(70.0) + 28.0,
            height + if node.members.is_empty() { 0.0 } else { 12.0 },
        ));
    }
    let mut max_card_height: f64 = 0.0;
    let mut max_card_width: f64 = 0.0;
    let mut max_label_width: f64 = 70.0;
    for e in &c.relations {
        max_label_width = max_label_width.max(text::dimensions(m, &e.label)?.0);
        for card in [&e.from_cardinality, &e.to_cardinality]
            .into_iter()
            .flatten()
        {
            let (w, h) = text::dimensions(m, card)?;
            max_card_height = max_card_height.max(h);
            max_card_width = max_card_width.max(w);
        }
    }
    let label_gap = max_label_width.max(max_card_width) + 40.0;
    let row_gap = (max_card_height * 2.0 + 30.0).max(110.0);
    let mut scene = Scene::new(limits, m.presentation);
    let mut y = 35.0;
    if let Some(title) = title {
        text::draw(&mut scene, m, title, 30.0, y)?;
        y += text::dimensions(m, title)?.1 + 25.0;
    }
    let mut bounds = vec![Bounds::default(); n];
    for row in rows {
        let mut x = 35.0;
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
    // Edges first, then opaque nodes keep routes out of node interiors.
    for (index, e) in c.relations.iter().enumerate() {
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
        let dashed = matches!(e.kind, RelationKind::Dependency | RelationKind::Realization);
        scene.line(points.clone(), dashed)?;
        match e.kind {
            RelationKind::Composition | RelationKind::Aggregation => {
                let tip = points[0];
                let next = points[1];
                let dx = next.x - tip.x;
                let dy = next.y - tip.y;
                let length = dx.hypot(dy);
                if length > 0.0 {
                    let ux = dx / length;
                    let uy = dy / length;
                    scene.push(crate::Primitive::Polygon {
                        points: vec![
                            tip,
                            pt(tip.x + ux * 7.0 - uy * 4.0, tip.y + uy * 7.0 + ux * 4.0),
                            pt(tip.x + ux * 14.0, tip.y + uy * 14.0),
                            pt(tip.x + ux * 7.0 + uy * 4.0, tip.y + uy * 7.0 - ux * 4.0),
                        ],
                        fill: if e.kind == RelationKind::Composition {
                            m.presentation.line_color.clone()
                        } else {
                            m.presentation.background_color.clone()
                        },
                    })?;
                }
            }
            RelationKind::Undirected => {}
            _ => head(
                &mut scene,
                points[points.len() - 2],
                points[points.len() - 1],
                matches!(
                    e.kind,
                    RelationKind::Inheritance | RelationKind::Realization
                ),
            )?,
        }
        for (card, endpoint, next) in [
            (e.from_cardinality.as_deref(), points[0], points[1]),
            (
                e.to_cardinality.as_deref(),
                points[points.len() - 1],
                points[points.len() - 2],
            ),
        ] {
            if let Some(card) = card {
                let (_, height) = text::dimensions(m, card)?;
                let y = if next.y < endpoint.y {
                    (endpoint.y - height - 5.0).max(5.0)
                } else {
                    endpoint.y + 5.0
                };
                text::draw(&mut scene, m, card, endpoint.x + 10.0, y)?;
            }
        }
        if !e.label.is_empty() {
            let anchor = points[1];
            text::draw(&mut scene, m, &e.label, anchor.x + 8.0, anchor.y + 5.0)?;
        }
    }
    for (id, node) in c.nodes.iter().enumerate() {
        let b = bounds[id];
        scene.node(b, "class")?;
        let label = if node.interface {
            format!("«interface»\n{}", node.label)
        } else {
            node.label.clone()
        };
        text::draw(&mut scene, m, &label, b.x + 14.0, b.y + 10.0)?;
        if !node.members.is_empty() {
            let mut y = b.y + header_heights[id];
            scene.line(vec![pt(b.x, y), pt(b.x + b.width, y)], false)?;
            y += 6.0;
            for member in &node.members {
                text::draw(&mut scene, m, member, b.x + 14.0, y)?;
                y += text::dimensions(m, member)?.1 + 4.0;
            }
        }
    }
    Ok(scene)
}
