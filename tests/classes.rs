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
fn class_rects(scene: &Scene) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, role, .. } if role == "class" => Some(*bounds),
            _ => None,
        })
        .collect()
}
fn on_boundary(b: &Bounds, p: Point) -> bool {
    let e = 0.01;
    let inside_x = p.x >= b.x - e && p.x <= b.x + b.width + e;
    let inside_y = p.y >= b.y - e && p.y <= b.y + b.height + e;
    (inside_x && ((p.y - b.y).abs() < e || (p.y - b.y - b.height).abs() < e))
        || (inside_y && ((p.x - b.x).abs() < e || (p.x - b.x - b.width).abs() < e))
}
fn touched(rects: &[Bounds], p: Point) -> Vec<usize> {
    (0..rects.len())
        .filter(|i| on_boundary(&rects[*i], p))
        .collect()
}
#[test]
fn class_geometry_extraction_preserves_semantics() {
    let body = "class A\nclass B\nclass C\nclass Alone\nA --> B: assoc\nA ..> C: dep\nB <|-- C: inherit\nA <|.. C: realize\nA \"1\" -- \"2\" C: plain\nA \"one\" *-- \"many\" B: owns\nA o-- C: holds\nC --> A: back";
    let p = parse(body).unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(c.nodes.len(), 4);
    let expected = [
        (0, 1, RelationKind::Association),
        (0, 2, RelationKind::Dependency),
        (2, 1, RelationKind::Inheritance),
        (2, 0, RelationKind::Realization),
        (0, 2, RelationKind::Undirected),
        (0, 1, RelationKind::Composition),
        (0, 2, RelationKind::Aggregation),
        (2, 0, RelationKind::Association),
    ];
    for (r, (from, to, kind)) in c.relations.iter().zip(expected) {
        assert_eq!((r.from, r.to, r.kind), (from, to, kind));
    }
    assert_eq!(
        (
            c.relations[4].from_cardinality.as_deref(),
            c.relations[4].to_cardinality.as_deref()
        ),
        (Some("1"), Some("2"))
    );
    let laid = p.layout(&BundledFont).unwrap();
    let scene = &laid.scenes()[0];
    let rects = class_rects(scene);
    assert_eq!(rects.len(), 4);
    let palette = Presentation::default();
    let mut filled_heads = Vec::new();
    let mut hollow_heads = Vec::new();
    let mut diamonds = Vec::new();
    let mut dashed = 0;
    for primitive in scene.primitives() {
        match primitive {
            Primitive::Polygon { points, fill } if points.len() == 3 => {
                let nodes = touched(&rects, points[0]);
                assert_eq!(nodes.len(), 1, "arrow tip must touch one node");
                if *fill == palette.line_color {
                    filled_heads.push(nodes[0]);
                } else {
                    hollow_heads.push(nodes[0]);
                }
            }
            Primitive::Polygon { points, fill } if points.len() == 4 => {
                diamonds.push((touched(&rects, points[0]), *fill == palette.line_color));
            }
            Primitive::Polyline { dashed: true, .. } => dashed += 1,
            _ => {}
        }
    }
    filled_heads.sort();
    hollow_heads.sort();
    assert_eq!(filled_heads, vec![0, 1, 2]);
    assert_eq!(hollow_heads, vec![0, 1]);
    diamonds.sort_by_key(|d| !d.1);
    assert_eq!(diamonds, vec![(vec![0], true), (vec![0], false)]);
    assert_eq!(dashed, 2);
    for text in [
        "assoc", "dep", "inherit", "realize", "plain", "owns", "holds", "back", "one", "many", "1",
        "2", "Alone",
    ] {
        assert!(
            scene
                .primitives()
                .iter()
                .any(|p| matches!(p, Primitive::Text { text: t, .. } if t == text)),
            "{text}"
        );
    }
    let source = format!("@startuml\n{body}\n@enduml");
    assert_eq!(
        render_svg(&source, &Options::default()).unwrap()[0].bytes,
        render_svg(&source, &Options::default()).unwrap()[0].bytes
    );
}
mod common;
fn class_scene(body: &str, font: f64) -> (Pipeline<LaidOut>, Vec<(usize, usize)>) {
    let mut options = Options::default();
    options.presentation.font_size = font;
    let p = Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{body}\n@enduml"),
        )],
        options,
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("family")
    };
    let ends = c.relations.iter().map(|r| (r.from, r.to)).collect();
    (p.layout(&BundledFont).unwrap(), ends)
}
/// Assert every relation route and listed label against all class envelopes.
fn check_class_geometry(body: &str, font: f64, labels: &[&str]) -> Vec<Vec<Point>> {
    let (p, ends) = class_scene(body, font);
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    common::assert_nodes_disjoint(&nodes);
    let routes: Vec<_> = common::polylines(scene)
        .into_iter()
        .take(ends.len())
        .collect();
    for (route, (from, to)) in routes.iter().zip(&ends) {
        common::assert_route(&nodes, route, *from, *to);
    }
    for label in labels {
        let found = common::text_bounds(scene, label);
        assert!(!found.is_empty(), "missing {label}");
        for b in found {
            common::assert_label_clear(&nodes, &b, 4.0);
        }
    }
    routes
}
#[test]
fn rank_skipping_routes_avoid_intermediate_nodes() {
    for font in [4.0, 14.0, 48.0] {
        check_class_geometry(
            "class A\nclass B\nclass C\nclass Wide {\n+a very wide member that spans the row\n}\nA --> B: ab\nB --> C: bc\nA --> C: skip\nA --> Wide\nWide --> C",
            font,
            &["ab", "bc", "skip"],
        );
    }
}
#[test]
fn uneven_rows_keep_routes_in_reserved_gaps() {
    check_class_geometry(
        "class A {\n+one\n+two\n+three\n+four\n+five\n+six\n}\nclass B\nclass C\nclass D\nA --> D: tall\nB --> C: short\nB --> D: across",
        14.0,
        &["tall", "short", "across"],
    );
}
#[test]
fn parallel_and_reverse_edges_have_distinct_tracks() {
    let routes = check_class_geometry(
        "class A\nclass B\nA --> B: first\nA --> B: second\nA --> B: third\nB --> A: reverse\nA --> A: self",
        14.0,
        &["first", "second", "third", "reverse", "self"],
    );
    for (i, a) in routes.iter().enumerate() {
        for b in &routes[i + 1..] {
            assert_ne!(a, b, "parallel routes coincide");
        }
    }
    assert!(common::loop_area(&routes[4]) > 100.0);
    let (p, _) = class_scene(
        "class A\nclass B\nA --> B: first\nA --> B: second\nA --> B: third\nB --> A: reverse",
        14.0,
    );
    let labels: Vec<_> = ["first", "second", "third", "reverse"]
        .iter()
        .flat_map(|l| common::text_bounds(&p.scenes()[0], l))
        .collect();
    for (i, a) in labels.iter().enumerate() {
        for b in &labels[i + 1..] {
            assert!(common::rect_gap_at_least(a, b, 0.0), "labels overlap");
        }
    }
}
#[test]
fn large_labels_and_cardinalities_stay_outside_nodes() {
    for font in [4.0, 14.0, 48.0, 256.0] {
        check_class_geometry(
            "class A {\n+member\n}\nclass B\nclass C\nA \"1\\nfirst\" --> \"many\\nrows\" B: owns\\nitems\nB \"x\" *-- \"y\" C: holds\nC --> A: back\\nlink\nA \"s\" --> \"t\" A: self",
            font,
            &[
                "owns", "items", "holds", "back", "link", "first", "rows", "x", "y", "s", "t",
            ],
        );
    }
}
#[test]
fn oversized_graph_labels_report_resource_limit() {
    let mut options = Options::default();
    options.presentation.font_size = 256.0;
    options.limits.dimension = 2000.0;
    let label = "wide ".repeat(20);
    let err = Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\nclass A\nclass B\nA --> B: {label}\n@enduml"),
        )],
        options,
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap()
    .layout(&BundledFont)
    .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}
#[test]
fn endpoint_labels_clear_decorations_and_each_other() {
    let cases = [
        "class Parent\nParent \"many many many many\" *-- \"1\" ChildA\nParent \"many many many many\" *-- \"1\" ChildB\nParent \"zero or more items\" o-- \"1..*\" ChildC",
        "class A\nclass B\nA \"1\" --> \"2\" B\nA \"3\" --> \"4\" B\nB \"5\" *-- \"6\" A",
        "class A\nA \"x\" --> \"y\" A: self\nA \"p\" --> \"q\" A",
    ];
    for body in cases {
        for font in [4.0, 14.0, 48.0, 256.0] {
            let (p, _) = class_scene(body, font);
            let scene = &p.scenes()[0];
            let decorations: Vec<_> = scene
                .primitives()
                .iter()
                .filter(|p| matches!(p, Primitive::Polygon { .. }))
                .map(Primitive::bounds)
                .collect();
            let names = ["Parent", "ChildA", "ChildB", "ChildC", "A", "B", "self"];
            let labels: Vec<_> = scene
                .primitives()
                .iter()
                .filter(|p| matches!(p, Primitive::Text { text, .. } if !names.contains(&text.as_str())))
                .map(Primitive::bounds)
                .collect();
            assert!(!labels.is_empty());
            for (i, l) in labels.iter().enumerate() {
                for d in &decorations {
                    assert!(
                        common::rect_gap_at_least(l, d, 0.0),
                        "font {font}: endpoint label {l:?} covers decoration {d:?} in {body}"
                    );
                }
                for o in &labels[i + 1..] {
                    assert!(
                        common::rect_gap_at_least(l, o, 0.0),
                        "font {font}: endpoint labels overlap {l:?} {o:?} in {body}"
                    );
                }
            }
        }
    }
}
fn distinct_rows(nodes: &[Bounds]) -> usize {
    let mut ys: Vec<i64> = nodes.iter().map(|b| (b.y * 100.0) as i64).collect();
    ys.sort();
    ys.dedup();
    ys.len()
}
#[test]
fn simple_cycle_uses_ten_distinct_ranks() {
    let mut body: String = (0..10).map(|i| format!("class N{i}\n")).collect();
    for i in 0..10 {
        body.push_str(&format!("N{i} --> N{}\n", (i + 1) % 10));
    }
    let (p, _) = class_scene(&body, 14.0);
    let nodes = common::rects_with_role(&p.scenes()[0], &["class"]);
    assert_eq!(distinct_rows(&nodes), 10);
    let mut big: String = (0..100).map(|i| format!("class N{i}\n")).collect();
    for i in 0..100 {
        big.push_str(&format!("N{i} --> N{}\n", (i + 1) % 100));
    }
    let (p, _) = class_scene(&big, 14.0);
    assert_eq!(
        distinct_rows(&common::rects_with_role(&p.scenes()[0], &["class"])),
        100
    );
}
#[test]
fn ranking_does_not_reverse_semantic_edges() {
    let body = "class A\nclass B\nclass C\nclass Alone\nA \"1\" *-- \"many\" B : owns\nB --> C : next\nC --> A : back\nC --|> A\nA --> A : self\nB --> C : again\nC ..> B : opposite";
    let source = format!("@startuml\n{body}\n@enduml");
    assert_eq!(
        render_svg(&source, &Options::default()).unwrap()[0].bytes,
        render_svg(&source, &Options::default()).unwrap()[0].bytes
    );
    let (p, ends) = class_scene(body, 14.0);
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    assert_eq!(distinct_rows(&nodes[..3]), 3, "cycle spread across ranks");
    let routes = common::polylines(scene);
    for (route, (from, to)) in routes.iter().zip(&ends) {
        common::assert_route(&nodes, route, *from, *to);
    }
    // Heads sit at semantic targets: B->C twice, C->A, C-|>A, A->A, C..>B.
    let mut tips: Vec<_> = common::arrow_tips(scene)
        .into_iter()
        .map(|t| (0..4).find(|i| common::on_boundary(&nodes[*i], t)).unwrap())
        .collect();
    tips.sort();
    assert_eq!(tips, vec![0, 0, 0, 1, 2, 2]);
    // The composition diamond stays at owner A, cardinality "1" near A and "many" near B.
    let diamond = scene
        .primitives()
        .iter()
        .find_map(|p| match p {
            Primitive::Polygon { points, .. } if points.len() == 4 => Some(points[0]),
            _ => None,
        })
        .unwrap();
    assert!(common::on_boundary(&nodes[0], diamond));
    let near = |label: &str, node: &Bounds| {
        let b = common::text_bounds(scene, label)[0];
        let dy = (b.y - (node.y + node.height))
            .abs()
            .min((b.y + b.height - node.y).abs());
        dy < 60.0
    };
    assert!(near("1", &nodes[0]) && near("many", &nodes[1]));
    common::assert_labels_disjoint_and_clear(scene, &nodes, None);
}
#[test]
fn feedback_edges_exercise_upward_adjacent_and_skip_routes() {
    let cases = [
        // Two-node cycle: B -> A is an upward adjacent route; parallel feedback edges.
        "class A\nclass B\nA \"1\\nx\" --> \"2\" B : down\\nlabel\nB \"3\" --> \"4\\ny\" A : up one\nB --> A : up two",
        // Three-node cycle: C -> A skips B upward.
        "class A\nclass B\nclass C\nA --> B : ab\nB --> C : bc\nC \"c\" *-- \"a\" A : skip up\nC --> A : parallel",
    ];
    for (case, body) in cases.iter().enumerate() {
        for font in [4.0, 14.0, 48.0, 256.0] {
            let (p, ends) = class_scene(body, font);
            let scene = &p.scenes()[0];
            let nodes = common::rects_with_role(scene, &["class"]);
            let routes: Vec<_> = common::polylines(scene)
                .into_iter()
                .take(ends.len())
                .collect();
            let mut upward = 0;
            for (route, (from, to)) in routes.iter().zip(&ends) {
                common::assert_route(&nodes, route, *from, *to);
                let rows = (nodes[*from].y - nodes[*to].y).abs() > 1.0;
                if nodes[*from].y > nodes[*to].y && rows {
                    upward += 1;
                }
            }
            assert!(upward >= 2, "case {case} font {font}: no upward routes");
            for (i, a) in routes.iter().enumerate() {
                for b in &routes[i + 1..] {
                    assert_ne!(a, b);
                }
            }
            if case == 1 {
                let skipped = ends.iter().any(|(f, t)| {
                    nodes[*f].y > nodes[*t].y && {
                        let (lo, hi) = (nodes[*t].y, nodes[*f].y);
                        nodes.iter().any(|n| n.y > lo + 1.0 && n.y < hi - 1.0)
                    }
                });
                assert!(skipped, "font {font}: no upward skip route");
            }
            common::assert_labels_disjoint_and_clear(scene, &nodes, None);
        }
    }
}
/// Distinct x positions of vertical route segments left of every node.
fn left_lanes(scene: &Scene, nodes: &[Bounds]) -> Vec<i64> {
    let left = nodes.iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
    let mut xs: Vec<i64> = common::polylines(scene)
        .iter()
        .flat_map(|r| r.windows(2).map(|s| (s[0], s[1])).collect::<Vec<_>>())
        .filter(|(a, b)| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 0.01 && a.x < left)
        .map(|(a, _)| (a.x * 100.0) as i64)
        .collect();
    xs.sort();
    xs.dedup();
    xs
}
/// Distinct x positions of vertical route segments left or right of every node.
fn exterior_lanes(scene: &Scene, nodes: &[Bounds]) -> Vec<i64> {
    let left = nodes.iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
    let right = nodes
        .iter()
        .map(|b| b.x + b.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut xs: Vec<i64> = common::polylines(scene)
        .iter()
        .flat_map(|r| r.windows(2).map(|s| (s[0], s[1])).collect::<Vec<_>>())
        .filter(|(a, b)| (a.x - b.x).abs() < 0.01 && (a.y - b.y).abs() > 0.01)
        .filter(|(a, _)| a.x < left || a.x > right)
        .map(|(a, _)| (a.x * 100.0) as i64)
        .collect();
    xs.sort();
    xs.dedup();
    xs
}
fn chain_with(skips: &[(usize, usize)]) -> String {
    let mut body: String = (0..10).map(|i| format!("class N{i}\n")).collect();
    for i in 0..9 {
        body.push_str(&format!("N{i} --> N{}\n", i + 1));
    }
    for (a, b) in skips {
        body.push_str(&format!("N{a} --> N{b} : skip{a}\n"));
    }
    body
}
#[test]
fn disjoint_detours_reuse_one_lane() {
    let body = chain_with(&[(0, 2), (2, 4), (4, 6), (6, 8)]);
    let (p, ends) = class_scene(&body, 14.0);
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    for (route, (from, to)) in common::polylines(scene).iter().zip(&ends) {
        common::assert_route(&nodes, route, *from, *to);
    }
    assert_eq!(left_lanes(scene, &nodes).len(), 1);
    // One reserved lane: nodes start one lane plus margin from the origin, not four lanes.
    let left = nodes.iter().map(|b| b.x).fold(f64::INFINITY, f64::min);
    assert!(
        left < 35.0 + 2.0 * 14.0 + 20.0,
        "outer width still reserves {left}"
    );
    common::assert_labels_disjoint_and_clear(scene, &nodes, None);
}
#[test]
fn touching_or_overlapping_intervals_keep_distinct_lanes() {
    for (skips, lanes) in [(vec![(0, 3), (2, 5)], 2), (vec![(0, 4), (1, 5), (2, 6)], 3)] {
        let body = chain_with(&skips);
        let (p, ends) = class_scene(&body, 14.0);
        let scene = &p.scenes()[0];
        let nodes = common::rects_with_role(scene, &["class"]);
        for (route, (from, to)) in common::polylines(scene).iter().zip(&ends) {
            common::assert_route(&nodes, route, *from, *to);
        }
        // Interleaving detours may take opposite sides; every detour keeps its own lane.
        assert_eq!(exterior_lanes(scene, &nodes).len(), lanes, "{skips:?}");
        common::assert_labels_disjoint_and_clear(scene, &nodes, None);
    }
}
#[test]
fn parallel_and_opposite_detours_remain_distinct() {
    let body = chain_with(&[(0, 3), (0, 3), (3, 0), (5, 8), (8, 5)]);
    let (p, ends) = class_scene(&body, 14.0);
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    let routes: Vec<_> = common::polylines(scene)
        .into_iter()
        .take(ends.len())
        .collect();
    for (route, (from, to)) in routes.iter().zip(&ends) {
        common::assert_route(&nodes, route, *from, *to);
    }
    for (i, a) in routes.iter().enumerate() {
        for b in &routes[i + 1..] {
            assert_ne!(a, b);
        }
    }
    common::assert_labels_disjoint_and_clear(scene, &nodes, None);
}

#[test]
fn class_stereotype_is_stored() {
    let p = parse("class A <<x>>\nclass B <<service>> {\n+m: <<literal>>\n}\nA --> B").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.nodes[0].stereotype.as_deref(), Some("x"));
    assert_eq!(c.nodes[1].stereotype.as_deref(), Some("service"));
    assert_eq!(c.nodes[1].members, vec!["+m: <<literal>>"]);
    assert_eq!(c.nodes[0].label, "A");
}

#[test]
fn second_stereotype_is_unsupported() {
    let err = parse("class A <<x>> <<y>>").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

fn laid_out(text: &str) -> Pipeline<LaidOut> {
    Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{text}\n@enduml"),
        )],
        Options::default(),
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap()
    .layout(&BundledFont)
    .unwrap()
}

#[test]
fn abstract_class_sets_kind() {
    let p = parse("abstract class A {\n+m()\n}\nclass B\nA <|-- B").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.nodes[0].kind, ClassKind::AbstractClass);
    assert_eq!(c.nodes[0].members, vec!["+m()"]);
    assert_eq!(c.nodes[1].kind, ClassKind::Class);
}

#[test]
fn abstract_name_is_italic_and_plain_class_is_not() {
    let p = laid_out("abstract class A\nclass B");
    let styles: Vec<_> = p.scenes()[0]
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::Text { text, style, .. } if text == "A" || text == "B" => {
                Some((text.clone(), style.style))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        styles,
        vec![
            ("A".to_string(), FontStyle::Italic),
            ("B".to_string(), FontStyle::Normal)
        ]
    );
}

#[test]
fn enum_declaration_keeps_members_in_order() {
    let p = parse("enum Color {\nRED\nGREEN\nBLUE\n}\nclass X\nColor --> X").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.nodes[0].kind, ClassKind::Enum);
    assert_eq!(c.nodes[0].members, vec!["RED", "GREEN", "BLUE"]);
    assert_eq!(c.nodes[0].stereotype, None);
}

#[test]
fn annotation_sets_kind_and_annotation_caption() {
    let p = parse("annotation Entity\nclass A\nA .. Entity").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.nodes[0].kind, ClassKind::Annotation);
    assert_eq!(c.nodes[0].stereotype.as_deref(), Some("annotation"));
}

#[test]
fn lone_class_kind_declarations_select_the_class_family() {
    for (source, kind) in [
        ("abstract class A", ClassKind::AbstractClass),
        ("enum E {\nX\n}", ClassKind::Enum),
        ("annotation A", ClassKind::Annotation),
    ] {
        let p = parse(source).unwrap_or_else(|e| panic!("{source}: {}", e.message));
        let Diagram::Class(c) = &p.diagrams()[0].model else {
            panic!("wrong family for {source}")
        };
        assert_eq!(c.nodes[0].kind, kind, "{source}");
    }
}

#[test]
fn dotted_association_is_undirected_and_dashed() {
    let source = "class A\nclass B\n A \"1\" .. \"*\" B : owns";
    let p = parse(source).unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.relations[0].kind, RelationKind::DashedUndirected);
    assert_eq!((c.relations[0].from, c.relations[0].to), (0, 1));
    assert_eq!(c.relations[0].label, "owns");
    let svg = render_svg(
        &format!("@startuml\n{source}\n@enduml"),
        &Options::default(),
    )
    .unwrap();
    let xml = String::from_utf8_lossy(&svg[0].bytes);
    assert_eq!(xml.matches("stroke-dasharray").count(), 1);
}

#[test]
fn generic_class_is_unsupported() {
    let err = parse("class X<T>").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn decorated_dotted_link_is_unsupported() {
    for text in ["class A\nclass B\nA *.. B", "class A\nclass B\nA ..o B"] {
        let err = parse(text).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{text}");
    }
}

#[test]
fn direction_sets_model_field() {
    let p = parse("left to right direction\nclass A\nclass B\nA --> B").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.direction, GraphDirection::LeftToRight);
    let p = parse("top to bottom direction\nclass A\nclass B\nA --> B").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.direction, GraphDirection::TopToBottom);
    let p = parse("class A\nclass B\nA --> B").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.direction, GraphDirection::TopToBottom);
}

#[test]
fn second_direction_statement_is_syntax() {
    let err = parse("left to right direction\ntop to bottom direction\nclass A\nclass B\nA --> B")
        .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn unsupported_directions_stay_unsupported() {
    for direction in ["right to left direction", "bottom to top direction"] {
        let err = parse(&format!("{direction}\nclass A\nclass B\nA --> B")).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{direction}");
    }
}

#[test]
fn left_to_right_targets_have_larger_x() {
    let p = parse("left to right direction\nclass A\nclass B\nclass C\nA --> B\nB --> C")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let nodes = class_rects(&p.scenes()[0]);
    assert_eq!(nodes.len(), 3);
    assert!(nodes[1].x >= nodes[0].x + nodes[0].width);
    assert!(nodes[2].x >= nodes[1].x + nodes[1].width);
}

#[test]
fn note_targets_declared_node() {
    let p = parse("class A\nclass B\nA --> B\nnote right of B : hi\nnote left of A\nline one\nclass X\nend note")
        .unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.notes.len(), 2);
    assert_eq!(c.notes[0].target, 1);
    assert_eq!(c.notes[0].side, GraphNoteSide::Right);
    assert_eq!(c.notes[0].text, "hi");
    assert_eq!(c.notes[1].target, 0);
    assert_eq!(c.notes[1].side, GraphNoteSide::Left);
    assert_eq!(c.notes[1].text, "line one\nclass X");
}

#[test]
fn note_on_unknown_alias_is_unknown_identifier() {
    let err = parse("class A\nnote left of Missing : x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
}

#[test]
fn note_box_clear_of_all_nodes_and_routes() {
    for dir in ["", "left to right direction\n"] {
        for side in ["left", "right", "top", "bottom"] {
            let p = parse(&format!(
                "{dir}class A\nclass B\nclass C\nA --> B\nB --> C\nnote {side} of B : a note on B"
            ))
            .unwrap()
            .layout(&BundledFont)
            .unwrap();
            common::assert_note_boxes_clear(&p.scenes()[0]);
        }
    }
}

#[test]
fn class_records_innermost_package() {
    let p = parse(
        "package A {\nclass X\npackage \"Inner Part\" as B {\nclass Y\n}\n}\nnamespace N {\nclass W\n}\nclass Z\nX --> Y\nY --> Z",
    )
    .unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(c.packages.len(), 3);
    assert_eq!(c.packages[0].alias, "A");
    assert_eq!(c.packages[0].parent, None);
    assert_eq!(c.packages[1].alias, "B");
    assert_eq!(c.packages[1].label, "Inner Part");
    assert_eq!(c.packages[1].parent, Some(0));
    assert_eq!(c.packages[2].alias, "N");
    assert_eq!(c.packages[2].parent, None);
    let package_of = |alias: &str| {
        c.nodes
            .iter()
            .find(|n| n.alias == alias)
            .unwrap_or_else(|| panic!("no class {alias}"))
            .package
    };
    assert_eq!(package_of("X"), Some(0));
    assert_eq!(package_of("Y"), Some(1));
    assert_eq!(package_of("W"), Some(2));
    assert_eq!(package_of("Z"), None);
    assert_eq!(c.relations.len(), 2);
    assert_eq!(c.relations[0].from, package_of_index(c, "X"));
    assert_eq!(c.relations[0].to, package_of_index(c, "Y"));
}

fn package_of_index(c: &ClassDiagram, alias: &str) -> usize {
    c.nodes.iter().position(|n| n.alias == alias).unwrap()
}

#[test]
fn package_relation_is_unsupported() {
    let err = parse("package A {\nclass X\n}\nclass Y\nA --> Y").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn package_note_is_unsupported() {
    let err = parse("package A {\nclass X\nnote right of X : hi\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn unclosed_package_is_syntax() {
    let err = parse("package A {\nclass X").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn package_with_left_to_right_direction_is_unsupported() {
    let err = parse("left to right direction\npackage A {\nclass X\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

/// The class rectangle whose box contains the centre of the named label.
fn class_named(scene: &Scene, nodes: &[Bounds], name: &str) -> Bounds {
    let label = common::text_bounds(scene, name)[0];
    let (cx, cy) = (label.x + label.width / 2.0, label.y + label.height / 2.0);
    *nodes
        .iter()
        .find(|b| b.x <= cx && cx <= b.x + b.width && b.y <= cy && cy <= b.y + b.height)
        .unwrap_or_else(|| panic!("no class box holds label {name}"))
}

#[test]
fn written_parent_ranks_above_child() {
    // PlantUML 1.2026.10 draws Parent at y=12 and Child at y=96 for this input.
    let p = laid_out("class Parent\nclass Child\nParent <|-- Child");
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    let parent = class_named(scene, &nodes, "Parent");
    let child = class_named(scene, &nodes, "Child");
    assert!(
        parent.y + parent.height <= child.y,
        "Parent {parent:?} must rank above Child {child:?}"
    );
    let tips = common::arrow_tips(scene);
    assert_eq!(tips.len(), 1, "one inheritance triangle: {tips:?}");
    assert!(
        common::on_boundary(&parent, tips[0]),
        "triangle tip {:?} must sit on Parent's border {parent:?}",
        tips[0]
    );
}

/// PlantUML 1.2026.10 puts the boxes 36 apart for one unlabelled relation (Parent bottom at y=60,
/// Child top at y=96).
#[test]
fn two_class_rank_gap_matches_plantuml() {
    let p = laid_out("class Parent\nclass Child\nParent <|-- Child");
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    let parent = class_named(scene, &nodes, "Parent");
    let child = class_named(scene, &nodes, "Child");
    let gap = child.y - (parent.y + parent.height);
    assert!(
        (gap - 36.0).abs() <= 3.0,
        "rank gap {gap} must be within 3 of PlantUML's 36"
    );
}

#[test]
fn trailing_inheritance_ranks_written_left_first() {
    // PlantUML 1.2026.10 draws Child at y=12 and Parent at y=96 for this input: the
    // left-hand name ranks first even when the arrow is written after it.
    let p = laid_out("class Parent\nclass Child\nChild --|> Parent");
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    let parent = class_named(scene, &nodes, "Parent");
    let child = class_named(scene, &nodes, "Child");
    assert!(
        child.y + child.height <= parent.y,
        "Child {child:?} must rank above Parent {parent:?}"
    );
    let tips = common::arrow_tips(scene);
    assert_eq!(tips.len(), 1, "one inheritance triangle: {tips:?}");
    assert!(common::on_boundary(&parent, tips[0]));
}

/// Single-dash arrows are aliases of their double-dash forms: same model, same SVG bytes.
#[test]
fn single_dash_relations_have_the_double_dash_meaning() {
    for (single, double) in [
        ("->", "-->"),
        ("<-", "<--"),
        ("<|-", "<|--"),
        ("-|>", "--|>"),
        ("-", "--"),
        ("*-", "*--"),
        ("-*", "--*"),
        ("o-", "o--"),
        ("-o", "--o"),
    ] {
        let s = parse(&format!("class A\nclass B\nA {single} B : go")).unwrap();
        let d = parse(&format!("class A\nclass B\nA {double} B : go")).unwrap();
        assert_eq!(
            common::model_without_spans(&s.diagrams()[0].model),
            common::model_without_spans(&d.diagrams()[0].model),
            "{single} must match {double}"
        );
        let svg = |arrow: &str| {
            common::svg_bytes(&format!(
                "@startuml\nclass A\nclass B\nA {arrow} B : go\n@enduml"
            ))
        };
        assert_eq!(svg(single), svg(double), "{single} SVG must match {double}");
    }
    let p = parse("class A\nclass B\nA <|- B").unwrap();
    let Diagram::Class(c) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(c.relations[0].kind, RelationKind::Inheritance);
    assert_eq!((c.relations[0].from, c.relations[0].to), (1, 0));
}

#[test]
fn single_dash_arrows_without_spaces_keep_the_class_names() {
    for arrow in ["->", "<-", "-|>", "-", "*-"] {
        let p = parse(&format!("class Foo\nclass Bar\nFoo{arrow}Bar")).unwrap();
        let Diagram::Class(c) = &p.diagrams()[0].model else {
            panic!("family")
        };
        assert_eq!(c.nodes.len(), 2, "{arrow}");
        assert_eq!(c.relations.len(), 1, "{arrow}");
    }
}

/// Centre of a bounds rectangle.
fn centre_of(b: &Bounds) -> (f64, f64) {
    (b.x + b.width / 2.0, b.y + b.height / 2.0)
}

/// Kind circles: 22-unit ellipses holding a single-letter text at their centre.
fn kind_circles(scene: &Scene) -> Vec<(Bounds, String)> {
    let prims = scene.primitives();
    prims
        .iter()
        .filter_map(|p| match p {
            Primitive::Ellipse { bounds, .. }
                if (bounds.width - 22.0).abs() < 0.5 && (bounds.height - 22.0).abs() < 0.5 =>
            {
                let (cx, cy) = centre_of(bounds);
                let letter = prims.iter().find_map(|q| match q {
                    Primitive::Text { text, .. } if text.chars().count() == 1 => {
                        let (tx, ty) = centre_of(&q.bounds());
                        ((tx - cx).abs() <= 1.0 && (ty - cy).abs() <= 1.0).then(|| text.clone())
                    }
                    _ => None,
                })?;
                Some((*bounds, letter))
            }
            _ => None,
        })
        .collect()
}

/// Text bounds of a drawn member row, asserting it is drawn exactly once.
fn row_text(scene: &Scene, text: &str) -> Bounds {
    let found = common::text_bounds(scene, text);
    assert_eq!(
        found.len(),
        1,
        "member {text:?} drawn {} times",
        found.len()
    );
    found[0]
}

#[test]
#[ignore = "kind circles are not shipped: the 22-unit header growth moves a route in cyclic-classes and its label is crossed by its own route; see docs/comparison-analysis.md finding 3c"]
fn declared_kinds_draw_plantuml_kind_circles() {
    // Jar 1.2026.10: r=11 circle at 14 units inside the box (our member pad), name 3 units after
    // the circle's right edge, and the interface `«interface»` caption is replaced by the circle.
    let p = laid_out("class Alpha\ninterface Beta\nabstract class Gamma\nenum Delta {\nRED\n}");
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    assert_eq!(nodes.len(), 4);
    for (name, letter) in [
        ("Alpha", "C"),
        ("Beta", "I"),
        ("Gamma", "A"),
        ("Delta", "E"),
    ] {
        let node = class_named(scene, &nodes, name);
        let circle = kind_circles(scene)
            .into_iter()
            .find(|(b, l)| {
                l == letter && centre_of(b).0 > node.x && centre_of(b).0 < node.x + node.width
            })
            .unwrap_or_else(|| panic!("{name} has no {letter} kind circle"));
        let (circle_bounds, _) = circle;
        assert!(
            circle_bounds.x >= node.x && circle_bounds.y >= node.y,
            "{name} circle {circle_bounds:?} leaves node {node:?}"
        );
        assert!(
            (circle_bounds.x - node.x - 14.0).abs() <= 0.5,
            "{name} circle left at {} from box",
            circle_bounds.x - node.x
        );
        let label = row_text(scene, name);
        let gap = label.x - (circle_bounds.x + circle_bounds.width);
        assert!((gap - 3.0).abs() <= 0.5, "{name} name gap {gap}");
    }
    assert!(common::text_bounds(scene, "«interface»").is_empty());
}

#[test]
fn visibility_prefixes_become_icons_in_a_shared_column() {
    // Jar 1.2026.10: the icon is centred 5 units into the member column (ours: pad 14, so 19),
    // the text starts 9 units after the icon centre, and the whole compartment shares that text
    // column once any member carries a sign. Fields are outlined; methods are filled.
    let p = laid_out("class Alpha {\n+pub() : int\n-priv : int\n#prot\n~pkg()\nplain\n}");
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    let node = class_named(scene, &nodes, "Alpha");
    for literal in ["+pub() : int", "-priv : int", "#prot", "~pkg()"] {
        assert!(
            common::text_bounds(scene, literal).is_empty(),
            "{literal} kept its sign"
        );
    }
    let plain = row_text(scene, "plain");
    let text_column = node.x + 28.0;
    assert!(
        (plain.x - text_column).abs() <= 0.5,
        "plain row at {}",
        plain.x - node.x
    );
    // (member text, expected glyph shape, fill of a field or method glyph)
    let cases: [(&str, &str, Option<&str>); 4] = [
        ("pub() : int", "ellipse", None),
        ("priv : int", "rect", Some("none")),
        ("prot", "diamond", Some("none")),
        ("pkg()", "triangle", None),
    ];
    for (member, shape, field_fill) in cases {
        let text = row_text(scene, member);
        assert!(
            (text.x - text_column).abs() <= 0.5,
            "{member} at {}",
            text.x - node.x
        );
        let glyph = scene
            .primitives()
            .iter()
            .find(|g| {
                let (gx, gy) = centre_of(&g.bounds());
                let glyph_ok = match (shape, g) {
                    ("ellipse", Primitive::Ellipse { bounds, .. }) => {
                        (bounds.width - 6.0).abs() < 0.5
                    }
                    ("rect", Primitive::Rect { role, bounds, .. }) => {
                        role == "visibility" && (bounds.width - 6.0).abs() < 0.5
                    }
                    ("diamond", Primitive::Polygon { points, .. }) => {
                        points.len() == 4 && g.bounds().width <= 8.5
                    }
                    ("triangle", Primitive::Polygon { points, .. }) => points.len() == 3,
                    _ => false,
                };
                glyph_ok
                    && (gx - (node.x + 19.0)).abs() <= 1.0
                    && gy >= text.y - 1.0
                    && gy <= text.y + text.height + 1.0
            })
            .unwrap_or_else(|| panic!("no {shape} icon for {member}"));
        let gap = text.x - (glyph.bounds().x + glyph.bounds().width);
        assert!(
            (3.0..=9.0).contains(&gap),
            "{member} icon-to-text gap {gap}"
        );
        if let Some(expected) = field_fill {
            let fill = match glyph {
                Primitive::Ellipse { fill, .. } | Primitive::Polygon { fill, .. } => fill.clone(),
                Primitive::Rect { fill, .. } => fill.clone(),
                _ => unreachable!(),
            };
            assert_eq!(fill, expected, "{member} glyph fill");
        }
    }
}

#[test]
fn unsigned_members_and_enum_literals_keep_their_text() {
    // Classes with no signed member keep the historical 14-unit column; enum members are literal.
    let p = laid_out("class Alpha {\nid : int\nname()\n}\nenum Delta {\n+X\n}");
    let scene = &p.scenes()[0];
    let nodes = common::rects_with_role(scene, &["class"]);
    let alpha = class_named(scene, &nodes, "Alpha");
    assert!((row_text(scene, "id : int").x - (alpha.x + 14.0)).abs() <= 0.5);
    assert!(
        !common::text_bounds(scene, "+X").is_empty(),
        "enum member sign must stay literal"
    );
}
