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
fn role_rects(scene: &Scene, role: &str) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect {
                bounds, role: r, ..
            } if r == role => Some(*bounds),
            Primitive::Package { bounds, .. } if role == "package" => Some(*bounds),
            _ => None,
        })
        .collect()
}
fn participant_centers(scene: &Scene) -> Vec<f64> {
    role_rects(scene, "participant")
        .iter()
        .map(|b| b.x + b.width / 2.0)
        .collect()
}
#[test]
fn left_note_box_ends_before_its_lifeline() {
    let p = layout("A -> B: hi\nnote left of B : side note text").unwrap();
    let scene = &p.scenes()[0];
    let lifeline = participant_centers(scene)[1];
    let note = role_rects(scene, "note")[0];
    assert!(note.x + note.width <= lifeline - 4.0);
    assert!(note.x >= 0.0);
}
#[test]
fn right_note_starts_after_lifeline() {
    let p = layout("A -> B: hi\nnote right of A : side note text").unwrap();
    let scene = &p.scenes()[0];
    let lifeline = participant_centers(scene)[0];
    let note = role_rects(scene, "note")[0];
    assert!(note.x >= lifeline + 4.0);
    assert!(note.x + note.width <= scene.bounds().width);
}
#[test]
fn left_note_on_first_participant_fits_bounds() {
    let p = layout("A -> B: hi\nnote left of A : a much longer side note text").unwrap();
    let scene = &p.scenes()[0];
    let note = role_rects(scene, "note")[0];
    assert!(note.x >= 0.0);
    assert!(note.x + note.width <= participant_centers(scene)[0] - 4.0);
}
#[test]
fn span_note_covers_both_lifelines() {
    let p =
        layout("participant A\nparticipant B\nparticipant C\nnote over A, C : spanning").unwrap();
    let scene = &p.scenes()[0];
    let centers = participant_centers(scene);
    let note = role_rects(scene, "note")[0];
    assert!(note.x <= centers[0]);
    assert!(note.x + note.width >= centers[2]);
}

#[test]
fn database_glyph_inside_header_box() {
    let p = layout("database DB\nA -> DB: q").unwrap();
    let scene = &p.scenes()[0];
    let header = scene
        .primitives()
        .iter()
        .find_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "participant" => Some(*bounds),
            _ => None,
        })
        .expect("participant header");
    let inside = scene.primitives().iter().any(|p| match p {
        Primitive::Ellipse { bounds, .. } => {
            bounds.x >= header.x
                && bounds.y >= header.y
                && bounds.x + bounds.width <= header.x + header.width
                && bounds.y + bounds.height <= header.y + header.height
        }
        _ => false,
    });
    assert!(inside, "database glyph must sit inside its header box");
}

fn header_centers(scene: &Scene) -> Vec<f64> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "participant" => {
                Some(bounds.x + bounds.width / 2.0)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn divider_line_spans_all_lifelines() {
    let p = layout("participant A\nparticipant B\nparticipant C\n== Phase ==\nA -> B: x").unwrap();
    let scene = &p.scenes()[0];
    let centers = header_centers(scene);
    assert_eq!(centers.len(), 3);
    let (lo, hi) = (
        centers.iter().copied().fold(f64::INFINITY, f64::min),
        centers.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    );
    let covers = scene.primitives().iter().any(|p| match p {
        Primitive::Polyline { points, .. } => {
            points.len() == 2
                && points[0].y == points[1].y
                && points[0].x.min(points[1].x) <= lo
                && points[0].x.max(points[1].x) >= hi
        }
        _ => false,
    });
    assert!(covers, "divider line must reach every lifeline");
}

#[test]
fn delay_adds_vertical_gap_with_text() {
    let with = layout("A -> B: one\n...wait...\nA -> B: two").unwrap();
    let without = layout("A -> B: one\nA -> B: two").unwrap();
    assert!(with.scenes()[0].bounds().height >= without.scenes()[0].bounds().height + 40.0);
    let y_of = |scene: &Scene, label: &str| {
        scene
            .primitives()
            .iter()
            .find_map(|p| match p {
                Primitive::Text { position, text, .. } if text == label => Some(position.y),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing text {label}"))
    };
    let scene = &with.scenes()[0];
    let (one, wait, two) = (y_of(scene, "one"), y_of(scene, "wait"), y_of(scene, "two"));
    assert!(one < wait && wait < two, "{one} {wait} {two}");
}

#[test]
fn ref_box_covers_only_named_participants() {
    let p = layout("participant A\nparticipant B\nparticipant C\nref over A, B : r").unwrap();
    let scene = &p.scenes()[0];
    let centers = header_centers(scene);
    let boxes: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "ref" => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(boxes.len(), 1);
    let b = boxes[0];
    assert!(b.x <= centers[0] && centers[1] <= b.x + b.width);
    assert!(!(b.x <= centers[2] && centers[2] <= b.x + b.width));
}

#[test]
fn stereotype_caption_inside_header_above_name() {
    let p = layout("class Service <<service>>").unwrap();
    let prims = p.scenes()[0].primitives();
    let node = prims
        .iter()
        .find_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "class" => Some(*bounds),
            _ => None,
        })
        .expect("class node rectangle");
    let text_at = |t: &str| {
        prims.iter().find_map(|p| match p {
            Primitive::Text {
                position,
                text,
                metrics,
                ..
            } if text == t => Some((*position, metrics.width)),
            _ => None,
        })
    };
    let (caption, caption_width) = text_at("«service»").expect("stereotype caption");
    let (name, _) = text_at("Service").expect("class name");
    assert!(
        caption.y > node.y && caption.y < name.y,
        "caption above name, inside header"
    );
    assert!(name.y < node.y + node.height);
    let center = node.x + node.width / 2.0;
    assert!(
        (caption.x + caption_width / 2.0 - center).abs() < 0.5,
        "caption centered"
    );
}

fn polylines(scene: &Scene) -> Vec<(Vec<Point>, bool)> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polyline { points, dashed } => Some((points.clone(), *dashed)),
            _ => None,
        })
        .collect()
}

#[test]
fn created_header_top_is_creation_event_y() {
    let p = layout("participant A\nA -> A: one\ncreate C\nA -> C: two").unwrap();
    let scene = &p.scenes()[0];
    let headers = role_rects(scene, "participant");
    assert_eq!(headers.len(), 2);
    let (a, c) = (headers[0], headers[1]);
    assert!(
        c.y > a.y + a.height + 20.0,
        "created header must sit below the top row"
    );
    let cx = c.x + c.width / 2.0;
    let lifeline = polylines(scene)
        .into_iter()
        .find(|(pts, dashed)| *dashed && pts.len() == 2 && (pts[0].x - cx).abs() < 1e-9)
        .expect("created participant has a lifeline");
    let start = lifeline.0.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    assert!(
        (start - (c.y + c.height)).abs() < 1e-9,
        "lifeline starts below the created header"
    );
}

#[test]
fn destroyed_lifeline_ends_at_destroy_event() {
    let p = layout("participant A\nparticipant B\nA -> B: one\ndestroy B\nA -> A: after").unwrap();
    let scene = &p.scenes()[0];
    let centers = participant_centers(scene);
    let (cb, ca) = (centers[1], centers[0]);
    let end_of = |cx: f64| {
        polylines(scene)
            .into_iter()
            .find(|(pts, dashed)| *dashed && pts.len() == 2 && (pts[0].x - cx).abs() < 1e-9)
            .map(|(pts, _)| pts.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max))
            .expect("lifeline")
    };
    let end_b = end_of(cb);
    let end_a = end_of(ca);
    assert!(
        end_b + 20.0 < end_a,
        "destroyed lifeline must stop before the bottom"
    );
    let has_mark = polylines(scene).into_iter().any(|(pts, dashed)| {
        !dashed
            && pts.len() == 2
            && ((pts[0].x + pts[1].x) / 2.0 - cb).abs() < 1e-9
            && pts.iter().any(|p| (p.y - end_b).abs() < 8.0)
    });
    assert!(
        has_mark,
        "destroy draws an X mark at the end of the lifeline"
    );
}

#[test]
fn packaged_class_inside_package_frame_with_padding() {
    let p = layout("package A {\nclass X\nclass Y\n}\nclass Z\nX --> Z").unwrap();
    let scene = &p.scenes()[0];
    let frames = role_rects(scene, "package");
    assert_eq!(frames.len(), 1);
    let frame = frames[0];
    let classes: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "class" => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(classes.len(), 3);
    for inner in &classes[..2] {
        assert!(inner.x - frame.x >= 8.0, "{inner:?} in {frame:?}");
        assert!(inner.y - frame.y >= 8.0, "{inner:?} in {frame:?}");
        assert!(frame.x + frame.width - (inner.x + inner.width) >= 8.0);
        assert!(frame.y + frame.height - (inner.y + inner.height) >= 8.0);
    }
    let outside = classes[2];
    let disjoint = outside.x + outside.width <= frame.x
        || frame.x + frame.width <= outside.x
        || outside.y + outside.height <= frame.y
        || frame.y + frame.height <= outside.y;
    assert!(disjoint, "{outside:?} overlaps {frame:?}");
}

#[test]
fn sibling_packages_are_disjoint() {
    let p = layout("package A {\nclass X\n}\npackage B {\nclass Y\n}\nX --> Y").unwrap();
    let frames = role_rects(&p.scenes()[0], "package");
    assert_eq!(frames.len(), 2);
    let (a, b) = (frames[0], frames[1]);
    assert!(
        a.x + a.width <= b.x || b.x + b.width <= a.x,
        "sibling frames overlap horizontally: {a:?} {b:?}"
    );
}

#[test]
fn usecase_inside_system_boundary_frame() {
    let p = layout(
        "rectangle Shop {\nusecase Buy\nusecase Pay\n}\nactor Customer\nCustomer --> Buy\nBuy ..> Pay",
    )
    .unwrap();
    let scene = &p.scenes()[0];
    let frames = role_rects(scene, "system-boundary");
    assert_eq!(frames.len(), 1);
    let frame = frames[0];
    // Use-case ellipses are at least 40 units tall; actor figures are 16 units tall.
    let cases: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Ellipse { bounds, .. } if bounds.height >= 40.0 => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(cases.len(), 2);
    for inner in &cases {
        assert!(inner.x - frame.x >= 8.0, "{inner:?} in {frame:?}");
        assert!(inner.y - frame.y >= 8.0, "{inner:?} in {frame:?}");
        assert!(frame.x + frame.width - (inner.x + inner.width) >= 8.0);
        assert!(frame.y + frame.height - (inner.y + inner.height) >= 8.0);
    }
}

#[test]
fn component_inside_package_frame() {
    let p =
        layout("package Core {\n[Parser]\n[Lexer]\n}\n[Printer]\n[Parser] --> [Printer]").unwrap();
    let scene = &p.scenes()[0];
    let frames = role_rects(scene, "package");
    assert_eq!(frames.len(), 1);
    let frame = frames[0];
    let components = role_rects(scene, "component");
    assert_eq!(components.len(), 3);
    for inner in &components[..2] {
        assert!(inner.x - frame.x >= 8.0, "{inner:?} in {frame:?}");
        assert!(inner.y - frame.y >= 8.0, "{inner:?} in {frame:?}");
        assert!(frame.x + frame.width - (inner.x + inner.width) >= 8.0);
        assert!(frame.y + frame.height - (inner.y + inner.height) >= 8.0);
    }
    let outside = components[2];
    let disjoint = outside.x + outside.width <= frame.x
        || frame.x + frame.width <= outside.x
        || outside.y + outside.height <= frame.y
        || frame.y + frame.height <= outside.y;
    assert!(disjoint, "{outside:?} overlaps {frame:?}");
}
