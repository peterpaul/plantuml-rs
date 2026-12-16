use super::text;
use crate::domain::scene::pt;
use crate::{
    Bounds, Diagnostic, Limits, MindMap, Owner, Scene, TextMeasurer, TreeNodeStyle, TreeSide,
};
pub(crate) fn layout(
    tree: &MindMap,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let n = tree.nodes.len();
    let mut children = vec![Vec::new(); n];
    let mut depth = vec![0usize; n];
    let mut widths = Vec::with_capacity(n);
    let mut heights = Vec::with_capacity(n);
    // Column widths per depth, separately for the right side (including the root at
    // depth 0) and the left side.
    let mut right_columns: Vec<f64> = Vec::new();
    let mut left_columns: Vec<f64> = Vec::new();
    for (i, node) in tree.nodes.iter().enumerate() {
        if let Some(parent) = node.parent {
            depth[i] = depth[parent] + 1;
            children[parent].push(i);
        }
        let (w, h) = text::dimensions(m, &node.label)?;
        widths.push(w.max(40.0) + 24.0);
        heights.push(h + 20.0);
        let columns = match node.side {
            TreeSide::Left => &mut left_columns,
            TreeSide::Root | TreeSide::Right => &mut right_columns,
        };
        if columns.len() <= depth[i] {
            columns.resize(depth[i] + 1, 0.0);
        }
        columns[depth[i]] = columns[depth[i]].max(widths[i]);
    }
    let mut extents = heights.clone();
    for i in (0..n).rev() {
        if !children[i].is_empty() {
            let total = children[i].iter().map(|c| extents[*c]).sum::<f64>()
                + 20.0 * (children[i].len() - 1) as f64;
            extents[i] = extents[i].max(total);
        }
    }
    // Left-side columns extend leftward from the root; the root moves right so the
    // widest left column still starts at the 35-point margin.
    let left_span: f64 = left_columns.iter().skip(1).map(|w| w + 60.0).sum();
    let mut right_x = vec![35.0 + left_span; right_columns.len()];
    for i in 1..right_columns.len() {
        right_x[i] = right_x[i - 1] + right_columns[i - 1] + 60.0;
    }
    // Left column d is right-aligned at `left_edge[d]`.
    let mut left_edge = vec![0.0; left_columns.len()];
    if left_columns.len() > 1 {
        left_edge[1] = right_x[0] - 60.0;
        for d in 2..left_columns.len() {
            left_edge[d] = left_edge[d - 1] - left_columns[d - 1] - 60.0;
        }
    }
    let mut scene = Scene::new(limits, m.presentation);
    let mut start = 30.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 30.0, start)
        })?;
        start += text::dimensions(m, title)?.1 + 20.0;
    }
    let mut tops = vec![start; n];
    let mut boxes = vec![Bounds::default(); n];
    for i in 0..n {
        let x = match tree.nodes[i].side {
            TreeSide::Left => left_edge[depth[i]] - widths[i],
            TreeSide::Root | TreeSide::Right => right_x[depth[i]],
        };
        boxes[i] = Bounds {
            x,
            y: tops[i] + (extents[i] - heights[i]) / 2.0,
            width: widths[i],
            height: heights[i],
        };
        let total = children[i].iter().map(|c| extents[*c]).sum::<f64>()
            + 20.0 * children[i].len().saturating_sub(1) as f64;
        let mut next = tops[i] + (extents[i] - total) / 2.0;
        for &child in &children[i] {
            tops[child] = next;
            next += extents[child] + 20.0;
        }
    }
    for (i, node) in tree.nodes.iter().enumerate() {
        if let Some(parent) = node.parent {
            let a = boxes[parent];
            let b = boxes[i];
            // Connectors leave the parent's side facing the child.
            let (start, end) = if node.side == TreeSide::Left {
                (a.x, b.x + b.width)
            } else {
                (a.x + a.width, b.x)
            };
            let mid = (start + end) / 2.0;
            scene.with_owner(Owner::Edge(i), |scene| {
                scene.line(
                    vec![
                        pt(start, a.y + a.height / 2.0),
                        pt(mid, a.y + a.height / 2.0),
                        pt(mid, b.y + b.height / 2.0),
                        pt(end, b.y + b.height / 2.0),
                    ],
                    false,
                )
            })?;
        }
    }
    for (i, node) in tree.nodes.iter().enumerate() {
        scene.with_owner(Owner::Node(i), |scene| {
            match &node.style {
                TreeNodeStyle::Boxed => scene.node(boxes[i], "mindmap")?,
                TreeNodeStyle::Filled(fill) => scene.rect(boxes[i], fill, "mindmap")?,
                TreeNodeStyle::Unboxed => {}
            }
            text::draw(scene, m, &node.label, boxes[i].x + 12.0, boxes[i].y + 10.0)
        })?;
    }
    Ok(scene)
}
