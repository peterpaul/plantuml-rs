use super::{arrow, head, text};
use crate::domain::scene::pt;
use crate::{
    Bounds, Diagnostic, Limits, Scene, Sequence, SequenceEventKind as Event, TextMeasurer,
};
pub(crate) fn layout(
    s: &Sequence,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let n = s.participants.len();
    let mut widths = Vec::with_capacity(n);
    let mut heights = Vec::with_capacity(n);
    for p in &s.participants {
        let (w, h) = text::dimensions(m, &p.label)?;
        widths.push((w + 24.0).max(70.0));
        heights.push(h + 20.0);
    }
    for e in &s.events {
        if let Event::Note { over, label } = &e.kind {
            widths[*over] = widths[*over].max(text::dimensions(m, label)?.0 + 36.0);
        }
    }
    let mut constraints = vec![Vec::new(); n];
    for e in &s.events {
        if let Event::Message {
            from, to, label, ..
        } = &e.kind
        {
            let (w, _) = text::dimensions(m, label)?;
            let left = (*from).min(*to);
            let right = (*from).max(*to);
            if left != right {
                constraints[right].push((left, w + 36.0));
            } else if right + 1 < n {
                constraints[right + 1].push((right, w + 65.0));
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in 0..n {
        x[i] = if i == 0 {
            widths[i] / 2.0 + 55.0
        } else {
            x[i - 1] + widths[i - 1] / 2.0 + widths[i] / 2.0 + 50.0
        };
        for &(left, gap) in &constraints[i] {
            x[i] = x[i].max(x[left] + gap);
        }
    }
    let mut scene = Scene::new(limits, m.presentation);
    let mut top = 28.0;
    if let Some(title) = title {
        text::draw(&mut scene, m, title, 28.0, top)?;
        top += text::dimensions(m, title)?.1 + 20.0;
    }
    let header_height = heights.iter().copied().fold(40.0, f64::max);
    let lifeline_top = top + header_height + 12.0;
    let mut y = lifeline_top + 24.0;
    let mut events = Vec::new();
    for e in &s.events {
        let h = match &e.kind {
            Event::Message { label, .. }
            | Event::Note { label, .. }
            | Event::FragmentStart { label, .. }
            | Event::Else(label) => text::dimensions(m, label)?.1 + 28.0,
            _ => 24.0,
        };
        events.push((e, y, h));
        y += h;
    }
    let bottom = y + 22.0;
    for (i, p) in s.participants.iter().enumerate() {
        let b = Bounds {
            x: x[i] - widths[i] / 2.0,
            y: top,
            width: widths[i],
            height: header_height,
        };
        scene.node(b, if p.actor { "actor" } else { "participant" })?;
        text::draw(&mut scene, m, &p.label, b.x + 12.0, b.y + 10.0)?;
        scene.line(vec![pt(x[i], lifeline_top), pt(x[i], bottom)], true)?;
    }
    let left = 25.0;
    let right = x[n - 1] + widths[n - 1] / 2.0 + 30.0;
    let mut fragments = Vec::new();
    let mut activations = vec![Vec::new(); n];
    for (e, y, h) in events {
        match &e.kind {
            Event::Message {
                from,
                to,
                dashed,
                label,
            } => {
                let yy = y + h - 8.0;
                if from == to {
                    let width = text::dimensions(m, label)?.0.max(30.0) + 22.0;
                    let a = pt(x[*from], yy);
                    let b = pt(a.x + width, yy);
                    let c = pt(b.x, yy + 15.0);
                    let d = pt(a.x, yy + 15.0);
                    scene.line(vec![a, b, c, d], *dashed)?;
                    head(&mut scene, c, d, false)?;
                    text::draw(&mut scene, m, label, a.x + 10.0, y)?;
                } else {
                    arrow(&mut scene, pt(x[*from], yy), pt(x[*to], yy), *dashed)?;
                    text::draw(&mut scene, m, label, x[*from].min(x[*to]) + 12.0, y)?;
                }
            }
            Event::Activate(id) => activations[*id].push(y),
            Event::Deactivate(id) => {
                let start = activations[*id].pop().expect("validated activation");
                scene.rect(
                    Bounds {
                        x: x[*id] - 5.0,
                        y: start,
                        width: 10.0,
                        height: y - start + 8.0,
                    },
                    "#dbeafe",
                    "activation",
                )?;
            }
            Event::Note { over, label } => {
                let (w, hh) = text::dimensions(m, label)?;
                let xx = x[*over] - (w + 24.0) / 2.0;
                scene.rect(
                    Bounds {
                        x: xx,
                        y,
                        width: w + 24.0,
                        height: hh + 16.0,
                    },
                    "#fef9c3",
                    "note",
                )?;
                text::draw(&mut scene, m, label, xx + 12.0, y + 8.0)?;
            }
            Event::FragmentStart { kind, label } => {
                fragments.push((y, fragments.len()));
                text::draw(
                    &mut scene,
                    m,
                    &format!("{kind} [{label}]"),
                    left + 10.0,
                    y + 3.0,
                )?;
            }
            Event::Else(label) => {
                scene.line(vec![pt(left, y), pt(right, y)], true)?;
                text::draw(&mut scene, m, &format!("[{label}]"), left + 10.0, y + 4.0)?;
            }
            Event::FragmentEnd => {
                let (start, depth) = fragments.pop().expect("validated fragment");
                let inset = depth as f64 * 4.0;
                scene.rect(
                    Bounds {
                        x: left + inset,
                        y: start,
                        width: right - left - inset * 2.0,
                        height: y - start + h,
                    },
                    "none",
                    "fragment",
                )?;
            }
        }
    }
    for (id, stack) in activations.iter().enumerate() {
        for start in stack {
            scene.rect(
                Bounds {
                    x: x[id] - 5.0,
                    y: *start,
                    width: 10.0,
                    height: bottom - start,
                },
                "#dbeafe",
                "activation",
            )?;
        }
    }
    // All geometry is bounds checked by Scene::push, including text and arrowheads.
    Ok(scene)
}
