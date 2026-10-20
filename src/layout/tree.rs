use super::text;
use crate::domain::scene::pt;
use crate::{Bounds, Diagnostic, Limits, MindMap, Scene, TextMeasurer};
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
    let mut columns: Vec<f64> = Vec::new();
    for (i, node) in tree.nodes.iter().enumerate() {
        if let Some(parent) = node.parent {
            depth[i] = depth[parent] + 1;
            children[parent].push(i);
        }
        let (w, h) = text::dimensions(m, &node.label)?;
        widths.push(w.max(40.0) + 24.0);
        heights.push(h + 20.0);
        if columns.len() <= depth[i] {
            columns.push(0.0);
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
    let mut column_x = vec![35.0; columns.len()];
    for i in 1..columns.len() {
        column_x[i] = column_x[i - 1] + columns[i - 1] + 60.0;
    }
    let mut scene = Scene::new(limits, m.presentation);
    let mut start = 30.0;
    if let Some(title) = title {
        text::draw(&mut scene, m, title, 30.0, start)?;
        start += text::dimensions(m, title)?.1 + 20.0;
    }
    let mut tops = vec![start; n];
    let mut boxes = vec![Bounds::default(); n];
    for i in 0..n {
        boxes[i] = Bounds {
            x: column_x[depth[i]],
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
            let x = a.x + a.width;
            let mid = (x + b.x) / 2.0;
            scene.line(
                vec![
                    pt(x, a.y + a.height / 2.0),
                    pt(mid, a.y + a.height / 2.0),
                    pt(mid, b.y + b.height / 2.0),
                    pt(b.x, b.y + b.height / 2.0),
                ],
                false,
            )?;
        }
    }
    for (i, node) in tree.nodes.iter().enumerate() {
        scene.node(boxes[i], "mindmap")?;
        text::draw(
            &mut scene,
            m,
            &node.label,
            boxes[i].x + 12.0,
            boxes[i].y + 10.0,
        )?;
    }
    Ok(scene)
}
