use plantuml_rs::adapters::memory::{DenyIncludes, MemoryResolver};
use plantuml_rs::*;
fn parse(text: &str) -> Result<Pipeline<Validated>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new(
            "flow",
            format!("@startuml\n{text}\n@enduml"),
        )],
        Options::default(),
    )?
    .preprocess(&DenyIncludes)?
    .parse()?
    .validate()
}
#[test]
fn linear_multiline_and_shared_presentation_flow() {
    let p = parse("skinparam defaultFontSize 20\nstart\n:first\nsecond;\n:next;\nstop").unwrap();
    let Diagram::Activity(a) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(a.nodes.len(), 4);
    assert_eq!(a.edges.len(), 3);
    assert!(matches!(&a.nodes[1].kind,ActivityNodeKind::Action(label)if label=="first\nsecond"));
    let p = p.layout(&BundledFont).unwrap();
    assert!(
        p.scenes()[0]
            .primitives()
            .iter()
            // Actions are PlantUML's 12 at the default 14, so the 20-unit base scales to 12/14 of it.
            .any(|p| matches!(p,Primitive::Text{style,..}if (style.size - 20.0 * 12.0 / 14.0).abs() < 1e-9))
    );
}
#[test]
fn branches_joins_and_loop_back_edges_preserve_control_flow() {
    let p=parse("start\nif (ready?) then (yes)\n:work;\nelse (no)\n:wait;\nendif\nwhile (retry?) is (again)\nif (valid?) then (valid)\n:save;\nendif\nendwhile (done)\nstop").unwrap();
    let Diagram::Activity(a) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(
        a.nodes
            .iter()
            .filter(|n| matches!(n.kind, ActivityNodeKind::Decision(_)))
            .count(),
        3
    );
    assert_eq!(a.edges.iter().filter(|e| e.back_edge).count(), 1);
    for label in ["yes", "no", "again", "done", "valid"] {
        assert!(a.edges.iter().any(|e| e.label == label), "{label}");
    }
    let svg=render_svg("@startuml\nstart\nif (ok?) then (yes)\n:accept;\nelse (no)\n:reject;\nendif\nstop\n@enduml",&Options::default()).unwrap();
    let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    assert!(doc.descendants().any(|n| n.has_tag_name("polygon")));
    assert!(
        doc.descendants()
            .any(|n| n.has_tag_name("rect") && n.attribute("rx").is_some())
    );
}
#[test]
fn terminal_branches_do_not_create_unreachable_merges() {
    assert!(parse("start\nif (ok) then (yes)\nstop\nelse (no)\nstop\nendif").is_ok());
    assert!(parse("start\nstop\n:unreachable;").is_err());
}
#[test]
fn malformed_incomplete_and_unsupported_flows_fail() {
    for text in [
        "start\n:unfinished;",
        "start\nif (x) then (yes)\n:work;\nstop",
        "start\nelse (no)\nstop",
        "start\nendwhile (done)\nstop",
        "start\nfork\n:work;\nstop",
        "start\n|lane|\nstop",
        "start\n:unclosed",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}
#[test]
fn activity_errors_keep_include_provenance_and_model_budget() {
    let r = MemoryResolver::new([
        ("a", "!include b"),
        ("b", "start\nif (x) then (yes)\n:work;\nstop"),
    ]);
    let err = Pipeline::new(
        vec![SourceDocument::new(
            "root",
            "@startuml\n!include a\n@enduml",
        )],
        Options::default(),
    )
    .unwrap()
    .preprocess(&r)
    .unwrap()
    .parse()
    .unwrap_err();
    assert_eq!(err.span.unwrap().source, "b");
    assert_eq!(err.context.len(), 2);
    let mut o = Options::default();
    o.limits.elements = 2;
    let err = render_svg("@startuml\nstart\n:work;\nunknown later\n@enduml", &o).unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}
#[test]
fn activity_nesting_is_bounded_and_all_shapes_fit() {
    let mut source = String::from("start\n");
    for _ in 0..129 {
        source.push_str("if (x) then (yes)\n");
    }
    source.push_str(":work;\n");
    for _ in 0..129 {
        source.push_str("endif\n");
    }
    source.push_str("stop");
    assert_eq!(
        parse(&source).unwrap_err().code,
        DiagnosticCode::ResourceLimit
    );
    let p = parse("start\nwhile (more?) is (yes)\n:read;\nendwhile (no)\nstop")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    for p in scene.primitives() {
        let b = p.bounds();
        assert!(
            b.x >= 0.0
                && b.y >= 0.0
                && b.x + b.width <= scene.bounds().width
                && b.y + b.height <= scene.bounds().height
        );
    }
}
#[test]
fn loop_back_routes_do_not_cross_terminal_shapes() {
    let p = parse("start\nwhile (more?) is (yes)\n:read;\nendwhile (no)\nstop")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let stop = scene
        .primitives()
        .iter()
        .find_map(|p| {
            if let Primitive::Ellipse { bounds, .. } = p {
                (bounds.width == 24.0).then_some(*bounds)
            } else {
                None
            }
        })
        .unwrap();
    for p in scene.primitives() {
        if let Primitive::Polyline { points, .. } = p {
            for pair in points.windows(2) {
                let a = pair[0];
                let b = pair[1];
                if (a.y - b.y).abs() < 0.01 && a.y > stop.y && a.y < stop.y + stop.height {
                    assert!(
                        a.x.max(b.x) <= stop.x || a.x.min(b.x) >= stop.x + stop.width,
                        "route crosses stop"
                    );
                }
            }
        }
    }
}
#[test]
fn long_decision_text_is_inside_its_diamond() {
    let p=parse("start\nif (A very long condition that must remain inside the decision) then (yes)\n:work;\nendif\nstop").unwrap().layout(&BundledFont).unwrap();
    let scene = &p.scenes()[0];
    let label = scene
        .primitives()
        .iter()
        .find(|p| matches!(p,Primitive::Text{text,..}if text.starts_with("A very long condition")))
        .unwrap()
        .bounds();
    let (cx, cy) = (label.x + label.width / 2.0, label.y + label.height / 2.0);
    let diamond = scene
        .primitives()
        .iter()
        .find_map(|p| match p {
            Primitive::Polygon { points, .. } => {
                let b = bbox(points);
                let around = b.x <= cx && cx <= b.x + b.width && b.y <= cy && cy <= b.y + b.height;
                around.then(|| points.clone())
            }
            _ => None,
        })
        .unwrap();
    for (x, y) in label_corners(label) {
        assert!(
            inside_convex(&diamond, Point { x, y }),
            "text crosses diamond outline"
        );
    }
}
#[test]
fn omitted_else_bypasses_all_actions_in_the_then_branch() {
    let p = parse("start\nif (condition) then (yes)\n:A;\n:B;\n:C;\nendif\nstop")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let actions: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| {
            if let Primitive::RoundedRect { bounds, .. } = p {
                Some(*bounds)
            } else {
                None
            }
        })
        .collect();
    for p in scene.primitives() {
        if let Primitive::Polyline { points, .. } = p {
            for pair in points.windows(2) {
                let a = pair[0];
                let b = pair[1];
                for bounds in &actions {
                    if (a.x - b.x).abs() < 0.01 && a.x > bounds.x && a.x < bounds.x + bounds.width {
                        assert!(
                            a.y.max(b.y) <= bounds.y || a.y.min(b.y) >= bounds.y + bounds.height,
                            "bypass crosses action"
                        );
                    }
                }
            }
        }
    }
}
#[test]
fn empty_if_branches_have_distinct_visible_routes() {
    let p = parse("start\nif (c) then (yes)\nelse (no)\nendif\nstop")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let yes = scene
        .primitives()
        .iter()
        .find(|p| matches!(p,Primitive::Text{text,..}if text=="yes"))
        .unwrap()
        .bounds();
    let no = scene
        .primitives()
        .iter()
        .find(|p| matches!(p,Primitive::Text{text,..}if text=="no"))
        .unwrap()
        .bounds();
    assert!(
        yes.x + yes.width < no.x
            || no.x + no.width < yes.x
            || yes.y + yes.height < no.y
            || no.y + no.height < yes.y
    );
}
#[test]
fn absent_exit_labels_are_not_invented() {
    for source in [
        "start\nif (ready) then (yes)\n:work;\nendif\nstop",
        "start\nwhile (ready) is (yes)\n:work;\nendwhile\nstop",
    ] {
        let p = parse(source).unwrap();
        let Diagram::Activity(a) = &p.diagrams()[0].model else {
            panic!("family")
        };
        assert!(!a.edges.iter().any(|e| e.label == "no"));
    }
}
#[test]
fn multiline_actions_preserve_blank_lines() {
    let p = parse("start\n:first\n\nthird;\nstop").unwrap();
    let Diagram::Activity(a) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert!(
        a.nodes
            .iter()
            .any(|n| matches!(&n.kind,ActivityNodeKind::Action(label)if label=="first\n\nthird"))
    );
}
#[test]
fn action_text_with_legacy_marker_stays_literal() {
    let p = render_svg(
        "@startuml\nstart\n:compute (*x) --> (*);\nstop\n@enduml",
        &Options::default(),
    );
    assert!(p.is_ok(), "{:?}", p.err());
}
#[test]
fn colon_text_without_usecase_marker_stays_activity() {
    let err = parse("start\n:Customer:\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::Syntax);
    assert!(err.message.contains("unterminated :action;"), "{err}");
}
fn activity_of(p: &Pipeline<Validated>) -> &Activity {
    let Diagram::Activity(a) = &p.diagrams()[0].model else {
        panic!("family")
    };
    a
}
#[test]
fn empty_branch_label_if_parses() {
    let p = parse("start\nif (c) then\n:A;\nendif\nstop").unwrap();
    let a = activity_of(&p);
    assert!(a.edges.iter().any(|e| e.label.is_empty()
        && matches!(&a.nodes[e.to].kind, ActivityNodeKind::Action(l) if l == "A")));
}
#[test]
fn elseif_chain_has_one_merge_and_branch_labels() {
    let p = parse(
        "start\nif (a?) then (yes)\n:A;\nelseif (b?) then (second)\n:B;\nelseif (c?) then (third)\n:C;\nelse (none)\n:D;\nendif\nstop",
    )
    .unwrap();
    let a = activity_of(&p);
    let merges = a
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, ActivityNodeKind::Merge))
        .count();
    assert_eq!(merges, 1);
    let decision = |text: &str| {
        a.nodes
            .iter()
            .position(|n| matches!(&n.kind, ActivityNodeKind::Decision(l) if l == text))
            .unwrap()
    };
    let (da, db, dc) = (decision("a?"), decision("b?"), decision("c?"));
    let action = |text: &str| {
        a.nodes
            .iter()
            .position(|n| matches!(&n.kind, ActivityNodeKind::Action(l) if l == text))
            .unwrap()
    };
    let edge = |from: usize, label: &str| {
        a.edges
            .iter()
            .find(|e| e.from == from && e.label == label)
            .map(|e| e.to)
    };
    assert_eq!(edge(da, "yes"), Some(action("A")));
    assert_eq!(edge(da, ""), Some(db));
    assert_eq!(edge(db, "second"), Some(action("B")));
    assert_eq!(edge(db, ""), Some(dc));
    assert_eq!(edge(dc, "third"), Some(action("C")));
    assert_eq!(edge(dc, "none"), Some(action("D")));
}
#[test]
fn elseif_without_final_else_exits_through_last_decision() {
    let p = parse("start\nif (a?) then (yes)\n:A;\nelseif (b?) then (second)\n:B;\nendif\nstop")
        .unwrap();
    let a = activity_of(&p);
    let db = a
        .nodes
        .iter()
        .position(|n| matches!(&n.kind, ActivityNodeKind::Decision(l) if l == "b?"))
        .unwrap();
    assert!(a.edges.iter().any(|e| e.from == db
        && e.label.is_empty()
        && matches!(a.nodes[e.to].kind, ActivityNodeKind::Merge)));
}
#[test]
fn detach_ends_path_without_stop_node() {
    let p = parse("start\nif (ok?) then (yes)\ndetach\nelse (no)\n:B;\nendif\nstop").unwrap();
    let a = activity_of(&p);
    assert!(!a.edges.iter().any(|e| e.label == "yes"));
    assert_eq!(
        a.nodes
            .iter()
            .filter(|n| matches!(n.kind, ActivityNodeKind::Stop))
            .count(),
        1
    );
}
#[test]
fn kill_and_end_draw_stop_nodes() {
    let p = parse("start\nif (c?) then (y)\nkill\nelse (n)\nend\nendif").unwrap();
    let a = activity_of(&p);
    assert_eq!(
        a.nodes
            .iter()
            .filter(|n| matches!(n.kind, ActivityNodeKind::Stop))
            .count(),
        2
    );
    let scene = p.layout(&BundledFont).unwrap();
    let stops = scene.scenes()[0]
        .primitives()
        .iter()
        .filter(|p| matches!(p, Primitive::Ellipse { bounds, .. } if bounds.width == 24.0))
        .count();
    assert_eq!(stops, 2);
}
#[test]
fn elseif_after_else_is_syntax() {
    let err =
        parse("start\nif (a) then (y)\n:A;\nelse (n)\n:B;\nelseif (c) then (z)\n:C;\nendif\nstop")
            .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}
#[test]
fn repeat_back_edge_targets_entry_node() {
    let p = parse("start\nrepeat\n:work;\nrepeat while (more?) is (yes)\nstop").unwrap();
    let a = activity_of(&p);
    let entry = a
        .edges
        .iter()
        .find(|e| e.back_edge)
        .map(|e| e.to)
        .expect("back edge");
    assert!(matches!(a.nodes[entry].kind, ActivityNodeKind::Merge));
    let back = a.edges.iter().find(|e| e.back_edge).unwrap();
    assert!(matches!(&a.nodes[back.from].kind, ActivityNodeKind::Decision(l) if l == "more?"));
    assert_eq!(back.label, "yes");
    assert!(
        a.edges
            .iter()
            .any(|e| !e.back_edge && e.to == entry && e.from == 0)
    );
    let exit = a
        .edges
        .iter()
        .find(|e| !e.back_edge && e.from == back.from)
        .expect("exit edge");
    assert_eq!(exit.label, "");
    assert!(matches!(a.nodes[exit.to].kind, ActivityNodeKind::Stop));
}
#[test]
fn unclosed_repeat_is_syntax() {
    let err = parse("start\nrepeat\n:work;\nstop").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}
#[test]
fn repeat_while_not_is_unsupported() {
    let err = parse("start\nrepeat\n:work;\nrepeat while (more?) not (no)\nstop").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}
#[test]
fn repeat_back_edge_avoids_nodes() {
    let p = parse(
        "start\nrepeat\nif (ok?) then (yes)\n:retry this long action;\nelse (no)\n:A;\nendif\nrepeat while (more?) is (again)\nstop",
    )
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    let scene = &p.scenes()[0];
    let boxes: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::RoundedRect { bounds, .. } => Some(*bounds),
            // Node diamonds are at least 16 wide; arrowheads are 9 wide and end on boundaries.
            Primitive::Polygon { points, .. }
                if matches!(points.len(), 4 | 6) && {
                    let xs = points.iter().map(|q| q.x);
                    xs.clone().fold(f64::NEG_INFINITY, f64::max) - xs.fold(f64::INFINITY, f64::min)
                        >= 16.0
                } =>
            {
                let xs = points.iter().map(|q| q.x);
                let ys = points.iter().map(|q| q.y);
                let x = xs.clone().fold(f64::INFINITY, f64::min);
                let y = ys.clone().fold(f64::INFINITY, f64::min);
                Some(Bounds {
                    x,
                    y,
                    width: xs.fold(f64::NEG_INFINITY, f64::max) - x,
                    height: ys.fold(f64::NEG_INFINITY, f64::max) - y,
                })
            }
            _ => None,
        })
        .collect();
    for p in scene.primitives() {
        if let Primitive::Polyline { points, .. } = p {
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                for r in &boxes {
                    let hit_x = a.x.min(b.x) < r.x + r.width - 0.5 && a.x.max(b.x) > r.x + 0.5;
                    let hit_y = a.y.min(b.y) < r.y + r.height - 0.5 && a.y.max(b.y) > r.y + 0.5;
                    assert!(!(hit_x && hit_y), "route {a:?}-{b:?} crosses box {r:?}");
                }
            }
        }
    }
}

fn activity_note_node(a: &Activity) -> (usize, &ActivityNodeKind) {
    a.nodes
        .iter()
        .enumerate()
        .find(|(_, n)| matches!(n.kind, ActivityNodeKind::Note { .. }))
        .map(|(i, n)| (i, &n.kind))
        .expect("note node")
}

#[test]
fn note_attaches_to_previous_action() {
    let p = parse("start\n:first;\nnote left: about first\n:second;\nstop").unwrap();
    let a = activity_of(&p);
    let (note, kind) = activity_note_node(a);
    let ActivityNodeKind::Note {
        side,
        text,
        attached_to,
    } = kind
    else {
        unreachable!()
    };
    assert!(matches!(side, NoteSide::Left));
    assert_eq!(text, "about first");
    assert!(matches!(&a.nodes[*attached_to].kind, ActivityNodeKind::Action(l) if l == "first"));
    // Notes stay outside control flow: no edge touches the note.
    assert!(a.edges.iter().all(|e| e.from != note && e.to != note));
}

#[test]
fn note_block_form_keeps_body_literal() {
    let p =
        parse("start\n:first;\nnote right\n:not an action;\nif (x) then\nend note\nstop").unwrap();
    let a = activity_of(&p);
    let (_, kind) = activity_note_node(a);
    assert!(matches!(
        kind,
        ActivityNodeKind::Note { side: NoteSide::Right, text, .. } if text == ":not an action;\nif (x) then"
    ));
}

#[test]
fn note_before_any_node_is_syntax() {
    let e = parse("start\nnote left: early\n:A;\nstop").unwrap_err();
    assert_eq!(e.code, DiagnosticCode::Syntax);
}

#[test]
fn unclosed_note_block_is_syntax() {
    let e = parse("start\n:A;\nnote left\nbody\nstop").unwrap_err();
    assert_eq!(e.code, DiagnosticCode::Syntax);
}

#[test]
fn unsupported_note_positions_stay_unsupported() {
    for line in ["note top: x", "note bottom: x", "floating note left: x"] {
        let e = parse(&format!("start\n:A;\n{line}\nstop")).unwrap_err();
        assert_eq!(e.code, DiagnosticCode::UnsupportedFeature, "{line}");
    }
}

#[test]
fn note_box_clear_of_nodes_and_routes() {
    let p = parse(
        "start\nrepeat\nif (ok?) then (yes)\n:retry this long action;\nnote right: keep this retry\nelse (no)\n:A;\nendif\nrepeat while (more?) is (again)\nstop",
    )
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    let scene = &p.scenes()[0];
    let mut notes = Vec::new();
    let mut boxes = Vec::new();
    for prim in scene.primitives() {
        match prim {
            Primitive::Rect { bounds, role, .. } if role == "note" => notes.push(*bounds),
            Primitive::RoundedRect { bounds, .. } | Primitive::Ellipse { bounds, .. } => {
                boxes.push(*bounds)
            }
            Primitive::Polygon { points, .. } if matches!(points.len(), 4 | 6) => {
                let xs = points.iter().map(|q| q.x);
                let ys = points.iter().map(|q| q.y);
                let x = xs.clone().fold(f64::INFINITY, f64::min);
                let y = ys.clone().fold(f64::INFINITY, f64::min);
                boxes.push(Bounds {
                    x,
                    y,
                    width: xs.fold(f64::NEG_INFINITY, f64::max) - x,
                    height: ys.fold(f64::NEG_INFINITY, f64::max) - y,
                });
            }
            _ => {}
        }
    }
    assert_eq!(notes.len(), 1);
    let note = notes[0];
    let overlaps = |r: &Bounds| {
        note.x < r.x + r.width - 0.5
            && note.x + note.width > r.x + 0.5
            && note.y < r.y + r.height - 0.5
            && note.y + note.height > r.y + 0.5
    };
    for r in &boxes {
        assert!(!overlaps(r), "note {note:?} overlaps node {r:?}");
    }
    for prim in scene.primitives() {
        if let Primitive::Polyline {
            points,
            dashed: false,
        } = prim
        {
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let hit_x = a.x.min(b.x) < note.x + note.width - 0.5 && a.x.max(b.x) > note.x + 0.5;
                let hit_y =
                    a.y.min(b.y) < note.y + note.height - 0.5 && a.y.max(b.y) > note.y + 0.5;
                assert!(!(hit_x && hit_y), "route {a:?}-{b:?} crosses note {note:?}");
            }
        }
    }
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p, Primitive::Polyline { dashed: true, .. })),
        "dashed connector"
    );
}

#[test]
fn second_note_on_same_side_is_unsupported() {
    let e = parse("start\n:A;\nnote left: one\nnote left: two\nstop").unwrap_err();
    assert_eq!(e.code, DiagnosticCode::UnsupportedFeature);
}
#[test]
fn fork_creates_one_edge_per_branch_and_one_join() {
    let p = parse("start\nfork\n:a;\nfork again\n:b;\nfork again\n:c;\nend fork\nstop").unwrap();
    let a = activity_of(&p);
    let fork = a
        .nodes
        .iter()
        .position(|n| matches!(n.kind, ActivityNodeKind::Fork))
        .unwrap();
    let join = a
        .nodes
        .iter()
        .position(|n| matches!(n.kind, ActivityNodeKind::Join))
        .unwrap();
    assert_eq!(a.edges.iter().filter(|e| e.from == fork).count(), 3);
    assert_eq!(a.edges.iter().filter(|e| e.to == join).count(), 3);
    for e in a.edges.iter().filter(|e| e.from == fork) {
        assert!(matches!(a.nodes[e.to].kind, ActivityNodeKind::Action(_)));
    }
}
#[test]
fn single_branch_fork_is_syntax() {
    let err = parse("start\nfork\n:a;\nend fork\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::Syntax);
}
#[test]
fn fork_branch_ending_in_stop_is_syntax() {
    for text in [
        "start\nfork\nstop\nfork again\n:b;\nend fork\nstop",
        "start\nfork\n:a;\nfork again\n:b;\nstop\nend fork\nstop",
        "start\nfork\n:a;\nfork again\nend fork\nstop",
    ] {
        let err = parse(text).unwrap_err();
        assert_eq!(err.code, plantuml_rs::DiagnosticCode::Syntax, "{text}");
    }
}
#[test]
fn split_remains_unsupported() {
    let err = parse("start\nsplit\n:a;\nsplit again\n:b;\nend split\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::UnsupportedFeature);
}
#[test]
fn fork_bar_spans_branch_columns() {
    let p = parse("start\nfork\n:left;\nfork again\n:right;\nend fork\nstop")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let bars: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::Rect { bounds, role, .. } if role == "fork" => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(bars.len(), 2, "one fork bar and one join bar");
    let actions: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::RoundedRect { bounds, role, .. } if role == "activity" => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(actions.len(), 2);
    let fork = bars[0];
    for b in &actions {
        let cx = b.x + b.width / 2.0;
        assert!(fork.x <= cx && cx <= fork.x + fork.width, "{cx}");
        assert!(fork.y < b.y);
    }
}
#[test]
fn branches_do_not_overlap() {
    let p = parse("start\nfork\n:left one;\n:left two;\nfork again\n:right;\nend fork\nstop")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let actions: Vec<Bounds> = p.scenes()[0]
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::RoundedRect { bounds, role, .. } if role == "activity" => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(actions.len(), 3);
    for (i, a) in actions.iter().enumerate() {
        for b in &actions[i + 1..] {
            let apart = a.x + a.width <= b.x
                || b.x + b.width <= a.x
                || a.y + a.height <= b.y
                || b.y + b.height <= a.y;
            assert!(apart, "{a:?} overlaps {b:?}");
        }
    }
}

fn lane_names(a: &Activity) -> Vec<&str> {
    a.lanes.iter().map(String::as_str).collect()
}

#[test]
fn lane_assignment_follows_source_order() {
    let p = parse("|Customer|\nstart\n:order;\n|Clerk|\n:check;\n|Customer|\n:pay;\nstop").unwrap();
    let a = activity_of(&p);
    assert_eq!(lane_names(a), ["Customer", "Clerk"]);
    let lane_of = |text: &str| {
        a.nodes
            .iter()
            .find(|n| matches!(&n.kind, ActivityNodeKind::Action(l) if l == text))
            .and_then(|n| n.lane)
    };
    assert_eq!(lane_of("order"), Some(0));
    assert_eq!(lane_of("check"), Some(1));
    assert_eq!(lane_of("pay"), Some(0));
    let start = a
        .nodes
        .iter()
        .find(|n| matches!(n.kind, ActivityNodeKind::Start))
        .unwrap();
    assert_eq!(start.lane, Some(0));
}

#[test]
fn lane_with_color_or_end_lane_is_unsupported() {
    let err = parse("|#red|Customer|\nstart\n:a;\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::UnsupportedFeature);
    let err = parse("|A|\nstart\nend lane\n:a;\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::UnsupportedFeature);
}

#[test]
fn lane_declared_after_first_node_is_unsupported() {
    let err = parse("start\n|A|\n:a;\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::UnsupportedFeature);
}

#[test]
fn lane_change_inside_fork_branch_is_unsupported() {
    let err =
        parse("|A|\nstart\nfork\n:left;\n|B|\nfork again\n:right;\nend fork\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::UnsupportedFeature);
}

#[test]
fn empty_lane_name_is_syntax() {
    let err = parse("|  |\nstart\n:a;\nstop").unwrap_err();
    assert_eq!(err.code, plantuml_rs::DiagnosticCode::Syntax);
}

fn rounded_boxes(scene: &Scene) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::RoundedRect { bounds, role, .. } if role == "activity" => Some(*bounds),
            _ => None,
        })
        .collect()
}

#[test]
fn actions_centered_in_their_lane_column() {
    let p = parse(
        "|Left lane|\nstart\n:a short;\n|Right lane|\n:a considerably longer action label;\nstop",
    )
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    let scene = &p.scenes()[0];
    let boxes = rounded_boxes(scene);
    assert_eq!(boxes.len(), 2);
    let header_x = |name: &str| {
        scene
            .primitives()
            .iter()
            .find_map(|prim| match prim {
                Primitive::Text { position, text, .. } if text == name => Some(position.x),
                _ => None,
            })
            .unwrap()
    };
    let (left_header, right_header) = (header_x("Left lane"), header_x("Right lane"));
    // The wider action must not push the narrower one out of its own column: both centres
    // stay on their side of the boundary between the two lane headers.
    let mid = |b: &Bounds| b.x + b.width / 2.0;
    let boundary = (left_header + right_header) / 2.0;
    assert!(mid(&boxes[0]) < boundary && mid(&boxes[1]) > boundary);
    assert!(
        boxes[0].x + boxes[0].width < boxes[1].x,
        "lanes are separate columns"
    );
}

#[test]
fn lane_headers_in_declaration_order() {
    let p = parse("|Zeta|\nstart\n|Alpha|\n:a;\n|Mid|\n:b;\nstop")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let xs: Vec<(String, f64)> = p.scenes()[0]
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::Text { position, text, .. }
                if ["Zeta", "Alpha", "Mid"].contains(&text.as_str()) =>
            {
                Some((text.clone(), position.x))
            }
            _ => None,
        })
        .collect();
    let pos = |name: &str| xs.iter().find(|(t, _)| t == name).unwrap().1;
    assert!(
        pos("Zeta") < pos("Alpha") && pos("Alpha") < pos("Mid"),
        "{xs:?}"
    );
}

/// Rounded action boxes, decision diamonds and fork bars, as bounds.
fn flow_boxes(scene: &Scene) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::RoundedRect { bounds, role, .. } if role == "activity" => Some(*bounds),
            Primitive::Polygon { points, .. } if matches!(points.len(), 4 | 6) => {
                let xs = points.iter().map(|q| q.x);
                let ys = points.iter().map(|q| q.y);
                let x = xs.clone().fold(f64::INFINITY, f64::min);
                let y = ys.clone().fold(f64::INFINITY, f64::min);
                Some(Bounds {
                    x,
                    y,
                    width: xs.fold(f64::NEG_INFINITY, f64::max) - x,
                    height: ys.fold(f64::NEG_INFINITY, f64::max) - y,
                })
            }
            _ => None,
        })
        .collect()
}

/// Vertical lane separators: two-point, non-filled vertical polylines.
fn lane_separators(scene: &Scene) -> Vec<f64> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polyline { points, .. }
                if points.len() == 2 && (points[0].x - points[1].x).abs() < 0.01 =>
            {
                Some(points[0].x)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn cross_lane_edges_avoid_nodes() {
    // The short source in lane A shares a row with the tall node in lane B, so a naive
    // mid-point between the source and the merge lands inside the tall node.
    let p = parse(
        "|A|\nstart\nif (x?) then (yes)\n:short;\nelse (no)\n|B|\n:a tall node\nline 1\nline 2\nline 3\nline 4\nline 5\nline 6\nline 7\nline 8\nline 9\nline 10;\nendif\nstop",
    )
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    let scene = &p.scenes()[0];
    let boxes = flow_boxes(scene);
    assert!(boxes.len() >= 4, "expected nodes, got {boxes:?}");
    for prim in scene.primitives() {
        if let Primitive::Polyline { points, .. } = prim {
            for pair in points.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                for r in &boxes {
                    let hit_x = a.x.min(b.x) < r.x + r.width - 0.5 && a.x.max(b.x) > r.x + 0.5;
                    let hit_y = a.y.min(b.y) < r.y + r.height - 0.5 && a.y.max(b.y) > r.y + 0.5;
                    assert!(!(hit_x && hit_y), "route {a:?}-{b:?} crosses box {r:?}");
                }
            }
        }
    }
}

#[test]
fn loop_back_edge_stays_in_lane_region() {
    let p =
        parse("|A|\nstart\n|B|\nwhile (more?) is (yes)\n:work;\nendwhile (no)\n|C|\n:done;\nstop")
            .unwrap()
            .layout(&BundledFont)
            .unwrap();
    let scene = &p.scenes()[0];
    let seps = lane_separators(scene);
    assert_eq!(seps.len(), 2, "two lane boundaries: {seps:?}");
    let (left, right) = (seps[0], seps[1]);
    let work = rounded_boxes(scene)
        .into_iter()
        .find(|b| b.x > left && b.x + b.width < right)
        .expect("lane B action");
    // The back edge leaves the bottom centre of the lane B action and must stay in lane B.
    let loop_route = scene
        .primitives()
        .iter()
        .find_map(|p| match p {
            Primitive::Polyline { points, .. }
                if points.len() > 2
                    && (points[0].x - (work.x + work.width / 2.0)).abs() < 0.01
                    && (points[0].y - (work.y + work.height)).abs() < 0.01 =>
            {
                Some(points.clone())
            }
            _ => None,
        })
        .expect("back edge from the lane B action");
    for q in &loop_route {
        assert!(
            q.x > left && q.x < right,
            "loop point {q:?} leaves lane B ({left}, {right})"
        );
    }
}

#[test]
fn cross_lane_label_clear_of_nodes() {
    let p = parse(
        "|A|\nstart\n:src;\nif (x?) then (yes)\n:short;\nelse (no)\n|B|\n:a tall node\nline 1\nline 2\nline 3\nline 4\nline 5\nline 6\nline 7\nline 8\nline 9\nline 10;\nendif\nstop",
    )
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    let scene = &p.scenes()[0];
    let boxes = flow_boxes(scene);
    for prim in scene.primitives() {
        if let Primitive::Text {
            position,
            text,
            style,
            ..
        } = prim
        {
            if text != "yes" && text != "no" {
                continue;
            }
            // Conservative text box: one glyph of width per character, the full line height.
            let w = text.chars().count() as f64 * style.size * 0.6;
            let h = style.size * 1.2;
            let label = Bounds {
                x: position.x,
                y: position.y,
                width: w,
                height: h,
            };
            for r in &boxes {
                let overlap = label.x < r.x + r.width
                    && label.x + label.width > r.x
                    && label.y < r.y + r.height
                    && label.y + label.height > r.y;
                assert!(!overlap, "label {text:?} {label:?} overlaps node {r:?}");
            }
        }
    }
}

/// PlantUML 1.2026.10 hexagon for `Valid request?` at its decision role size of 11 (see
/// examples/comparison/plantuml/activity.svg): 94.324 x 24.000. The width is the label width plus
/// a fixed 24, with corners inset 12 from the bounding box. Measured with the dev reference jar
/// only.
const JAR_DECISION_WIDTH: f64 = 94.324;
const JAR_DECISION_HEIGHT: f64 = 24.0;
const DECISION_SIZE_TOLERANCE: f64 = 1.0;
const DECISION_LABEL: &str = "Valid request?";

fn with_decision_scene<R>(check: impl FnOnce(&Scene) -> R) -> R {
    let p = parse(&format!(
        "start\nif ({DECISION_LABEL}) then (yes)\n:Save order;\nelse (no)\n:Report validation error;\nendif\nstop"
    ))
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    check(&p.scenes()[0])
}

/// The decision's node polygon: the polygon owned by the decision node index.
fn decision_polygon(scene: &Scene) -> Vec<Point> {
    let decision = scene
        .primitives()
        .iter()
        .zip(scene.owners())
        .find_map(|(prim, owner)| match (prim, owner) {
            (Primitive::Polygon { points, .. }, Some(Owner::Node(1))) => Some(points.clone()),
            _ => None,
        });
    decision.expect("decision node polygon owned by Node(1)")
}

fn bbox(points: &[Point]) -> Bounds {
    let min_x = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let min_y = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let max_x = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let max_y = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    Bounds {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

/// Corners of a label's bounding box.
fn label_corners(b: Bounds) -> [(f64, f64); 4] {
    [
        (b.x, b.y),
        (b.x + b.width, b.y),
        (b.x + b.width, b.y + b.height),
        (b.x, b.y + b.height),
    ]
}

/// A convex polygon contains a point when the point lies on the same side of every edge.
fn inside_convex(points: &[Point], q: Point) -> bool {
    let signs: Vec<bool> = (0..points.len())
        .map(|i| {
            let (a, c) = (points[i], points[(i + 1) % points.len()]);
            (c.x - a.x) * (q.y - a.y) - (c.y - a.y) * (q.x - a.x) >= -1e-6
        })
        .collect();
    signs.iter().all(|s| *s) || signs.iter().all(|s| !*s)
}

#[test]
fn decision_hexagon_matches_plantuml_size() {
    let b = with_decision_scene(|scene| bbox(&decision_polygon(scene)));
    assert!(
        (b.width - JAR_DECISION_WIDTH).abs() <= DECISION_SIZE_TOLERANCE,
        "decision width {} vs PlantUML {JAR_DECISION_WIDTH}",
        b.width
    );
    assert!(
        (b.height - JAR_DECISION_HEIGHT).abs() <= DECISION_SIZE_TOLERANCE,
        "decision height {} vs PlantUML {JAR_DECISION_HEIGHT}",
        b.height
    );
}

#[test]
fn decision_hexagon_has_plantuml_vertices() {
    let points = with_decision_scene(decision_polygon);
    let b = bbox(&points);
    let inset = 12.0;
    let expected = [
        (b.x + inset, b.y),
        (b.x + b.width - inset, b.y),
        (b.x + b.width, b.y + b.height / 2.0),
        (b.x + b.width - inset, b.y + b.height),
        (b.x + inset, b.y + b.height),
        (b.x, b.y + b.height / 2.0),
    ];
    assert_eq!(points.len(), expected.len(), "{points:?}");
    for (p, (x, y)) in points.iter().zip(expected) {
        assert!(
            (p.x - x).abs() < 0.01 && (p.y - y).abs() < 0.01,
            "vertex {p:?} vs ({x}, {y}) in {points:?}"
        );
    }
}

#[test]
fn decision_label_fits_inside_hexagon() {
    let (points, text) = with_decision_scene(|scene| {
        let text = scene
            .primitives()
            .iter()
            .find(|p| matches!(p, Primitive::Text { text, .. } if text == DECISION_LABEL))
            .expect("decision label")
            .bounds();
        (decision_polygon(scene), text)
    });
    for (x, y) in label_corners(text) {
        assert!(
            inside_convex(&points, Point { x, y }),
            "label corner ({x}, {y}) outside {points:?}"
        );
    }
}

#[test]
fn branches_leave_the_decision_corners_and_save_vertical_room() {
    // PlantUML leaves a decision from its left and right corners and drops into each branch,
    // so the branch actions can start beside the decision's middle instead of below its base.
    let p =
        parse("start\n:Read;\nif (Valid?) then (yes)\n:Save;\nelse (no)\n:Report;\nendif\nstop")
            .unwrap()
            .layout(&BundledFont)
            .unwrap();
    let scene = &p.scenes()[0];
    let hexagon = bbox(
        &scene
            .primitives()
            .iter()
            .find_map(|p| match p {
                Primitive::Polygon { points, .. } if points.len() == 6 => Some(points.clone()),
                _ => None,
            })
            .expect("decision hexagon"),
    );
    let mid = hexagon.y + hexagon.height / 2.0;
    let mut actions: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::RoundedRect { bounds, role, .. } if role == "activity" => Some(*bounds),
            _ => None,
        })
        .filter(|b| b.y > hexagon.y)
        .collect();
    actions.sort_by(|a, b| a.x.total_cmp(&b.x));
    let (save, report) = (actions[0], actions[1]);
    assert!(
        save.y < mid + 30.0 && report.y < mid + 30.0,
        "branches start {:.1} and {:.1} below decision mid {mid:.1}",
        save.y - mid,
        report.y - mid
    );
    let corner_routes: Vec<Vec<Point>> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polyline { points, .. } => Some(points.clone()),
            _ => None,
        })
        .filter(|pts| {
            (pts[0].y - mid).abs() < 0.01
                && ((pts[0].x - hexagon.x).abs() < 0.01
                    || (pts[0].x - hexagon.x - hexagon.width).abs() < 0.01)
        })
        .collect();
    assert_eq!(corner_routes.len(), 2, "yes and no leave the two corners");
}
