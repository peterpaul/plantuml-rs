use plantuml_rs::adapters::memory::{DenyIncludes, MemoryResolver};
use plantuml_rs::*;
mod common;
fn parse_with(text: &str, options: Options) -> Result<Pipeline<Validated>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{text}\n@enduml"),
        )],
        options,
    )?
    .preprocess(&DenyIncludes)?
    .parse()?
    .validate()
}
fn parse(text: &str) -> Result<Pipeline<Validated>, Diagnostic> {
    parse_with(text, Options::default())
}
fn objects(p: &Pipeline<Validated>) -> &ObjectDiagram {
    let Diagram::Object(o) = &p.diagrams()[0].model else {
        panic!("expected object family, got {:?}", p.diagrams()[0].model)
    };
    o
}
fn fields(node: &ObjectNode) -> Vec<&str> {
    node.fields.iter().map(|f| f.text.as_str()).collect()
}
use ObjectLinkKind::*;
const EXAMPLE: &str = "object \"customer : Customer\" as Customer {\n  name = \"Ada\"\n  active = true\n}\nobject \"order : Order\" as Order\nOrder : total = 42\nCustomer \"1\" o-- \"many\" Order : places\nOrder --> Order : revises";
#[test]
fn object_fields_keep_source_order_and_provenance() {
    let p = parse(EXAMPLE).unwrap();
    let o = objects(&p);
    assert_eq!(o.nodes.len(), 2);
    assert_eq!(
        (o.nodes[0].alias.as_str(), o.nodes[0].label.as_str()),
        ("Customer", "customer : Customer")
    );
    assert_eq!(fields(&o.nodes[0]), vec!["name = \"Ada\"", "active = true"]);
    assert_eq!(fields(&o.nodes[1]), vec!["total = 42"]);
    assert_eq!(o.nodes[0].fields[1].span.line, 4);
    let l = &o.links[0];
    assert_eq!(
        (l.from, l.to, l.kind, l.label.as_str()),
        (0, 1, Aggregation, "places")
    );
    assert_eq!(
        (l.from_cardinality.as_deref(), l.to_cardinality.as_deref()),
        (Some("1"), Some("many"))
    );
    assert_eq!(
        (o.links[1].from, o.links[1].to, o.links[1].kind),
        (1, 1, Directed)
    );
    // Fields before/after declarations, blank lines and empty bodies keep source order.
    let p = parse("A : early\nobject A {\nbody one\n\nbody two\n}\nA : late\nA :\nobject B {}")
        .unwrap();
    let o = objects(&p);
    assert_eq!(
        fields(&o.nodes[0]),
        vec!["early", "body one", "", "body two", "late", ""]
    );
    assert!(o.nodes[1].fields.is_empty());
    let resolver = MemoryResolver::new([("objs", "object A\nA : x\nA --> A")]);
    let p = Pipeline::new(
        vec![SourceDocument::new(
            "root",
            "@startuml\n!include objs\n@enduml",
        )],
        Options::default(),
    )
    .unwrap()
    .preprocess(&resolver)
    .unwrap()
    .parse()
    .unwrap();
    let Diagram::Object(o) = &p.diagrams()[0].model else {
        panic!("family")
    };
    for (span, context) in [
        (&o.nodes[0].span, &o.nodes[0].context),
        (&o.nodes[0].fields[0].span, &o.nodes[0].fields[0].context),
        (&o.links[0].span, &o.links[0].context),
    ] {
        assert_eq!(span.source, "objs");
        assert_eq!(context.len(), 1);
    }
}
#[test]
fn object_aliases_budgets_and_duplicates() {
    let p = parse("A --> B : early\nobject A\nobject B").unwrap();
    assert_eq!(objects(&p).links[0].from, 0);
    for (source, code) in [
        ("object A\nobject A", DiagnosticCode::DuplicateAlias),
        (
            "object A\nobject \"x\" as A",
            DiagnosticCode::DuplicateAlias,
        ),
        ("object A\nA --> Missing", DiagnosticCode::UnknownIdentifier),
        (
            "object A\nMissing : field",
            DiagnosticCode::UnknownIdentifier,
        ),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, code, "{source}");
        assert_eq!(err.span.unwrap().line, 3, "{source}");
    }
    // Budget: nodes + field lines + links, charged when recorded.
    let source = "object A {\nx\n}\nA : y\nA --> A";
    for (limit, line) in [(0, 2), (1, 3), (2, 5), (3, 6)] {
        let mut options = Options::default();
        options.limits.elements = limit;
        let err = parse_with(source, options).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::ResourceLimit);
        assert_eq!(err.span.unwrap().line, line, "limit {limit}");
    }
    let mut options = Options::default();
    options.limits.elements = 4;
    parse_with(source, options).unwrap();
}
#[test]
fn every_object_link_form_keeps_direction_and_ownership() {
    let cases = [
        ("A -- B", (0, 1, Association)),
        ("A --> B", (0, 1, Directed)),
        ("A <-- B", (1, 0, Directed)),
        ("A .. B", (0, 1, DashedAssociation)),
        ("A ..> B", (0, 1, Dependency)),
        ("A <.. B", (1, 0, Dependency)),
        ("A *-- B", (0, 1, Composition)),
        ("A --* B", (1, 0, Composition)),
        ("A o-- B", (0, 1, Aggregation)),
        ("A --o B", (1, 0, Aggregation)),
        ("A-->B", (0, 1, Directed)),
    ];
    for (link, expected) in cases {
        let p = parse(&format!("object A\nobject B\n{link}")).unwrap();
        let l = &objects(&p).links[0];
        assert_eq!((l.from, l.to, l.kind), expected, "{link}");
    }
    let p = parse("object A\nobject B\nA \"1\" --* \"2\" B : owns\\nall").unwrap();
    let l = &objects(&p).links[0];
    assert_eq!(
        (
            l.from,
            l.from_cardinality.as_deref(),
            l.to_cardinality.as_deref()
        ),
        (1, Some("2"), Some("1"))
    );
    assert_eq!(l.label, "owns\nall");
    for arrow in ["-->", "--", "..>"] {
        let p = parse(&format!("object Foo\nobject Bar\nFoo{arrow}Bar")).unwrap();
        let o = objects(&p);
        assert_eq!(o.nodes.len(), 2, "{arrow}");
        assert_ne!(o.links[0].kind, Aggregation);
    }
}
#[test]
fn object_body_markers_and_directives_stay_literal() {
    let p = parse("object A {\nusecase Hidden\nactor Hidden\nskinparam defaultFontSize 80\n(Paren) --> [Box]\nx = \"}\" { y }\nstate S\n}").unwrap();
    assert_eq!(
        fields(&objects(&p).nodes[0]),
        vec![
            "usecase Hidden",
            "actor Hidden",
            "skinparam defaultFontSize 80",
            "(Paren) --> [Box]",
            "x = \"}\" { y }",
            "state S",
        ]
    );
    assert_eq!(p.diagrams()[0].presentation.font_size, 14.0);
    let p = parse("object A\nA : object B {").unwrap();
    assert_eq!(objects(&p).nodes.len(), 1);
}
#[test]
fn excluded_and_malformed_object_syntax_is_diagnosed() {
    for source in [
        "object A { x }",
        "object A\nobject B\nA <|-- B",
        "object A\nobject B\nA --|> B",
        "object A\nunion U",
        "object A\ndiamond D",
        "object A\npackage P {",
        "object A #red",
        "object A <<x>> <<y>>",
        "object A\nobject B\n\"A\" --> B",
        "object A as \"x\"",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
    }
    for source in ["object A {\nx", "object \"unterminated"] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{source}: {err}");
    }
    for (source, line) in [
        ("object A\nclass B", 3),
        ("class B\nobject A", 3),
        ("object A\nstate S", 3),
        ("object A\nactor X", 3),
        ("participant P\nobject A", 3),
        ("[C]\nobject A", 3),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::AmbiguousFamily, "{source}: {err}");
        assert_eq!(err.span.unwrap().line, line, "{source}");
    }
}
/// Object rectangles, in model order.
fn nodes(scene: &Scene) -> Vec<Bounds> {
    common::rects_with_role(scene, &["object"])
}
#[test]
fn object_headers_are_underlined_and_geometry_is_clear() {
    for font in [4.0, 14.0, 48.0, 256.0] {
        let mut options = Options::default();
        options.presentation.font_size = font;
        let p = parse_with(
            &format!("{EXAMPLE}\nobject \"two\\nlines\" as T\nT --> Customer : back\nCustomer --> T : again\nOrder --* T"),
            options,
        )
        .unwrap();
        let ends: Vec<_> = objects(&p).links.iter().map(|l| (l.from, l.to)).collect();
        let laid = p.layout(&BundledFont).unwrap();
        let scene = &laid.scenes()[0];
        let boxes = nodes(scene);
        assert_eq!(boxes.len(), 3);
        common::assert_nodes_disjoint(&boxes);
        let routes = common::polylines(scene);
        for (route, (from, to)) in routes.iter().zip(&ends) {
            common::assert_route(&boxes, route, *from, *to);
        }
        common::assert_labels_disjoint_and_clear(scene, &boxes, None);
        // One underline per header line, under that line's measured text; no field underline.
        let lines: Vec<_> = routes[ends.len()..].to_vec();
        for (header, node) in [("customer : Customer", 0), ("two", 2), ("lines", 2)] {
            let t = common::text_bounds(scene, header)[0];
            let b = boxes[node];
            assert!(t.x >= b.x && t.x + t.width <= b.x + b.width && t.y >= b.y);
            assert!(
                lines.iter().any(|l| l.len() == 2
                    && (l[0].x - t.x).abs() < 0.01
                    && (l[1].x - (t.x + t.width)).abs() < 0.01
                    && l[0].y > t.y
                    && l[0].y < t.y + t.height + 4.0),
                "font {font}: {header} not underlined"
            );
        }
        for field in ["name = \"Ada\"", "total = 42"] {
            let t = common::text_bounds(scene, field)[0];
            assert!(
                !lines.iter().any(|l| l.len() == 2
                    && (l[0].x - t.x).abs() < 0.01
                    && (l[1].x - (t.x + t.width)).abs() < 0.01),
                "{field} underlined"
            );
        }
    }
}
struct Wide;
impl TextMeasurer for Wide {
    fn measure(&self, text: &str, _: &TextStyle) -> Result<TextMetrics, Diagnostic> {
        Ok(TextMetrics {
            width: 20.0 * text.chars().count() as f64,
            ascent: 10.0,
            descent: 3.0,
        })
    }
}
#[test]
fn objects_use_custom_measurement_and_render_deterministically() {
    let p = parse("object Wide {\na field that is long\n}")
        .unwrap()
        .layout(&Wide)
        .unwrap();
    let b = nodes(&p.scenes()[0])[0];
    assert!(b.width >= 20.0 * 19.0 && b.height >= 2.0 * 13.0);
    let source = format!("@startuml\n{EXAMPLE}\nOrder : note < & \"x\"\n@enduml");
    let a = render_svg(&source, &Options::default()).unwrap();
    assert_eq!(
        a[0].bytes,
        render_svg(&source, &Options::default()).unwrap()[0].bytes
    );
    let xml = std::str::from_utf8(&a[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    assert!(
        doc.descendants()
            .any(|n| n.text() == Some("note < & \"x\""))
    );
}
#[test]
fn tab_separated_object_bodies_stay_literal() {
    let p = parse("object\tO {\nskinparam defaultFontSize 80\nusecase Hidden\n}").unwrap();
    assert_eq!(
        fields(&objects(&p).nodes[0]),
        vec!["skinparam defaultFontSize 80", "usecase Hidden"]
    );
    assert_eq!(p.diagrams()[0].presentation.font_size, 14.0);
}
#[test]
fn object_ports_empty_bodies_and_missing_endpoints() {
    let err = parse("object A\nobject B\nA --> B::x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{err}");
    let p = parse("object A { }").unwrap();
    assert!(objects(&p).nodes[0].fields.is_empty());
    let err = parse("object A\nA -->").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax, "{err}");
}

#[test]
fn object_stereotype_is_stored() {
    let p = parse("object A <<x>> {\nname = 1\n}\nobject \"B\" as b <<y>>").unwrap();
    let o = objects(&p);
    assert_eq!(o.nodes[0].stereotype.as_deref(), Some("x"));
    assert_eq!(fields(&o.nodes[0]), vec!["name = 1"]);
    assert_eq!(o.nodes[1].stereotype.as_deref(), Some("y"));
    assert_eq!(o.nodes[1].label, "B");
}

fn entries(node: &ObjectNode) -> Vec<(&str, &str)> {
    node.entries
        .iter()
        .map(|e| (e.key.as_str(), e.value.as_str()))
        .collect()
}

#[test]
fn map_entries_keep_order_and_split_on_arrow() {
    let p = parse("map \"Name\" as M {\n  key => value\n\n  a => b => c\n  padded  =>  x  \n}\nmap E {}\nobject O")
        .unwrap();
    let o = objects(&p);
    assert_eq!(o.nodes.len(), 3);
    assert_eq!(o.nodes[0].alias, "M");
    assert_eq!(o.nodes[0].label, "Name");
    assert_eq!(o.nodes[0].kind, ObjectNodeKind::Map);
    assert_eq!(
        entries(&o.nodes[0]),
        vec![("key", "value"), ("", ""), ("a", "b => c"), ("padded", "x")]
    );
    assert_eq!(o.nodes[0].entries[2].span.line, 5);
    assert_eq!(o.nodes[1].kind, ObjectNodeKind::Map);
    assert!(o.nodes[1].entries.is_empty());
    assert_eq!(o.nodes[2].kind, ObjectNodeKind::Object);
    assert!(o.nodes[2].entries.is_empty());
    // Links to maps use the object link rules.
    let p = parse("map M {\nk => v\n}\nobject O\nM --> O : points").unwrap();
    let l = &objects(&p).links[0];
    assert_eq!((l.from, l.to, l.kind), (0, 1, Directed));
}

#[test]
fn map_value_column_right_of_key_column() {
    let p = parse("map M {\nlongkeyname => v\nk => a much longer value\n}")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let boxes = nodes(scene);
    assert_eq!(boxes.len(), 1);
    let key = common::text_bounds(scene, "longkeyname")[0];
    let value = common::text_bounds(scene, "v")[0];
    let long = common::text_bounds(scene, "a much longer value")[0];
    let b = boxes[0];
    assert!(
        value.x >= key.x + key.width,
        "value column must start right of keys"
    );
    assert!(
        long.x >= key.x + key.width,
        "long value column must start right of keys"
    );
    assert_eq!(value.x, long.x, "values share one column");
    assert!(key.x >= b.x && long.x + long.width <= b.x + b.width);
    assert!(key.y < long.y, "rows keep source order");
    assert!(
        value.y == key.y,
        "first row value shares the key baseline row"
    );
    // Divider: a vertical line between the two columns, inside the node.
    let vertical = common::polylines(scene)
        .into_iter()
        .filter(|l| l.len() == 2 && (l[0].x - l[1].x).abs() < 0.01)
        .collect::<Vec<_>>();
    assert!(
        vertical
            .iter()
            .any(|l| l[0].x > key.x + key.width && l[0].x < value.x),
        "no column divider between key and value"
    );
}

#[test]
fn map_unsupported_forms_are_diagnosed() {
    for source in [
        "map M {\n* k => v\n}",
        "map M {\nrow without arrow\n}",
        "map M <<x>> {\n}",
        "map M #red",
        "map M {\nk => v\n}\nM : field",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
    }
    let err = parse("map M {\nk => v").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax, "{err}");
}

#[test]
fn map_inside_class_block_is_ambiguous() {
    for source in ["class C\nmap M {\n}", "map M {\nk => v\n}\nclass C"] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::AmbiguousFamily, "{source}: {err}");
    }
}

#[test]
fn direction_sets_model_field() {
    let p = parse("left to right direction\nobject A\nobject B\nA --> B").unwrap();
    assert_eq!(objects(&p).direction, GraphDirection::LeftToRight);
    let p = parse("object A\nobject B\nA --> B").unwrap();
    assert_eq!(objects(&p).direction, GraphDirection::TopToBottom);
}

#[test]
fn second_direction_statement_is_syntax() {
    let err =
        parse("left to right direction\ntop to bottom direction\nobject A\nobject B\nA --> B")
            .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn unsupported_directions_stay_unsupported() {
    for direction in ["right to left direction", "bottom to top direction"] {
        let err = parse(&format!("{direction}\nobject A\nobject B\nA --> B")).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{direction}");
    }
}

#[test]
fn left_to_right_targets_have_larger_x() {
    let p = parse("left to right direction\nobject A\nobject B\nobject C\nA --> B\nB --> C")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let nodes = common::rects_with_role(&p.scenes()[0], &["object"]);
    assert_eq!(nodes.len(), 3);
    assert!(nodes[1].x >= nodes[0].x + nodes[0].width);
    assert!(nodes[2].x >= nodes[1].x + nodes[1].width);
}

#[test]
fn note_targets_declared_node() {
    let p = parse("object A\nobject B\nA --> B\nnote right of B : hi\nnote left of A\nline one\nobject X\nend note")
        .unwrap();
    let Diagram::Object(o) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(o.notes.len(), 2);
    assert_eq!(o.notes[0].target, 1);
    assert_eq!(o.notes[0].side, GraphNoteSide::Right);
    assert_eq!(o.notes[0].text, "hi");
    assert_eq!(o.notes[1].target, 0);
    assert_eq!(o.notes[1].text, "line one\nobject X");
}

#[test]
fn note_on_unknown_alias_is_unknown_identifier() {
    let err = parse("object A\nnote left of Missing : x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
}

#[test]
fn note_box_clear_of_all_nodes_and_routes() {
    for dir in ["", "left to right direction\n"] {
        for side in ["left", "right", "top", "bottom"] {
            let p = parse(&format!(
                "{dir}object A\nobject B\nobject C\nA --> B\nB --> C\nnote {side} of B : a note on B"
            ))
            .unwrap()
            .layout(&BundledFont)
            .unwrap();
            common::assert_note_boxes_clear(&p.scenes()[0]);
        }
    }
}

#[test]
fn reversed_link_ranks_written_left_first() {
    // PlantUML 1.2026.10 draws Parent above Child for this input, although Child is declared
    // first. The arrowhead still points at Parent (the written left-hand name).
    let p = parse("object Child\nobject Parent\nParent <-- Child").unwrap();
    let ends: Vec<_> = objects(&p).links.iter().map(|l| (l.from, l.to)).collect();
    assert_eq!(ends, [(0, 1)], "semantic direction stays Child -> Parent");
    let laid = p.layout(&BundledFont).unwrap();
    let scene = &laid.scenes()[0];
    let boxes = nodes(scene);
    assert_eq!(boxes.len(), 2);
    let (child, parent) = (boxes[0], boxes[1]);
    assert!(
        parent.y + parent.height <= child.y,
        "Parent {parent:?} must rank above Child {child:?}"
    );
    let tips = common::arrow_tips(scene);
    assert_eq!(tips.len(), 1, "one arrowhead: {tips:?}");
    assert!(
        common::on_boundary(&parent, tips[0]),
        "arrowhead {:?} must sit on Parent's border {parent:?}",
        tips[0]
    );
}

/// Single-dash arrows are aliases of their double-dash forms: same model, same SVG bytes.
#[test]
fn single_dash_links_have_the_double_dash_meaning() {
    for (single, double) in [
        ("->", "-->"),
        ("<-", "<--"),
        ("-", "--"),
        ("*-", "*--"),
        ("-*", "--*"),
        ("o-", "o--"),
        ("-o", "--o"),
    ] {
        let s = parse(&format!("object A\nobject B\nA {single} B : go")).unwrap();
        let d = parse(&format!("object A\nobject B\nA {double} B : go")).unwrap();
        assert_eq!(
            common::model_without_spans(&s.diagrams()[0].model),
            common::model_without_spans(&d.diagrams()[0].model),
            "{single} must match {double}"
        );
        let svg = |arrow: &str| {
            common::svg_bytes(&format!(
                "@startuml\nobject A\nobject B\nA {arrow} B : go\n@enduml"
            ))
        };
        assert_eq!(svg(single), svg(double), "{single} SVG must match {double}");
    }
}
