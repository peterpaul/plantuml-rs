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
fn packages_and_duplicate_classes_are_rejected() {
    for text in [
        "class A\npackage P {",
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
#[test]
fn richer_relations_retain_directions_cardinalities_and_diamonds() {
    let p=parse("class A {}\nclass B\nA \"1\" *-- \"many\" B: owns\nA o-- B\nA --|> B\nA <.. B\nA -- B\nA --* B").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(c.nodes.len(), 2);
    let first = &c.relations[0];
    assert_eq!(
        (
            first.from,
            first.to,
            first.from_cardinality.as_deref(),
            first.to_cardinality.as_deref()
        ),
        (0, 1, Some("1"), Some("many"))
    );
    assert_eq!(first.kind, RelationKind::Composition);
    assert_eq!(c.relations[1].kind, RelationKind::Aggregation);
    assert_eq!(
        (c.relations[2].from, c.relations[2].to, c.relations[2].kind),
        (0, 1, RelationKind::Inheritance)
    );
    assert_eq!((c.relations[3].from, c.relations[3].to), (1, 0));
    let svg = render_svg(
        "@startuml\nclass A\nA \"1\" *-- \"many\" B\n@enduml",
        &Options::default(),
    )
    .unwrap();
    let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
    assert!(xml.contains(">many</text>"));
    assert!(
        roxmltree::Document::parse(xml)
            .unwrap()
            .descendants()
            .any(|n| n.has_tag_name("polygon")
                && n.attribute("points").unwrap().split_whitespace().count() == 4)
    );
}
#[test]
fn class_output_is_deterministic_and_self_edge_bounds_are_visible() {
    let source = "@startuml\nclass A\nclass B\nA --> A: self edge\nA --> B: relation\n@enduml";
    let a = render_svg(source, &Options::default()).unwrap();
    let b = render_svg(source, &Options::default()).unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
    let p = parse("class A\nA --> A: self edge")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p,Primitive::Polyline{points,..}if points.len()==5))
    );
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
fn no_space_arrows_do_not_steal_trailing_o_from_class_names() {
    for arrow in ["-->", "--", "--|>", "..>"] {
        let p = parse(&format!("class Foo\nclass Bar\nFoo{arrow}Bar")).unwrap();
        let Diagram::Class(c) = &p.diagrams()[0].model else {
            panic!("family")
        };
        assert_eq!(c.nodes.len(), 2, "{arrow}");
        assert_eq!((c.relations[0].from, c.relations[0].to), (0, 1));
        assert_ne!(c.relations[0].kind, RelationKind::Aggregation);
    }
}
#[test]
fn cardinalities_reserve_measured_vertical_space() {
    for cards in [("1", "many"), ("first\\nsecond", "many\\nrows")] {
        let p = parse(&format!(
            "skinparam defaultFontSize 64\nclass A\nclass B\nA \"{}\" -- \"{}\" B",
            cards.0, cards.1
        ))
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
        let scene = &p.scenes()[0];
        let labels: Vec<_> = scene
            .primitives()
            .iter()
            .filter_map(|p| {
                if let Primitive::Text { text, .. } = p {
                    (!matches!(text.as_str(), "A" | "B")).then_some(p.bounds())
                } else {
                    None
                }
            })
            .collect();
        for (i, a) in labels.iter().enumerate() {
            for b in &labels[i + 1..] {
                assert!(
                    a.x + a.width <= b.x
                        || b.x + b.width <= a.x
                        || a.y + a.height <= b.y
                        || b.y + b.height <= a.y,
                    "cardinality labels overlap"
                );
            }
        }
    }
}
