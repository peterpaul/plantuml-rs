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
