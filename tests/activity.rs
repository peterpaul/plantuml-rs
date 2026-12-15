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
            .any(|p| matches!(p,Primitive::Text{style,..}if style.size==20.0))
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
    let diamond = scene
        .primitives()
        .iter()
        .find_map(|p| {
            if let Primitive::Polygon { points, .. } = p {
                (points.len() == 4).then_some(p.bounds())
            } else {
                None
            }
        })
        .unwrap();
    let label = scene
        .primitives()
        .iter()
        .find(|p| matches!(p,Primitive::Text{text,..}if text.starts_with("A very long condition")))
        .unwrap()
        .bounds();
    for x in [label.x, label.x + label.width] {
        for y in [label.y, label.y + label.height] {
            let dx = (x - (diamond.x + diamond.width / 2.0)).abs() / (diamond.width / 2.0);
            let dy = (y - (diamond.y + diamond.height / 2.0)).abs() / (diamond.height / 2.0);
            assert!(dx + dy <= 1.0, "text crosses diamond outline");
        }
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
