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
fn components(p: &Pipeline<Validated>) -> &ComponentDiagram {
    let Diagram::Component(c) = &p.diagrams()[0].model else {
        panic!("expected component family, got {:?}", p.diagrams()[0].model)
    };
    c
}
fn nodes(c: &ComponentDiagram) -> Vec<(&str, &str)> {
    c.nodes
        .iter()
        .map(|n| (n.alias.as_str(), n.label.as_str()))
        .collect()
}
fn links(c: &ComponentDiagram) -> Vec<(usize, usize, ComponentLinkKind, &str)> {
    c.links
        .iter()
        .map(|l| (l.from, l.to, l.kind, l.label.as_str()))
        .collect()
}
use ComponentLinkKind::*;
#[test]
fn component_declarations_and_links_preserve_identity() {
    let p = parse(
        "component Store\ncomponent \"Public API\" as API\n[Worker] as W\ncomponent [Queue]\ncomponent [Cache Layer] as Cache\n[Logger]\nAPI --> W : submit\nW ..> Store : persist\nAPI --> W : retry\nW <.. Cache : warm\nStore <-- API\n[Queue] -- [Logger]\nStore .. [Metrics]\nW --> W : poll",
    )
    .unwrap();
    let c = components(&p);
    assert_eq!(
        nodes(c),
        vec![
            ("Store", "Store"),
            ("API", "Public API"),
            ("W", "Worker"),
            ("Queue", "Queue"),
            ("Cache", "Cache Layer"),
            ("Logger", "Logger"),
            ("Metrics", "Metrics"),
        ]
    );
    assert_eq!(
        links(c),
        vec![
            (1, 2, Directed, "submit"),
            (2, 0, Dependency, "persist"),
            (1, 2, Directed, "retry"),
            (4, 2, Dependency, "warm"),
            (1, 0, Directed, ""),
            (3, 5, Undirected, ""),
            (0, 6, DashedUndirected, ""),
            (2, 2, Directed, "poll"),
        ]
    );
    assert_eq!(c.links[3].span.line, 11);
    assert_eq!(c.nodes[6].span.line, 14);
}
#[test]
fn bracket_components_share_keys_and_upgrade_once() {
    let p = parse("[API] --> [X]\ncomponent \"Public\" as API").unwrap();
    assert_eq!(nodes(components(&p)), vec![("API", "Public"), ("X", "X")]);
    let p = parse("[API] --> [X]\ncomponent API\nAPI --> X").unwrap();
    let c = components(&p);
    assert_eq!(c.nodes.len(), 2);
    assert_eq!(links(c)[1], (0, 1, Directed, ""));
    let p = parse("component \"API\" as Public\n[API]").unwrap();
    assert_eq!(
        nodes(components(&p)),
        vec![("Public", "API"), ("API", "API")]
    );
    let p = parse("API --> W : early\ncomponent API\ncomponent W").unwrap();
    assert_eq!(links(components(&p)), vec![(0, 1, Directed, "early")]);
    for dup in [
        "component A\ncomponent A",
        "[A]\ncomponent A",
        "component A\n[A]",
        "[A] --> [B]\n[A]\ncomponent A",
        "component \"x\" as A\n[y] as A",
    ] {
        let err = parse(dup).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::DuplicateAlias, "{dup}");
    }
}
#[test]
fn component_labels_do_not_contain_operators() {
    let p = parse("[A --> B: worker] --> [Storage] : read").unwrap();
    let c = components(&p);
    assert_eq!(
        nodes(c),
        vec![
            ("A --> B: worker", "A --> B: worker"),
            ("Storage", "Storage")
        ]
    );
    assert_eq!(links(c), vec![(0, 1, Directed, "read")]);
    let p = parse("component \"A --> B: q\" as Q\nQ --> [Storage] : read").unwrap();
    let c = components(&p);
    assert_eq!(nodes(c)[0], ("Q", "A --> B: q"));
    assert_eq!(links(c), vec![(0, 1, Directed, "read")]);
    let p = parse("[Foo]-->[Bar]\n[Foo]<..[Bar]").unwrap();
    assert_eq!(
        links(components(&p)),
        vec![(0, 1, Directed, ""), (1, 0, Dependency, "")]
    );
    let p = parse("component Foo\ncomponent Bar\nFoo-->Bar\nFoo..>Bar\nFoo--Bar").unwrap();
    let c = components(&p);
    assert_eq!(c.nodes.len(), 2);
    assert_eq!(
        links(c),
        vec![
            (0, 1, Directed, ""),
            (0, 1, Dependency, ""),
            (0, 1, Undirected, "")
        ]
    );
    let p = parse("[Two\\nLines] --> [Raw\\\\n] : a\\nb \\\\n").unwrap();
    let c = components(&p);
    assert_eq!(nodes(c)[0].1, "Two\nLines");
    assert_eq!(nodes(c)[1].1, "Raw\\n");
    assert_eq!(c.links[0].label, "a\nb \\n");
    let p = parse("component \"say [hi]\" as S\n[say \"hi\"] --> S : ok").unwrap();
    assert_eq!(nodes(components(&p))[1].1, "say \"hi\"");
}
#[test]
fn malformed_component_scopes_are_diagnosed() {
    for source in [
        "component X\n[Unclosed --> B",
        "component \"unterminated",
        "component X\n[] --> [B]",
        "component X\n[]",
        "component X\nX --> \"Y",
        "component X\n[A] trailing",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{source}: {err}");
    }
    for source in [
        "component X\n[a[b] --> [c]",
        "component X\n[a\\]b] --> [c]",
        "component X\nX -->> [Y]",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
    }
}
#[test]
fn unknown_component_aliases_and_excluded_shapes_fail() {
    let err = parse("component A\nA --> Missing").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
    assert_eq!(err.span.unwrap().line, 3);
    for (source, line) in [
        ("component A\ninterface I {", 3),
        ("interface I #red\ncomponent A", 2),
        ("component A\nA --( I", 3),
        ("component A\nport p", 3),
        ("package P {\npackage Q {\n[A]\n}\n}", 3),
        ("component A <<x>> <<y>>", 2),
        ("component A {", 2),
        ("component A #red", 2),
        ("[A]\nnode N", 3),
        ("[A] --> [B]\nnote left of [A] : x", 3),
        ("[A]\n() \"I\" {", 3),
        ("[A]\n[A] -up-> [B]", 3),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
        assert_eq!(err.span.unwrap().line, line, "{source}");
    }
    for (source, line) in [
        ("state S\ncomponent C", 3),
        ("component C\nstate S", 3),
        ("class K\n[C]", 3),
        ("[C]\nclass K", 3),
        ("[*] --> [C]", 2),
        ("[C]\nparticipant P", 3),
        ("start\n[C] --> [D]\nstop", 3),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::AmbiguousFamily, "{source}: {err}");
        assert_eq!(err.span.unwrap().line, line, "{source}");
    }
}
#[test]
fn component_markers_do_not_leak_from_literal_text() {
    for (source, sequence) in [("A -> B : [Box] --> [Other]", true), ("A -> B", true)] {
        let p = parse(source).unwrap();
        assert_eq!(
            matches!(p.diagrams()[0].model, Diagram::Sequence(_)),
            sequence
        );
    }
    let p = parse("class A {\ncomponent Hidden\n[Box]\n}").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Class(_)));
    let p = parse("state A\nA : component Hidden").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::State(_)));
    let p = parse("[A] --> [B] : state X participant Y [*]").unwrap();
    assert_eq!(components(&p).links[0].label, "state X participant Y [*]");
}
#[test]
fn component_limits_and_include_context_survive() {
    for (limit, ok, line) in [(3, true, 0), (2, false, 4), (1, false, 3)] {
        let mut options = Options::default();
        options.limits.elements = limit;
        let result = parse_with("component A\ncomponent B\nA --> B", options);
        if ok {
            result.unwrap();
        } else {
            let err = result.unwrap_err();
            assert_eq!(err.code, DiagnosticCode::ResourceLimit);
            assert_eq!(err.span.unwrap().line, line, "limit {limit}");
        }
    }
    let mut options = Options::default();
    options.limits.elements = 3;
    parse_with("[A] --> [B]\ncomponent A", options).unwrap();
    for (content, line, code) in [
        (
            "component A\nA --> Missing",
            2,
            DiagnosticCode::UnknownIdentifier,
        ),
        ("A --> B\ncomponent A", 1, DiagnosticCode::UnknownIdentifier),
        ("[A]\ninterface I {", 2, DiagnosticCode::UnsupportedFeature),
        ("[A]\n[A]", 2, DiagnosticCode::DuplicateAlias),
    ] {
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
        assert_eq!(err.code, code, "{content}");
        assert_eq!(err.context.len(), 2, "{err}");
        let span = err.span.unwrap();
        assert_eq!((span.source.as_str(), span.line), ("b", line), "{content}");
    }
}
const EXAMPLE: &str = "component \"Public API\" as API\n[Worker] as W\ncomponent Store\nAPI --> W : submit\nW ..> Store : persist\nAPI --> W : retry\nW --> W : poll";
#[test]
fn component_geometry_reserves_icon_and_avoids_nodes() {
    for font in [4.0, 14.0, 48.0, 256.0] {
        let mut options = Options::default();
        options.presentation.font_size = font;
        let p = parse_with(&format!("{EXAMPLE}\nStore <.. API : skip\\nlabel"), options).unwrap();
        let ends: Vec<_> = components(&p)
            .links
            .iter()
            .map(|l| (l.from, l.to))
            .collect();
        let laid = p.layout(&BundledFont).unwrap();
        let scene = &laid.scenes()[0];
        let nodes = common::rects_with_role(scene, &["component"]);
        assert_eq!(nodes.len(), 3);
        common::assert_nodes_disjoint(&nodes);
        let routes = common::polylines(scene);
        for (route, (from, to)) in routes.iter().zip(&ends) {
            common::assert_route(&nodes, route, *from, *to);
        }
        assert_ne!(routes[0], routes[2], "parallel links coincide");
        assert!(common::loop_area(&routes[3]) > 100.0);
        for label in ["submit", "persist", "retry", "poll", "skip", "label"] {
            for b in common::text_bounds(scene, label) {
                common::assert_label_clear(&nodes, &b, 4.0);
            }
        }
        let icons = common::rects_with_role(scene, &["component-icon"]);
        assert_eq!(icons.len(), 9);
        for (node, label) in nodes.iter().zip(["Public API", "Worker", "Store"]) {
            let text = common::text_bounds(scene, label)[0];
            let mine: Vec<_> = icons
                .iter()
                .filter(|i| {
                    i.x >= node.x
                        && i.x + i.width <= node.x + node.width
                        && i.y >= node.y
                        && i.y < node.y + node.height
                })
                .collect();
            assert_eq!(mine.len(), 3, "{label}");
            for icon in mine {
                assert!(icon.y + icon.height <= node.y + node.height);
                assert!(
                    common::rect_gap_at_least(icon, &text, 4.0),
                    "icon covers {label}"
                );
            }
        }
        let dashed = scene
            .primitives()
            .iter()
            .filter(|p| matches!(p, Primitive::Polyline { dashed: true, .. }))
            .count();
        assert_eq!(dashed, 2);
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
fn custom_measurer_sizes_components_and_output_is_deterministic() {
    let p = parse("[Wide component]").unwrap().layout(&Wide).unwrap();
    let node = common::rects_with_role(&p.scenes()[0], &["component"])[0];
    assert!(node.width >= 20.0 * 14.0 + 40.0);
    let source = format!("@startuml\n{EXAMPLE}\nW --> Store : <b> & \"q\"\n@enduml");
    let a = render_svg(&source, &Options::default()).unwrap();
    let b = render_svg(&source, &Options::default()).unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
    let xml = std::str::from_utf8(&a[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    assert!(doc.descendants().any(|n| n.text() == Some("<b> & \"q\"")));
}
#[test]
fn component_declarations_require_quoted_display_and_identifier_alias() {
    for source in [
        "component Api as \"Worker\"\nWorker --> [W]",
        "component Foo as Bar",
        "component \"A\" as \"B\"",
        "component \"Quoted only\"",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
    }
}
#[test]
fn escaped_backslash_ends_bracket_label_but_escaped_bracket_does_not() {
    let p = parse("[A\\\\] --> [C]").unwrap();
    assert_eq!(nodes(components(&p))[0].1, "A\\");
    let err = parse("component X\n[a\\]b] --> [c]").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}
#[test]
fn decorated_compact_links_are_not_reinterpreted() {
    for arrow in ["--o", "..o", "-o"] {
        let err = parse(&format!("component Foo\ncomponent oBar\nFoo{arrow}Bar")).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{arrow}: {err}"
        );
    }
    let p =
        parse("component Foo\ncomponent oBar\nFoo -- oBar\nFooo --> Foo\ncomponent Fooo").unwrap();
    assert_eq!(components(&p).links.len(), 2);
}

#[test]
fn component_stereotype_is_stored() {
    let p = parse("component [Web] as web <<frontend>>\ncomponent api <<rest>>").unwrap();
    let c = components(&p);
    assert_eq!(c.nodes[0].stereotype.as_deref(), Some("frontend"));
    assert_eq!(c.nodes[0].label, "Web");
    assert_eq!(c.nodes[1].stereotype.as_deref(), Some("rest"));
}

#[test]
fn direction_sets_model_field() {
    let p = parse("left to right direction\n[A] --> [B]").unwrap();
    assert_eq!(components(&p).direction, GraphDirection::LeftToRight);
    let p = parse("[A] --> [B]").unwrap();
    assert_eq!(components(&p).direction, GraphDirection::TopToBottom);
}

#[test]
fn second_direction_statement_is_syntax() {
    let err = parse("left to right direction\ntop to bottom direction\n[A] --> [B]").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn unsupported_directions_stay_unsupported() {
    for direction in ["right to left direction", "bottom to top direction"] {
        let err = parse(&format!("{direction}\n[A] --> [B]")).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{direction}");
    }
}

#[test]
fn left_to_right_targets_have_larger_x() {
    let p = parse("left to right direction\n[A] --> [B]\n[B] --> [C]")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let nodes = common::rects_with_role(&p.scenes()[0], &["component"]);
    assert_eq!(nodes.len(), 3);
    assert!(nodes[1].x >= nodes[0].x + nodes[0].width);
    assert!(nodes[2].x >= nodes[1].x + nodes[1].width);
}

#[test]
fn note_targets_declared_node() {
    let p = parse("component A\ncomponent B\nA --> B\nnote right of B : hi\nnote left of A\nline one\ncomponent X\nend note")
        .unwrap();
    let Diagram::Component(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.notes.len(), 2);
    assert_eq!(c.notes[0].target, 1);
    assert_eq!(c.notes[0].side, GraphNoteSide::Right);
    assert_eq!(c.notes[0].text, "hi");
    assert_eq!(c.notes[1].target, 0);
    assert_eq!(c.notes[1].text, "line one\ncomponent X");
}

#[test]
fn note_on_unknown_alias_is_unknown_identifier() {
    let err = parse("component A\nnote left of Missing : x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
}

#[test]
fn note_box_clear_of_all_nodes_and_routes() {
    for dir in ["", "left to right direction\n"] {
        for side in ["left", "right", "top", "bottom"] {
            let p = parse(&format!(
                "{dir}component A\ncomponent B\ncomponent C\nA --> B\nB --> C\nnote {side} of B : a note on B"
            ))
            .unwrap()
            .layout(&BundledFont)
            .unwrap();
            common::assert_note_boxes_clear(&p.scenes()[0]);
        }
    }
}

#[test]
fn interface_declaration_is_interface_kind() {
    let p = parse(
        "component A\ninterface Api\ninterface \"Public API\" as Pub\n() \"Queue\" as Q\n() Z\nA --> Api\nA -- Pub\nQ .. A",
    )
    .unwrap();
    let c = components(&p);
    let kinds: Vec<_> = c.nodes.iter().map(|n| (n.alias.as_str(), n.kind)).collect();
    assert_eq!(
        kinds,
        vec![
            ("A", ComponentNodeKind::Component),
            ("Api", ComponentNodeKind::Interface),
            ("Pub", ComponentNodeKind::Interface),
            ("Q", ComponentNodeKind::Interface),
            ("Z", ComponentNodeKind::Interface),
        ]
    );
    assert_eq!(c.nodes[2].label, "Public API");
    assert_eq!(c.nodes[3].label, "Queue");
}

#[test]
fn interface_in_class_block_is_still_class() {
    let p = parse("interface Api\nclass Impl\nApi <|.. Impl").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Class(_)));
}

#[test]
fn interface_body_and_link_lollipops_are_unsupported() {
    for text in [
        "component A\ninterface Api {\n}",
        "component A\ninterface [Api]",
        "component A\n() Api {\n}",
        "component A\nA --() Api",
        "component A\n() Api\nA -- () Api",
    ] {
        let err = parse(text).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{text}");
    }
}

#[test]
fn lollipop_route_ends_on_circle_boundary() {
    let p = parse("component A\n() \"Api\" as I\nA --> I")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let circles: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::Ellipse { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(circles.len(), 1);
    let circle = circles[0];
    assert_eq!(circle.width, 24.0);
    assert_eq!(circle.height, 24.0);
    let (cx, cy, r) = (
        circle.x + circle.width / 2.0,
        circle.y + circle.height / 2.0,
        circle.width / 2.0,
    );
    let routes = common::polylines(scene);
    assert_eq!(routes.len(), 1);
    let end = *routes[0].last().unwrap();
    let distance = ((end.x - cx).powi(2) + (end.y - cy).powi(2)).sqrt();
    assert!(
        (distance - r).abs() < 1e-6,
        "route ends {distance} from centre"
    );
}

#[test]
fn component_records_package_membership() {
    let p =
        parse("package Core {\n[Parser]\ninterface Api\n}\n[Printer]\n[Parser] --> [Printer]\n")
            .unwrap();
    let c = components(&p);
    assert_eq!(c.packages.len(), 1);
    assert_eq!(c.packages[0].alias, "Core");
    assert_eq!(c.packages[0].label, "Core");
    let package_of = |alias: &str| c.nodes.iter().find(|n| n.alias == alias).unwrap().package;
    assert_eq!(package_of("Parser"), Some(0));
    assert_eq!(package_of("Api"), Some(0));
    assert_eq!(package_of("Printer"), None);
    assert_eq!(c.nodes[1].kind, ComponentNodeKind::Interface);
}

#[test]
fn nested_package_is_unsupported() {
    let err = parse("package A {\npackage B {\n[X]\n}\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn package_note_is_unsupported() {
    let err = parse("package A {\n[X]\nnote right of X : hi\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn unclosed_component_package_is_syntax() {
    let err = parse("package A {\n[X]").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn component_package_with_left_to_right_direction_is_unsupported() {
    let err = parse("left to right direction\npackage A {\n[X]\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn duplicate_component_package_is_duplicate_alias() {
    let err = parse("package A {\n[X]\n}\npackage A {\n[Y]\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::DuplicateAlias);
}

/// The component rectangle whose box contains the centre of the named label.
fn component_named(scene: &Scene, nodes: &[Bounds], name: &str) -> Bounds {
    let label = common::text_bounds(scene, name)[0];
    let (cx, cy) = (label.x + label.width / 2.0, label.y + label.height / 2.0);
    *nodes
        .iter()
        .find(|b| b.x <= cx && cx <= b.x + b.width && b.y <= cy && cy <= b.y + b.height)
        .unwrap_or_else(|| panic!("no component box holds label {name}"))
}

#[test]
#[ignore = "S2 component ranking dropped: examples/diagrams/components bends 17 -> 19; see docs/layout-quality.md"]
fn reversed_link_ranks_written_left_first() {
    // PlantUML 1.2026.10 draws Parent above Child for this input, although Child is declared
    // first. The arrowhead still points at Parent (the written left-hand name).
    let p = parse("[Child]\n[Parent]\n[Parent] <-- [Child]").unwrap();
    let ends: Vec<_> = components(&p)
        .links
        .iter()
        .map(|l| (l.from, l.to))
        .collect();
    assert_eq!(ends, [(0, 1)], "semantic direction stays Child -> Parent");
    let laid = p.layout(&BundledFont).unwrap();
    let scene = &laid.scenes()[0];
    let nodes = common::rects_with_role(scene, &["component"]);
    let parent_box = component_named(scene, &nodes, "Parent");
    let child_box = component_named(scene, &nodes, "Child");
    assert!(
        parent_box.y + parent_box.height <= child_box.y,
        "Parent {parent_box:?} must rank above Child {child_box:?}"
    );
    let tips = common::arrow_tips(scene);
    assert_eq!(tips.len(), 1, "one arrowhead: {tips:?}");
    assert!(
        common::on_boundary(&parent_box, tips[0]),
        "arrowhead {:?} must sit on Parent's border {parent_box:?}",
        tips[0]
    );
}

/// Single-dash arrows are aliases of their double-dash forms: same model, same SVG bytes.
#[test]
fn single_dash_links_have_the_double_dash_meaning() {
    for (decls, body) in [
        ("component A\ncomponent B\n", "A {} B : go"),
        ("", "[A] {} [B] : go"),
        ("component X\n", "X {} [Y] : go"),
    ] {
        for (single, double) in [("->", "-->"), ("<-", "<--"), ("-", "--")] {
            let text = |arrow: &str| format!("{decls}{}", body.replacen("{}", arrow, 1));
            let s = parse(&text(single)).unwrap();
            let d = parse(&text(double)).unwrap();
            assert_eq!(
                common::model_without_spans(&s.diagrams()[0].model),
                common::model_without_spans(&d.diagrams()[0].model),
                "{single} must match {double} in {body}"
            );
            let svg =
                |arrow: &str| common::svg_bytes(&format!("@startuml\n{}\n@enduml", text(arrow)));
            assert_eq!(svg(single), svg(double), "{single} SVG must match {double}");
        }
    }
}
