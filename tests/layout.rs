use plantuml_rs::adapters::memory::DenyIncludes;
use plantuml_rs::*;
fn layout(s: &str) -> Result<Pipeline<LaidOut>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{s}\n@enduml"),
        )],
        Options::default(),
    )?
    .preprocess(&DenyIncludes)?
    .parse()?
    .validate()?
    .layout(&BundledFont)
}
#[test]
fn long_message_expands_participant_spacing() {
    let short = layout("A -> B: x").unwrap();
    let long = layout("A -> B: this is a very long message that needs more space").unwrap();
    assert!(long.scenes()[0].bounds().width > short.scenes()[0].bounds().width + 100.0);
}
#[test]
fn self_message_has_loop_and_arrowhead() {
    let p = layout("A -> A: self").unwrap();
    let scene = &p.scenes()[0];
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p,Primitive::Polyline{points,..}if points.len()==4))
    );
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p, Primitive::Polygon { .. }))
    );
}
#[test]
fn nested_fragments_and_activations_fit_bounds() {
    let p=layout("alt available\nloop retry\nA -> B: long\nactivate B\nB --> A: ok\ndeactivate B\nend\nelse no\nA -> A: retry\nend").unwrap();
    let scene = &p.scenes()[0];
    assert!(scene.bounds().height > 200.0);
    for primitive in scene.primitives() {
        let b = primitive.bounds();
        assert!(b.x >= 0.0 && b.y >= 0.0);
        assert!(b.x + b.width <= scene.bounds().width + 0.01);
        assert!(b.y + b.height <= scene.bounds().height + 0.01);
    }
    assert!(
        scene
            .primitives()
            .iter()
            .filter(|p| matches!(p,Primitive::Rect{role,..}if role=="fragment"))
            .count()
            == 2
    );
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p,Primitive::Rect{role,..}if role=="activation"))
    );
}
struct Bad;
impl TextMeasurer for Bad {
    fn measure(&self, _: &str, _: &TextStyle) -> Result<TextMetrics, Diagnostic> {
        Ok(TextMetrics {
            width: f64::NAN,
            ascent: 12.0,
            descent: 3.0,
        })
    }
}
#[test]
fn nonfinite_custom_metrics_are_rejected() {
    let p = Pipeline::new(
        vec![SourceDocument::new(
            "test",
            "@startuml\nA -> B: hi\n@enduml",
        )],
        Options::default(),
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap();
    assert_eq!(
        p.layout(&Bad).unwrap_err().code,
        DiagnosticCode::InvalidMetrics
    );
}
#[test]
fn actors_use_glyphs_and_nested_activations_have_distinct_lanes() {
    let p=layout("actor A\nparticipant B\nA -> B: call\nactivate B\nB -> B: nested\nactivate B\nB -> B: deeper\ndeactivate B\ndeactivate B").unwrap();
    let scene = &p.scenes()[0];
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p, Primitive::Ellipse { .. }))
    );
    let active: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| {
            if let Primitive::Rect { bounds, role, .. } = p {
                (role == "activation").then_some(*bounds)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(active.len(), 2);
    assert_ne!(active[0].x, active[1].x);
    let first_message = scene
        .primitives()
        .iter()
        .position(|p| matches!(p,Primitive::Text{text,..}if text=="call"))
        .unwrap();
    assert!(
        scene.primitives()[..first_message]
            .iter()
            .any(|p| matches!(p,Primitive::Rect{role,..}if role=="activation"))
    );
}
#[test]
fn consecutive_self_loops_leave_room_for_next_labels() {
    let p = layout("A -> A: first\nA -> A: second").unwrap();
    let scene = &p.scenes()[0];
    let loops: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| {
            if let Primitive::Polyline { points, .. } = p {
                (points.len() == 4).then_some(points)
            } else {
                None
            }
        })
        .collect();
    let next = scene
        .primitives()
        .iter()
        .find_map(|p| {
            if let Primitive::Text { text, .. } = p {
                (text == "second").then_some(p.bounds())
            } else {
                None
            }
        })
        .unwrap();
    assert!(loops[0].iter().map(|p| p.y).fold(0.0, f64::max) < next.y);
}
#[test]
fn nested_activation_offsets_are_reserved_beside_self_messages() {
    let mut source = String::from("participant A\nparticipant B\n");
    for _ in 0..12 {
        source.push_str("activate A\n");
    }
    source.push_str("A -> A: This is a long self message with enough width to control spacing");
    let p = layout(&source).unwrap();
    let scene = &p.scenes()[0];
    let b = scene
        .primitives()
        .iter()
        .filter_map(|p| {
            if let Primitive::Rect { bounds, role, .. } = p {
                (role == "participant").then_some(*bounds)
            } else {
                None
            }
        })
        .nth(1)
        .unwrap();
    let b_x = b.x + b.width / 2.0;
    let max_x = scene
        .primitives()
        .iter()
        .filter_map(|p| {
            if let Primitive::Polyline { points, .. } = p {
                (points.len() == 4).then_some(points.iter().map(|p| p.x).fold(0.0, f64::max))
            } else {
                None
            }
        })
        .fold(0.0, f64::max);
    assert!(max_x + 8.0 < b_x);
}
#[test]
fn fragment_frame_contains_nested_messages() {
    let p = layout("opt outer\npar inner\nA -> B: one\nelse other\nB -> A: two\nend\nend").unwrap();
    let scene = &p.scenes()[0];
    let frames: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "fragment" => Some(*bounds),
            _ => None,
        })
        .collect();
    // Frames are painted at their end, so the inner `par` frame comes first.
    assert_eq!(frames.len(), 2);
    let (inner, outer) = (frames[0], frames[1]);
    assert!(outer.x <= inner.x && inner.x + inner.width <= outer.x + outer.width);
    assert!(outer.y <= inner.y && inner.y + inner.height <= outer.y + outer.height);
    let inside = |p: &Point| {
        p.x >= inner.x
            && p.x <= inner.x + inner.width
            && p.y >= inner.y
            && p.y <= inner.y + inner.height
    };
    let messages: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polyline {
                points,
                dashed: false,
            } if points.len() == 2 => Some(points),
            _ => None,
        })
        .collect();
    assert_eq!(messages.len(), 2, "both messages are solid two-point lines");
    for points in messages {
        assert!(
            points.iter().all(inside),
            "message outside par frame: {points:?}"
        );
    }
}
#[test]
fn empty_else_label_draws_no_bracket_text() {
    let p = layout("par a\nA -> B: x\nelse\nB -> A: y\nend").unwrap();
    let texts: Vec<_> = p.scenes()[0]
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"par [a]"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.contains("[]")), "{texts:?}");
}
