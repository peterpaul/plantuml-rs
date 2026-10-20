use plantuml_rs::adapters::memory::DenyIncludes;
use plantuml_rs::*;
fn parse(text: &str) -> Result<Pipeline<Validated>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{text}\n@enduml"),
        )],
        Options::default(),
    )?
    .preprocess(&DenyIncludes)?
    .parse()?
    .validate()
}
#[test]
fn class_members_aliases_and_relationships_survive() {
    let p=parse("interface \"Store API\" as I\nclass User {\n+name: String\n+close(\"}\")\n}\nclass Other\nI <|.. User\nUser --> Other: owns\nUser ..> I: calls\nOther <|-- User").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.nodes.len(), 3);
    assert_eq!(c.nodes[1].members, vec!["+name: String", "+close(\"}\")"]);
    assert_eq!(c.relations.len(), 4);
    assert_eq!(c.relations[0].to, 0);
    assert_eq!(c.relations[0].from, 1);
    assert_eq!(c.relations[0].kind, RelationKind::Realization);
}
#[test]
fn cycles_disconnected_and_long_labels_layout_deterministically() {
    let p = parse(
        "class A\nclass B\nclass Alone\nA --> B: a long relationship label\nB --> A\nA --> A: self",
    )
    .unwrap()
    .layout(&BundledFont)
    .unwrap();
    let scene = &p.scenes()[0];
    let nodes: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| {
            if let Primitive::Rect { bounds, role, .. } = p {
                (role == "class").then_some(*bounds)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(nodes.len(), 3);
    for (i, a) in nodes.iter().enumerate() {
        for b in &nodes[i + 1..] {
            assert!(
                a.x + a.width <= b.x
                    || b.x + b.width <= a.x
                    || a.y + a.height <= b.y
                    || b.y + b.height <= a.y
            );
        }
    }
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p,Primitive::Text{text,..}if text=="a long relationship label"))
    );
}
#[test]
fn packages_cardinalities_and_duplicate_classes_are_rejected() {
    for text in [
        "class A\npackage P {",
        "class A\nA \"1\" --> \"*\" B",
        "class A\nclass A",
        "class A {\n+member",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}
#[test]
fn member_text_does_not_change_family() {
    let p = parse("class A {\nparticipant B\nclass C\n}").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.nodes[0].members, vec!["participant B", "class C"]);
}
#[test]
fn class_and_ambiguity_errors_keep_include_context() {
    use plantuml_rs::adapters::memory::MemoryResolver;
    for content in ["class A {", "class A\nparticipant B"] {
        let resolver = MemoryResolver::new([("a", "!include b"), ("b", content)]);
        let err = Pipeline::new(
            vec![SourceDocument::new(
                "root",
                "@startuml\n!include a\n@enduml",
            )],
            Options::default(),
        )
        .unwrap()
        .preprocess(&resolver)
        .unwrap()
        .parse()
        .unwrap_err();
        assert_eq!(err.context.len(), 2, "{err}");
        let span = err.span.unwrap();
        assert_eq!(span.source, "b");
        assert_eq!(span.line, if content.ends_with('{') { 1 } else { 2 });
    }
}
#[test]
fn member_budget_stops_before_later_invalid_class_line() {
    let mut options = Options::default();
    options.limits.elements = 2;
    let err = Pipeline::new(
        vec![SourceDocument::new(
            "root",
            "@startuml\nclass A {\nfirst\nsecond\n}\nunknown later\n@enduml",
        )],
        options,
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}
