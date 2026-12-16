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
fn usecases(p: &Pipeline<Validated>) -> &UseCaseDiagram {
    let Diagram::UseCase(u) = &p.diagrams()[0].model else {
        panic!("expected use-case family, got {:?}", p.diagrams()[0].model)
    };
    u
}
fn nodes(u: &UseCaseDiagram) -> Vec<(&str, &str, UseCaseNodeKind)> {
    u.nodes
        .iter()
        .map(|n| (n.alias.as_str(), n.label.as_str(), n.kind))
        .collect()
}
fn links(u: &UseCaseDiagram) -> Vec<(usize, usize, UseCaseLinkKind, &str)> {
    u.links
        .iter()
        .map(|l| (l.from, l.to, l.kind, l.label.as_str()))
        .collect()
}
use UseCaseLinkKind::*;
use UseCaseNodeKind::*;
const EXAMPLE: &str = "actor \"Customer\" as C\nactor \"Administrator\" as Admin\nusecase \"Place order\" as Place\n(Validate payment) as Pay\nC --> Place\nPlace ..> Pay : include\nAdmin --|> C";
#[test]
fn usecase_declarations_aliases_and_links_preserve_meaning() {
    let p = parse(EXAMPLE).unwrap();
    let u = usecases(&p);
    assert_eq!(
        nodes(u),
        vec![
            ("C", "Customer", Actor),
            ("Admin", "Administrator", Actor),
            ("Place", "Place order", UseCase),
            ("Pay", "Validate payment", UseCase),
        ]
    );
    assert_eq!(
        links(u),
        vec![
            (0, 2, Directed, ""),
            (2, 3, Dependency, "include"),
            (1, 0, Generalization, "")
        ]
    );
    let cases = [
        ("A -- B", (0, 1, Association)),
        ("A -> B", (0, 1, Directed)),
        ("A --> B", (0, 1, Directed)),
        ("A <- B", (1, 0, Directed)),
        ("A <-- B", (1, 0, Directed)),
        ("A ..> B", (0, 1, Dependency)),
        ("A <.. B", (1, 0, Dependency)),
        ("A <|-- B", (1, 0, Generalization)),
        ("A --|> B", (0, 1, Generalization)),
        ("A-->B", (0, 1, Directed)),
    ];
    for (link, expected) in cases {
        let p = parse(&format!("usecase A\nusecase B\n{link} : x")).unwrap();
        let l = &usecases(&p).links[0];
        assert_eq!((l.from, l.to, l.kind), expected, "{link}");
        assert_eq!(l.label, "x");
    }
}
#[test]
fn usecase_keys_forward_aliases_and_implicit_upgrades() {
    let p = parse("A --> (Do it)\nactor A\nusecase \"Do it well\" as X\n(Do it) --> X").unwrap();
    let u = usecases(&p);
    assert_eq!(
        nodes(u),
        vec![
            ("Do it", "Do it", UseCase),
            ("A", "A", Actor),
            ("X", "Do it well", UseCase)
        ]
    );
    assert_eq!(links(u)[0], (1, 0, Directed, ""));
    let p = parse("actor A\nA --> (Pay)\nusecase \"Pay now\" as Pay").unwrap();
    assert_eq!(nodes(usecases(&p))[1], ("Pay", "Pay now", UseCase));
    let p = parse("actor A\nA --> (Pay)\n(Pay)").unwrap();
    assert_eq!(usecases(&p).nodes.len(), 2);
    let p = parse("usecase \"Same\" as One\nusecase \"Same\" as Two\n(Same)").unwrap();
    assert_eq!(usecases(&p).nodes.len(), 3);
    for (source, code) in [
        ("usecase A\nusecase A", DiagnosticCode::DuplicateAlias),
        ("actor A\nusecase A", DiagnosticCode::DuplicateAlias),
        ("(A)\nusecase A", DiagnosticCode::DuplicateAlias),
        (
            "usecase U\nU --> (A)\nactor A",
            DiagnosticCode::DuplicateAlias,
        ),
        (
            "usecase U\nU --> Missing",
            DiagnosticCode::UnknownIdentifier,
        ),
        ("usecase U\nactor A\nA <|-- U", DiagnosticCode::Syntax),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, code, "{source}: {err}");
    }
    let err = parse("usecase U\nU --> Missing").unwrap_err();
    assert_eq!(err.span.unwrap().line, 3);
    // Budget: nodes + links; implicit nodes are charged once.
    let source = "actor A\nA --> (U)\n(U) --> (U)\nusecase \"x\" as U";
    for (limit, line) in [(0, 2), (1, 3), (2, 3), (3, 4)] {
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
fn actors_are_contextual_in_either_order() {
    for source in [
        "actor A\nusecase U\nA --> U",
        "usecase U\nactor A\nA --> U",
        "actor A\nA --> (U)",
    ] {
        let p = parse(source).unwrap();
        assert!(
            matches!(p.diagrams()[0].model, Diagram::UseCase(_)),
            "{source}"
        );
    }
    for source in [
        "actor A",
        "actor A\nA -> B : (hi)",
        "actor A\nactor B\nA -> B : usecase X",
    ] {
        let p = parse(source).unwrap();
        assert!(
            matches!(p.diagrams()[0].model, Diagram::Sequence(_)),
            "{source}"
        );
    }
    for (source, line) in [
        ("participant P\nusecase U", 3),
        ("usecase U\nparticipant P", 3),
        ("object O\nusecase U", 3),
        ("usecase U\nobject O", 3),
        ("start\n:work;\nstop\nusecase U", 5),
        ("(U)\nclass K", 3),
        ("state S\n(U)", 3),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::AmbiguousFamily, "{source}: {err}");
        assert_eq!(err.span.unwrap().line, line, "{source}");
    }
    // Literal text never selects use cases.
    let p = parse("A -> B : (Paren) --> (Other)").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Sequence(_)));
    let p = parse("state S\nS : usecase (Hidden)").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::State(_)));
    let p = parse("object O {\nusecase X\n(Y) --> (Z)\n}").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Object(_)));
    let p = parse("component \"a (b)\" as C").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Component(_)));
    let p = parse("start\nif (ready) then (yes)\n:go;\nendif\nstop").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Activity(_)));
    let p = parse("start\n:usecase X\n(Y) --> (Z);\nstop").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Activity(_)));
    assert!(parse("start\n:usecase X\n(Y) --> (Z)").is_err());
    let err = parse(":User: --> (Use)").unwrap_err();
    assert_ne!(err.code, DiagnosticCode::AmbiguousFamily);
}
#[test]
fn malformed_and_excluded_usecase_syntax_is_diagnosed() {
    for source in [
        "usecase U\n(Unclosed --> U",
        "usecase U\nU --> Closed)",
        "usecase U\n()",
        "usecase \"unterminated",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{source}: {err}");
    }
    for source in [
        "usecase U\n((Nested)) --> U",
        "usecase U\n(a(b)c) --> U",
        "(A) as (B)",
        "usecase U as \"x\"",
        "usecase U\nU .. (V)",
        "usecase U\nU -up-> (V)",
        "usecase/ U",
        "actor/ A\nusecase U",
        "usecase U\npackage P {",
        "usecase U\nnote left of (U) : x",
        "usecase U #red",
        "usecase U <<main>>",
        "actor A <<human>>\nusecase U",
        "usecase U\n\"U\" --> (V)",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
    }
    let p = parse("usecase \"Call (twice)\" as C\nC --> (Done\\nnow)").unwrap();
    let u = usecases(&p);
    assert_eq!(u.nodes[0].label, "Call (twice)");
    assert_eq!(u.nodes[1].label, "Done\nnow");
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "usecase U\nU --> Missing")]);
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
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
    assert_eq!(err.context.len(), 2);
    assert_eq!(err.span.unwrap().source, "b");
}
/// Node envelopes in model order. Use cases are their drawn ellipses' bounds. Actors are
/// reconstructed from the stick figure head and label using the documented actor envelope:
/// width max(label, 26) + 8, height 56 + measured label height (line height + 4).
fn envelopes(scene: &Scene, u: &UseCaseDiagram) -> Vec<Bounds> {
    let ellipses: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Ellipse { bounds, fill } => Some((*bounds, fill.clone())),
            _ => None,
        })
        .collect();
    let (mut cases, mut heads) = (
        ellipses
            .iter()
            .filter(|e| e.1 == Presentation::default().node_fill)
            .map(|e| e.0),
        ellipses
            .iter()
            .filter(|e| e.1 != Presentation::default().node_fill)
            .map(|e| e.0),
    );
    u.nodes
        .iter()
        .map(|n| match n.kind {
            UseCase => cases.next().unwrap(),
            Actor => {
                let head = heads.next().unwrap();
                let cx = head.x + 8.0;
                let label = common::text_bounds(scene, &n.label)
                    .into_iter()
                    .find(|t| (t.x + t.width / 2.0 - cx).abs() < 0.01)
                    .unwrap();
                let width = label.width.max(26.0) + 8.0;
                Bounds {
                    x: cx - width / 2.0,
                    y: head.y - 2.0,
                    width,
                    height: 56.0 + label.height + 4.0,
                }
            }
        })
        .collect()
}
fn on_ellipse(b: &Bounds, p: Point) -> bool {
    let (cx, cy) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    let v = ((p.x - cx) / (b.width / 2.0)).powi(2) + ((p.y - cy) / (b.height / 2.0)).powi(2);
    (v - 1.0).abs() < 1e-6
}
fn inside_ellipse(b: &Bounds, p: Point) -> bool {
    let (cx, cy) = (b.x + b.width / 2.0, b.y + b.height / 2.0);
    ((p.x - cx) / (b.width / 2.0)).powi(2) + ((p.y - cy) / (b.height / 2.0)).powi(2) <= 1.0 + 1e-9
}
#[test]
fn ellipse_text_and_terminal_points_fit_the_glyph() {
    for font in [4.0, 14.0, 48.0, 256.0] {
        let mut options = Options::default();
        options.presentation.font_size = font;
        let source = format!(
            "{EXAMPLE}\nPlace --> Place : retry\nPlace --> Place : again\nC --> Place : twice\n(A much longer use case\\nwith two lines) as Long\nPay --> Long\nLong ..> Place : back"
        );
        let p = parse_with(&source, options.clone()).unwrap();
        let model = parse_with(&source, options).unwrap();
        let u = usecases(&model);
        let kinds: Vec<_> = u.nodes.iter().map(|n| n.kind).collect();
        let ends: Vec<_> = u.links.iter().map(|l| (l.from, l.to)).collect();
        let laid = p.layout(&BundledFont).unwrap();
        let scene = &laid.scenes()[0];
        let boxes = envelopes(scene, u);
        common::assert_nodes_disjoint(&boxes);
        let routes = common::polylines(scene);
        let edge_routes: Vec<_> = routes.iter().take(ends.len()).collect();
        for (route, (from, to)) in edge_routes.iter().zip(&ends) {
            common::assert_route(&boxes, route, *from, *to);
            for (end, node) in [(route[0], *from), (*route.last().unwrap(), *to)] {
                if kinds[node] == UseCase {
                    assert!(
                        on_ellipse(&boxes[node], end),
                        "font {font}: {end:?} off ellipse"
                    );
                }
            }
        }
        for (i, a) in edge_routes.iter().enumerate() {
            for b in &edge_routes[i + 1..] {
                assert_ne!(a, b);
            }
        }
        common::assert_labels_disjoint_and_clear(scene, &boxes, None);
        // Every text line of a use case lies inside its ellipse, with padding.
        for (node, label) in u.nodes.iter().zip(&boxes) {
            if node.kind != UseCase {
                continue;
            }
            assert!(label.width >= 80.0 && label.height >= 40.0);
            for line in node.label.split('\n') {
                let t = common::text_bounds(scene, line)[0];
                for corner in [
                    pt(t.x, t.y),
                    pt(t.x + t.width, t.y),
                    pt(t.x, t.y + t.height),
                    pt(t.x + t.width, t.y + t.height),
                ] {
                    assert!(
                        inside_ellipse(label, corner),
                        "font {font}: {line} escapes ellipse"
                    );
                }
            }
        }
        // Generalization: hollow head at the parent actor C.
        let hollow: Vec<_> = scene
            .primitives()
            .iter()
            .filter_map(|p| match p {
                Primitive::Polygon { points, fill }
                    if points.len() == 3 && *fill == Presentation::default().background_color =>
                {
                    Some(points[0])
                }
                _ => None,
            })
            .collect();
        assert_eq!(hollow.len(), 1);
        assert!(common::on_boundary(&boxes[0], hollow[0]));
    }
}
fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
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
fn usecases_use_custom_measurement_and_render_deterministically() {
    let parsed = parse("(Wide use case)").unwrap();
    let u = usecases(&parsed);
    let e = Pipeline::new(
        vec![SourceDocument::new(
            "w",
            "@startuml\n(Wide use case)\n@enduml",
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
    .layout(&Wide)
    .unwrap();
    let e = envelopes(&e.scenes()[0], u)[0];
    assert!(e.width >= 2f64.sqrt() * (20.0 * 13.0 + 24.0));
    let source = format!("@startuml\n{EXAMPLE}\nC --> Pay : a < b & \"c\"\n@enduml");
    let a = render_svg(&source, &Options::default()).unwrap();
    assert_eq!(
        a[0].bytes,
        render_svg(&source, &Options::default()).unwrap()[0].bytes
    );
    let xml = std::str::from_utf8(&a[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    assert!(doc.descendants().any(|n| n.text() == Some("a < b & \"c\"")));
}
#[test]
fn stacked_usecase_parallel_and_opposite_routes_are_distinct() {
    for (labels, loops) in [(true, false), (false, false), (true, true)] {
        let suffix = |l: &str| {
            if labels {
                format!(" : {l}")
            } else {
                String::new()
            }
        };
        let source = format!(
            "(A) --> (B){}\n(A) --> (B){}\n(B) --> (A){}{}",
            suffix("one"),
            suffix("two"),
            suffix("back"),
            if loops {
                "\n(A) --> (A)\n(A) --> (A)"
            } else {
                ""
            }
        );
        let model = parse(&source).unwrap();
        let u = usecases(&model);
        let ends: Vec<_> = u.links.iter().map(|l| (l.from, l.to)).collect();
        let laid = parse(&source).unwrap().layout(&BundledFont).unwrap();
        let scene = &laid.scenes()[0];
        let boxes = envelopes(scene, u);
        let routes: Vec<_> = common::polylines(scene)
            .into_iter()
            .take(ends.len())
            .collect();
        for (route, (from, to)) in routes.iter().zip(&ends) {
            common::assert_route(&boxes, route, *from, *to);
            assert!(on_ellipse(&boxes[*from], route[0]));
            assert!(on_ellipse(&boxes[*to], *route.last().unwrap()));
        }
        for (i, a) in routes.iter().enumerate() {
            for b in &routes[i + 1..] {
                let mut reversed = b.clone();
                reversed.reverse();
                assert!(a != b && *a != reversed, "identical routes {a:?}");
            }
        }
        common::assert_labels_disjoint_and_clear(scene, &boxes, None);
    }
}
#[test]
fn legacy_activity_endpoints_are_not_use_cases() {
    for source in [
        "(*) --> (*)",
        "(*) --> First",
        "usecase U\n(*) --> U",
        "(*top) --> (B)",
    ] {
        let err = parse(source).unwrap_err();
        assert!(
            matches!(
                err.code,
                DiagnosticCode::UnsupportedFeature | DiagnosticCode::AmbiguousFamily
            ),
            "{source}: {err}"
        );
        assert!(!err.message.contains("unknown use-case"), "{source}: {err}");
    }
}
#[test]
fn usecase_delimiter_and_exclusion_codes_follow_the_spec() {
    for source in [
        "usecase U\n(Foo --> (B)",
        "usecase U\n(Foo)) --> (B)",
        "usecase U\nU --> Closed)",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{source}: {err}");
    }
    for source in [
        "usecase U\n(A) .. (B)",
        "usecase U\n(a) <<s>>",
        "usecase U\n(a) #red",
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
fn colon_actor_in_usecase_block_is_actor() {
    let p = parse("(Place order) as Place\n:Customer:\nCustomer --> Place").unwrap();
    let u = usecases(&p);
    assert_eq!(
        nodes(u),
        vec![
            ("Place", "Place order", UseCase),
            ("Customer", "Customer", Actor),
        ]
    );
    assert_eq!(links(u), vec![(1, 0, Directed, "")]);
}
#[test]
fn dotted_link_is_undirected_dashed() {
    let p = parse("(A) as A\n(B) as B\nA .. B : shares").unwrap();
    let u = usecases(&p);
    assert_eq!(links(u), vec![(0, 1, DashedUndirected, "shares")]);
    let p = parse("(A) as A\n(B) as B\nA..B").unwrap();
    assert_eq!(links(usecases(&p)), vec![(0, 1, DashedUndirected, "")]);
}

#[test]
fn direction_sets_model_field() {
    let p = parse("left to right direction\n(A) --> (B)").unwrap();
    assert_eq!(usecases(&p).direction, GraphDirection::LeftToRight);
    let p = parse("(A) --> (B)").unwrap();
    assert_eq!(usecases(&p).direction, GraphDirection::TopToBottom);
}

#[test]
fn second_direction_statement_is_syntax() {
    let err = parse("left to right direction\ntop to bottom direction\n(A) --> (B)").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn unsupported_directions_stay_unsupported() {
    for direction in ["right to left direction", "bottom to top direction"] {
        let err = parse(&format!("{direction}\n(A) --> (B)")).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{direction}");
    }
}

#[test]
fn left_to_right_targets_have_larger_x() {
    let p = parse("left to right direction\n(A) --> (B)\n(B) --> (C)")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let nodes: Vec<Bounds> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Ellipse { bounds, .. } => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(nodes.len(), 3);
    assert!(nodes[1].x >= nodes[0].x + nodes[0].width);
    assert!(nodes[2].x >= nodes[1].x + nodes[1].width);
}

#[test]
fn note_targets_declared_node() {
    let p = parse("actor A\nusecase B\nA --> B\nnote right of B : hi\nnote left of A\nline one\nactor X\nend note")
        .unwrap();
    let Diagram::UseCase(u) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(u.notes.len(), 2);
    assert_eq!(u.notes[0].target, 1);
    assert_eq!(u.notes[0].side, GraphNoteSide::Right);
    assert_eq!(u.notes[0].text, "hi");
    assert_eq!(u.notes[1].target, 0);
    assert_eq!(u.notes[1].text, "line one\nactor X");
}

#[test]
fn note_on_unknown_alias_is_unknown_identifier() {
    let err = parse("actor A\nnote left of Missing : x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
}

#[test]
fn note_box_clear_of_all_nodes_and_routes() {
    for dir in ["", "left to right direction\n"] {
        for side in ["left", "right", "top", "bottom"] {
            let p = parse(&format!(
                "{dir}actor A\nusecase B\nusecase C\nA --> B\nB --> C\nnote {side} of B : a note on B"
            ))
            .unwrap()
            .layout(&BundledFont)
            .unwrap();
            common::assert_note_boxes_clear(&p.scenes()[0]);
        }
    }
}

#[test]
fn usecase_records_boundary_membership() {
    let p = parse("rectangle Shop {\nusecase Buy\n}\nusecase Free\nBuy --> Free").unwrap();
    let u = usecases(&p);
    assert_eq!(u.boundaries.len(), 1);
    assert_eq!(u.boundaries[0].alias, "Shop");
    assert_eq!(u.boundaries[0].label, "Shop");
    let boundary_of = |alias: &str| u.nodes.iter().find(|n| n.alias == alias).unwrap().boundary;
    assert_eq!(boundary_of("Buy"), Some(0));
    assert_eq!(boundary_of("Free"), None);
    assert_eq!(u.links[0].from, 0);
    assert_eq!(u.links[0].to, 1);
}

#[test]
fn actor_inside_boundary_is_unsupported() {
    for text in [
        "usecase U\nrectangle S {\nactor A\n}",
        "usecase U\nrectangle S {\n:Clerk:\n}",
    ] {
        let err = parse(text).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{text}");
    }
}

#[test]
fn nested_boundary_is_unsupported() {
    let err = parse("rectangle A {\nrectangle B {\nusecase X\n}\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn boundary_note_is_unsupported() {
    let err = parse("rectangle S {\nusecase X\nnote right of X : hi\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn unclosed_boundary_is_syntax() {
    let err = parse("rectangle S {\nusecase X").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn boundary_with_left_to_right_direction_is_unsupported() {
    let err = parse("left to right direction\nrectangle S {\nusecase X\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn duplicate_boundary_is_duplicate_alias() {
    let err = parse("usecase U\nrectangle S {\n}\nrectangle S {\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::DuplicateAlias);
}

#[test]
fn reversed_link_ranks_written_left_first() {
    // PlantUML 1.2026.10 draws Parent above Child for each reversed form, although Child is
    // declared first. Each arrowhead still touches Parent (the written left-hand name).
    for arrow in ["<--", "<|--", "<.."] {
        let source = format!("(Child)\n(Parent)\n(Parent) {arrow} (Child)");
        let model = parse(&source).unwrap();
        let ends: Vec<_> = usecases(&model)
            .links
            .iter()
            .map(|l| (l.from, l.to))
            .collect();
        assert_eq!(
            ends,
            [(0, 1)],
            "{arrow}: semantic direction stays Child -> Parent"
        );
        let laid = parse(&source).unwrap().layout(&BundledFont).unwrap();
        let scene = &laid.scenes()[0];
        let boxes = envelopes(scene, usecases(&model));
        let (child, parent) = (boxes[0], boxes[1]);
        assert!(
            parent.y + parent.height <= child.y,
            "{arrow}: Parent {parent:?} must rank above Child {child:?}"
        );
        let tips = common::arrow_tips(scene);
        assert_eq!(tips.len(), 1, "{arrow}: one arrowhead: {tips:?}");
        assert!(
            on_ellipse(&parent, tips[0]),
            "{arrow}: arrowhead {:?} must sit on Parent's outline {parent:?}",
            tips[0]
        );
    }
}

/// Single-dash arrows are aliases of their double-dash forms: same model, same SVG bytes.
#[test]
fn single_dash_links_have_the_double_dash_meaning() {
    for (single, double) in [
        ("->", "-->"),
        ("<-", "<--"),
        ("-", "--"),
        ("<|-", "<|--"),
        ("-|>", "--|>"),
    ] {
        let s = parse(&format!("usecase A\nusecase B\nA {single} B : go")).unwrap();
        let d = parse(&format!("usecase A\nusecase B\nA {double} B : go")).unwrap();
        assert_eq!(
            common::model_without_spans(&s.diagrams()[0].model),
            common::model_without_spans(&d.diagrams()[0].model),
            "{single} must match {double}"
        );
        let svg = |arrow: &str| {
            common::svg_bytes(&format!(
                "@startuml\nusecase A\nusecase B\nA {arrow} B : go\n@enduml"
            ))
        };
        assert_eq!(svg(single), svg(double), "{single} SVG must match {double}");
    }
}
