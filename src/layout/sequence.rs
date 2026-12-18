use super::{arrow, head, text};
use crate::domain::scene::pt;
use crate::{
    Bounds, Diagnostic, Limits, Owner, ParticipantKind, Primitive, Scene, Sequence, SequenceEvent,
    SequenceEventKind as Event, TextMeasurer,
};

/// Header space reserved left of the label for a glyph (14 px glyph at 8 px from the left edge).
const GLYPH_INSET: f64 = 20.0;
/// Horizontal padding of a participant box around its label (7 per side, as PlantUML).
const BOX_PAD_X: f64 = 14.0;
/// Vertical padding of a participant box around its label block, which includes the 4-unit
/// leading `text::dimensions` adds per line.
const BOX_PAD_Y: f64 = 10.0;
/// Free space between two adjacent participant boxes (PlantUML 1.2026.10 measures 10).
const BOX_GAP: f64 = 10.0;
/// Space between a `box` frame and the participant headers it surrounds.
const GROUP_PAD: f64 = 10.0;
/// Vertical space reserved above the headers for a group title, around the title's height.
const GROUP_TITLE_PAD: f64 = 16.0;
/// Clear space between a message label's end and the next lifeline it must not touch.
const LABEL_CLEARANCE: f64 = 24.0;
/// Extra row height above a one-line message label, so that consecutive messages are 28.95
/// apart (PlantUML 1.2026.10 measures 28.949 for one-line labels).
const MESSAGE_ROW_GAP: f64 = 9.3;
/// Baseline of a message label above its arrow (PlantUML 1.2026.10 measures 4.755).
const LABEL_ARROW_GAP: f64 = 4.75;

/// Header glyph for a non-plain participant kind, drawn inside a 14 by 14 square at `(x, y)`.
/// Only existing primitives are used: ellipses and polylines.
fn draw_glyph(
    scene: &mut Scene,
    background: &str,
    kind: ParticipantKind,
    x: f64,
    y: f64,
) -> Result<(), Diagnostic> {
    let ellipse = |scene: &mut Scene, bounds: Bounds| {
        scene.push(Primitive::Ellipse {
            bounds,
            fill: background.to_owned(),
        })
    };
    let bounds = |bx: f64, by: f64, width: f64, height: f64| Bounds {
        x: bx,
        y: by,
        width,
        height,
    };
    match kind {
        // Plain and actor headers have their own drawing paths.
        ParticipantKind::Plain | ParticipantKind::Actor => Ok(()),
        ParticipantKind::Database => {
            scene.line(vec![pt(x, y + 2.0), pt(x, y + 12.0)], false)?;
            scene.line(vec![pt(x + 14.0, y + 2.0), pt(x + 14.0, y + 12.0)], false)?;
            ellipse(scene, bounds(x, y, 14.0, 4.0))?;
            ellipse(scene, bounds(x, y + 10.0, 14.0, 4.0))
        }
        ParticipantKind::Entity => {
            ellipse(scene, bounds(x, y, 14.0, 14.0))?;
            scene.line(vec![pt(x, y + 11.0), pt(x + 14.0, y + 11.0)], false)
        }
        ParticipantKind::Control => {
            ellipse(scene, bounds(x, y, 14.0, 14.0))?;
            scene.line(
                vec![
                    pt(x + 4.0, y + 3.0),
                    pt(x + 10.0, y + 7.0),
                    pt(x + 4.0, y + 11.0),
                ],
                false,
            )
        }
        ParticipantKind::Boundary => {
            scene.line(vec![pt(x, y + 1.0), pt(x, y + 13.0)], false)?;
            scene.line(vec![pt(x, y + 7.0), pt(x + 4.0, y + 7.0)], false)?;
            ellipse(scene, bounds(x + 4.0, y, 10.0, 14.0))
        }
        ParticipantKind::Queue => {
            scene.line(
                vec![
                    pt(x, y + 2.0),
                    pt(x + 14.0, y + 2.0),
                    pt(x + 14.0, y + 12.0),
                    pt(x, y + 12.0),
                    pt(x, y + 2.0),
                ],
                false,
            )?;
            scene.line(vec![pt(x, y + 7.0), pt(x + 14.0, y + 7.0)], false)
        }
        ParticipantKind::Collections => {
            scene.line(
                vec![
                    pt(x + 4.0, y),
                    pt(x + 14.0, y),
                    pt(x + 14.0, y + 10.0),
                    pt(x + 4.0, y + 10.0),
                    pt(x + 4.0, y),
                ],
                false,
            )?;
            scene.line(
                vec![
                    pt(x, y + 4.0),
                    pt(x + 10.0, y + 4.0),
                    pt(x + 10.0, y + 14.0),
                    pt(x, y + 14.0),
                    pt(x, y + 4.0),
                ],
                false,
            )
        }
    }
}
fn message_label(label: &str, number: Option<u64>) -> String {
    number.map_or_else(|| label.to_owned(), |n| format!("{n}. {label}"))
}
pub(crate) fn layout(
    s: &Sequence,
    title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    let n = s.participants.len();
    // Messages and notes are drawn at PlantUML's 13; participants and titles keep the base size.
    let label_m = m.role(13.0);
    let mut widths = Vec::with_capacity(n);
    let mut heights = Vec::with_capacity(n);
    let mut label_sizes = Vec::with_capacity(n);
    for p in &s.participants {
        let (w, h) = text::dimensions(m, &p.label)?;
        let inset = match p.kind {
            ParticipantKind::Plain | ParticipantKind::Actor => 0.0,
            _ => GLYPH_INSET,
        };
        // Spacing basis: a box is its label plus padding, so adjacent lifelines sit half a box
        // apart plus `BOX_GAP`. Actor columns keep their 70-unit minimum.
        widths.push(if p.actor {
            (w + 24.0).max(70.0)
        } else {
            w + BOX_PAD_X + inset
        });
        heights.push(h + if p.actor { 65.0 } else { 20.0 });
        label_sizes.push((w, h));
    }
    for e in &s.events {
        if let Event::Note { over, label } = &e.kind {
            widths[*over] = widths[*over].max(text::dimensions(&label_m, label)?.0 + 36.0);
        }
    }
    let mut constraints = vec![Vec::new(); n];
    // A group title must fit inside its frame: a single participant widens to the title, and a
    // span of participants keeps its first and last lifelines apart by the title plus padding.
    let mut group_start = vec![false; n];
    let mut group_end = vec![false; n];
    for g in &s.groups {
        group_start[g.first] = true;
        group_end[g.last] = true;
        let (title_w, _) = text::dimensions(m, &g.title)?;
        if g.first == g.last {
            widths[g.first] = widths[g.first].max(title_w);
        } else {
            constraints[g.last].push((g.first, title_w + 2.0 * GROUP_PAD));
        }
    }
    // Room needed left of the first lifeline and right of the last one by side notes.
    let mut lead = 0.0_f64;
    let mut reach = 0.0_f64;
    let mut max_depth = vec![0usize; n];
    let mut depth = vec![0usize; n];
    for e in &s.events {
        match &e.kind {
            Event::Activate(id) => {
                depth[*id] += 1;
                max_depth[*id] = max_depth[*id].max(depth[*id]);
            }
            Event::Deactivate(id) => depth[*id] -= 1,
            Event::Message {
                from,
                to,
                label,
                number,
                ..
            } => {
                let (w, _) = text::dimensions(&label_m, &message_label(label, *number))?;
                let left = (*from).min(*to);
                let right = (*from).max(*to);
                if left != right {
                    // The label starts 12 right of the left lifeline. Every lifeline it spans,
                    // the right one included, must clear its end by `LABEL_CLEARANCE`.
                    for constraint in &mut constraints[left + 1..=right] {
                        constraint.push((left, w + LABEL_CLEARANCE));
                    }
                } else if right + 1 < n {
                    constraints[right + 1].push((right, w + 65.0 + depth[*from] as f64 * 5.0));
                }
            }
            Event::SideNote { over, right, label } => {
                let w = text::dimensions(&label_m, label)?.0 + 24.0;
                match (*right, *over) {
                    (true, o) if o + 1 < n => constraints[o + 1].push((o, w + 20.0)),
                    (true, _) => reach = reach.max(w + 20.0),
                    (false, 0) => lead = lead.max(w + 35.0),
                    (false, o) => constraints[o].push((o - 1, w + 20.0)),
                }
            }
            Event::SpanNote { first, last, label } => {
                let w = text::dimensions(&label_m, label)?.0;
                if first == last {
                    widths[*first] = widths[*first].max(w + 36.0);
                } else {
                    constraints[(*first).max(*last)].push(((*first).min(*last), w + 36.0));
                }
            }
            Event::Ref { first, last, label } => {
                let w = text::dimensions(m, label)?.0;
                if first == last {
                    widths[*first] = widths[*first].max(w + 36.0);
                } else {
                    constraints[(*first).max(*last)].push(((*first).min(*last), w + 36.0));
                }
            }
            _ => {}
        }
    }
    let mut x = vec![0.0; n];
    for i in 0..n {
        x[i] = if i == 0 {
            (widths[i] / 2.0 + 55.0).max(lead)
        } else {
            let frames =
                f64::from(u8::from(group_end[i - 1]) + u8::from(group_start[i])) * GROUP_PAD;
            x[i - 1]
                + widths[i - 1] / 2.0
                + widths[i] / 2.0
                + BOX_GAP
                + max_depth[i - 1] as f64 * 5.0
                + frames
        };
        for &(left, gap) in &constraints[i] {
            x[i] = x[i].max(x[left] + gap);
        }
    }
    let mut scene = Scene::new(limits, m.presentation);
    let mut top = 28.0;
    if let Some(title) = title {
        scene.with_owner(Owner::Title, |scene| {
            text::draw_title(scene, m, title, 28.0, top)
        })?;
        top += text::dimensions(m, title)?.1 + 20.0;
    }
    // Group frames start here and run down to the bottom of the lifelines.
    let frame_top = top;
    if !s.groups.is_empty() {
        let mut title_h = 0.0_f64;
        for g in &s.groups {
            title_h = title_h.max(text::dimensions(m, &g.title)?.1);
        }
        top += title_h + GROUP_TITLE_PAD;
    }
    // The header band above the first message. Participant boxes are drawn at their own size.
    let header_height = heights.iter().copied().fold(40.0, f64::max);
    let lifeline_top = top + header_height + 12.0;
    let mut y = lifeline_top + 24.0;
    let mut events: Vec<(&SequenceEvent, f64, f64)> = Vec::new();
    for e in &s.events {
        let h = match &e.kind {
            Event::Message {
                label,
                number,
                from,
                to,
                ..
            } => {
                let text_h = text::dimensions(&label_m, &message_label(label, *number))?.1;
                if from == to {
                    text_h + 28.0 + 18.0
                } else {
                    text_h + MESSAGE_ROW_GAP
                }
            }
            Event::Note { label, .. }
            | Event::SideNote { label, .. }
            | Event::SpanNote { label, .. } => text::dimensions(&label_m, label)?.1 + 28.0,
            Event::Ref { label, .. }
            | Event::Divider(label)
            | Event::FragmentStart { label, .. }
            | Event::Else(label) => text::dimensions(m, label)?.1 + 28.0,
            // A created header and the space below it before the next row.
            Event::Create(_) => header_height + 12.0,
            // `|||` is one plain row of space.
            Event::Spacer => 24.0,
            Event::Delay(label) if label.is_empty() => 40.0,
            Event::Delay(label) => text::dimensions(m, label)?.1 + 40.0,
            _ => 24.0,
        };
        // A parallel message shares the row of the message before it; the row is as tall as its
        // tallest message. Without a preceding message it is an ordinary row.
        let shared_row = match (&e.kind, events.last_mut()) {
            (Event::Message { parallel: true, .. }, Some(prev)) => {
                prev.2 = prev.2.max(h);
                Some((prev.1, prev.2))
            }
            _ => None,
        };
        match shared_row {
            Some((row_y, row_h)) => {
                events.push((e, row_y, row_h));
                y = row_y + row_h;
            }
            None => {
                events.push((e, y, h));
                y += h;
            }
        }
    }
    let bottom = y + 22.0;
    // Lifecycle rows: a created header starts at its `create` row, a destroyed lifeline ends at
    // its `destroy` row. Both are `None` for participants without lifecycle events.
    let mut create_y = vec![None; n];
    let mut destroy_y = vec![None; n];
    for (e, y, _) in &events {
        match &e.kind {
            Event::Create(id) => create_y[*id] = Some(*y),
            Event::Destroy(id) => destroy_y[*id] = Some(*y),
            _ => {}
        }
    }
    for (i, p) in s.participants.iter().enumerate() {
        let top = create_y[i].unwrap_or(top);
        let inset = match p.kind {
            ParticipantKind::Plain | ParticipantKind::Actor => 0.0,
            _ => GLYPH_INSET,
        };
        let (label_w, label_h) = label_sizes[i];
        // Non-actor boxes fit their label; the label is centred in the space right of the glyph.
        let box_w = label_w + BOX_PAD_X + inset;
        let box_h = label_h + BOX_PAD_Y;
        let b = Bounds {
            x: x[i] - widths[i] / 2.0,
            y: top,
            width: widths[i],
            height: header_height,
        };
        scene.with_owner(Owner::Node(i), |scene| {
            if p.actor {
                scene.push(Primitive::Ellipse {
                    bounds: Bounds {
                        x: x[i] - 8.0,
                        y: top + 2.0,
                        width: 16.0,
                        height: 16.0,
                    },
                    fill: m.presentation.background_color.clone(),
                })?;
                scene.line(vec![pt(x[i], top + 18.0), pt(x[i], top + 36.0)], false)?;
                scene.line(
                    vec![pt(x[i] - 13.0, top + 24.0), pt(x[i] + 13.0, top + 24.0)],
                    false,
                )?;
                scene.line(
                    vec![
                        pt(x[i] - 12.0, top + 50.0),
                        pt(x[i], top + 36.0),
                        pt(x[i] + 12.0, top + 50.0),
                    ],
                    false,
                )?;
                text::draw(scene, m, &p.label, b.x + 12.0, top + 55.0)?;
            } else {
                let box_bounds = Bounds {
                    x: x[i] - box_w / 2.0,
                    y: top,
                    width: box_w,
                    height: box_h,
                };
                scene.node(box_bounds, "participant")?;
                if inset > 0.0 {
                    let glyph_y = box_bounds.y + box_bounds.height / 2.0 - 7.0;
                    draw_glyph(
                        scene,
                        &m.presentation.background_color,
                        p.kind,
                        box_bounds.x + 8.0,
                        glyph_y,
                    )?;
                }
                // Centre the ink (ascent + descent, which is `label_h` less the 4-unit leading)
                // in the box. `text::draw` takes the top of the line box.
                let label_x = box_bounds.x + inset + (box_w - inset - label_w) / 2.0;
                let label_top = box_bounds.y + (box_h - (label_h - 4.0)) / 2.0;
                text::draw(scene, m, &p.label, label_x, label_top)?;
            }
            // A plain box ends its header; its lifeline starts at the box bottom. Actors keep
            // the shared header band.
            let head_h = if p.actor { header_height } else { box_h };
            let line_top = create_y[i]
                .map_or(if p.actor { lifeline_top } else { top + head_h }, |cy| {
                    cy + head_h
                });
            let line_bottom = destroy_y[i].unwrap_or(bottom);
            scene.line(vec![pt(x[i], line_top), pt(x[i], line_bottom)], true)?;
            if let Some(dy) = destroy_y[i] {
                let cx = x[i];
                scene.line(vec![pt(cx - 6.0, dy - 6.0), pt(cx + 6.0, dy + 6.0)], false)?;
                scene.line(vec![pt(cx + 6.0, dy - 6.0), pt(cx - 6.0, dy + 6.0)], false)?;
            }
            Ok(())
        })?;
    }
    // Paint all activation intervals before messages so boxes never cover arrowheads.
    let mut active: Vec<Vec<f64>> = vec![Vec::new(); n];
    let mut intervals = Vec::new();
    for (e, y, _) in &events {
        match &e.kind {
            Event::Activate(id) => active[*id].push(*y),
            Event::Deactivate(id) => {
                let level = active[*id].len() - 1;
                let start = active[*id].pop().expect("validated activation");
                intervals.push((*id, level, start, *y + 8.0));
            }
            _ => {}
        }
    }
    for (id, stack) in active.iter().enumerate() {
        for (level, start) in stack.iter().enumerate() {
            intervals.push((id, level, *start, destroy_y[id].unwrap_or(bottom)));
        }
    }
    intervals.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)));
    for (id, level, start, end) in intervals {
        scene.with_owner(Owner::Node(id), |scene| {
            scene.rect(
                Bounds {
                    x: x[id] - 5.0 + level as f64 * 5.0,
                    y: start,
                    width: 10.0,
                    height: end - start,
                },
                &scene.presentation().activation_fill.clone(),
                "activation",
            )
        })?;
    }
    let mut depths = vec![0usize; n];
    let left = 25.0;
    let right = (x[n - 1] + widths[n - 1] / 2.0 + 30.0 + max_depth[n - 1] as f64 * 5.0)
        .max(x[n - 1] + reach);
    let mut fragments = Vec::new();
    let endpoint = |id: usize, side: f64, depths: &[usize]| {
        if depths[id] == 0 {
            x[id]
        } else {
            x[id] + (depths[id] - 1) as f64 * 5.0 + side * 5.0
        }
    };
    for (idx, (e, y, h)) in events.into_iter().enumerate() {
        let owner = Owner::Group(idx);
        match &e.kind {
            Event::Message {
                from,
                to,
                dashed,
                label,
                number,
                ..
            } => {
                let label = message_label(label, *number);
                let yy = y + h - 8.0 - if from == to { 18.0 } else { 0.0 };
                let edge = Owner::Edge(idx);
                if from == to {
                    let width = text::dimensions(&label_m, &label)?.0.max(30.0) + 22.0;
                    let xx = endpoint(*from, 1.0, &depths);
                    let a = pt(xx, yy);
                    let b = pt(xx + width, yy);
                    let c = pt(b.x, yy + 15.0);
                    let d = pt(xx, yy + 15.0);
                    scene.with_owner(edge, |scene| {
                        scene.line(vec![a, b, c, d], *dashed)?;
                        head(scene, c, d, false)
                    })?;
                    scene.with_owner(Owner::EdgeLabel(idx), |scene| {
                        text::draw(scene, &label_m, &label, xx + 10.0, y)
                    })?;
                } else {
                    let side = if from < to { 1.0 } else { -1.0 };
                    scene.with_owner(edge, |scene| {
                        arrow(
                            scene,
                            pt(endpoint(*from, side, &depths), yy),
                            pt(endpoint(*to, -side, &depths), yy),
                            *dashed,
                        )
                    })?;
                    // The last line's baseline sits `LABEL_ARROW_GAP` above the arrow.
                    let label_top = yy - LABEL_ARROW_GAP - text::last_baseline(&label_m, &label)?;
                    scene.with_owner(Owner::EdgeLabel(idx), |scene| {
                        text::draw(
                            scene,
                            &label_m,
                            &label,
                            x[*from].min(x[*to]) + 12.0,
                            label_top,
                        )
                    })?;
                }
            }
            Event::Activate(id) => depths[*id] += 1,
            Event::Deactivate(id) => depths[*id] -= 1,
            Event::Create(_) | Event::Destroy(_) => {}
            Event::Note { over, label } => {
                let (w, hh) = text::dimensions(&label_m, label)?;
                let xx = x[*over] - (w + 24.0) / 2.0;
                scene.with_owner(Owner::Note(idx), |scene| {
                    scene.rect(
                        Bounds {
                            x: xx,
                            y,
                            width: w + 24.0,
                            height: hh + 16.0,
                        },
                        &scene.presentation().note_fill.clone(),
                        "note",
                    )?;
                    text::draw(scene, &label_m, label, xx + 12.0, y + 8.0)
                })?;
            }
            Event::FragmentStart { kind, label } => {
                fragments.push((y, fragments.len(), idx));
                scene.with_owner(owner, |scene| {
                    text::draw(scene, m, &format!("{kind} [{label}]"), left + 10.0, y + 3.0)
                })?;
            }
            Event::Else(label) => {
                scene.with_owner(owner, |scene| {
                    scene.line(vec![pt(left, y), pt(right, y)], true)?;
                    if !label.is_empty() {
                        text::draw(scene, m, &format!("[{label}]"), left + 10.0, y + 4.0)?;
                    }
                    Ok(())
                })?;
            }
            Event::SideNote { over, right, label } => {
                let (w, hh) = text::dimensions(&label_m, label)?;
                let xx = if *right {
                    x[*over] + 10.0
                } else {
                    x[*over] - 10.0 - (w + 24.0)
                };
                scene.with_owner(Owner::Note(idx), |scene| {
                    scene.rect(
                        Bounds {
                            x: xx,
                            y,
                            width: w + 24.0,
                            height: hh + 16.0,
                        },
                        &scene.presentation().note_fill.clone(),
                        "note",
                    )?;
                    text::draw(scene, &label_m, label, xx + 12.0, y + 8.0)
                })?;
            }
            Event::SpanNote { first, last, label } => {
                let (_, hh) = text::dimensions(&label_m, label)?;
                let lo = x[*first].min(x[*last]);
                let hi = x[*first].max(x[*last]);
                scene.with_owner(Owner::Note(idx), |scene| {
                    scene.rect(
                        Bounds {
                            x: lo - 12.0,
                            y,
                            width: hi - lo + 24.0,
                            height: hh + 16.0,
                        },
                        &scene.presentation().note_fill.clone(),
                        "note",
                    )?;
                    text::draw(scene, &label_m, label, lo, y + 8.0)
                })?;
            }
            Event::Divider(label) => {
                let mid = y + h / 2.0;
                scene.with_owner(owner, |scene| {
                    scene.line(vec![pt(left, mid), pt(right, mid)], false)?;
                    if !label.is_empty() {
                        let (w, hh) = text::dimensions(m, label)?;
                        let bx = (left + right) / 2.0 - (w + 24.0) / 2.0;
                        scene.rect(
                            Bounds {
                                x: bx,
                                y: mid - (hh + 8.0) / 2.0,
                                width: w + 24.0,
                                height: hh + 8.0,
                            },
                            &m.presentation.background_color,
                            "divider",
                        )?;
                        text::draw(scene, m, label, bx + 12.0, mid - (hh + 8.0) / 2.0 + 4.0)?;
                    }
                    Ok(())
                })?;
            }
            Event::Delay(label) => {
                if !label.is_empty() {
                    let (w, hh) = text::dimensions(m, label)?;
                    let cx = (x[0] + x[n - 1]) / 2.0;
                    scene.with_owner(owner, |scene| {
                        text::draw(scene, m, label, cx - w / 2.0, y + (h - hh) / 2.0)
                    })?;
                }
            }
            // Drawn as empty space; the row height above reserves it.
            Event::Spacer => {}
            Event::Ref { first, last, label } => {
                let (w, hh) = text::dimensions(m, label)?;
                let lo = x[*first].min(x[*last]);
                let hi = x[*first].max(x[*last]);
                let width = (hi - lo + 24.0).max(w + 36.0);
                let bx = (lo + hi) / 2.0 - width / 2.0;
                let (tag_w, _) = text::dimensions(m, "ref")?;
                scene.with_owner(owner, |scene| {
                    scene.rect(
                        Bounds {
                            x: bx,
                            y,
                            width,
                            height: hh + 16.0,
                        },
                        &scene.presentation().frame_fill.clone(),
                        "ref",
                    )?;
                    text::draw(scene, m, "ref", bx + 8.0, y + 8.0)?;
                    text::draw(scene, m, label, bx + 16.0 + tag_w, y + 8.0)
                })?;
            }
            Event::FragmentEnd => {
                let (start, depth, start_idx) = fragments.pop().expect("validated fragment");
                let inset = (depth as f64 * 4.0).min((right - left) / 4.0);
                scene.with_owner(Owner::Group(start_idx), |scene| {
                    scene.rect(
                        Bounds {
                            x: left + inset,
                            y: start,
                            width: right - left - inset * 2.0,
                            height: y - start + h,
                        },
                        "none",
                        "fragment",
                    )
                })?;
            }
        }
    }
    for (index, g) in s.groups.iter().enumerate() {
        let left = x[g.first] - widths[g.first] / 2.0 - GROUP_PAD;
        let right = x[g.last] + widths[g.last] / 2.0 + GROUP_PAD;
        scene.with_owner(Owner::ParticipantGroup(index), |scene| {
            scene.rect(
                Bounds {
                    x: left,
                    y: frame_top,
                    width: right - left,
                    height: bottom - frame_top,
                },
                "none",
                "participant-group",
            )?;
            if !g.title.is_empty() {
                let (title_w, _) = text::dimensions(m, &g.title)?;
                text::draw(
                    scene,
                    m,
                    &g.title,
                    (left + right) / 2.0 - title_w / 2.0,
                    frame_top + 4.0,
                )?;
            }
            Ok(())
        })?;
    }
    Ok(scene)
}
