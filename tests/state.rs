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
fn states(p: &Pipeline<Validated>) -> &StateDiagram {
    let Diagram::State(s) = &p.diagrams()[0].model else {
        panic!("expected state family, got {:?}", p.diagrams()[0].model)
    };
    s
}
fn simple(node: &StateNode) -> (&str, Vec<&str>) {
    let StateNodeKind::Simple {
        label,
        descriptions,
    } = &node.kind
    else {
        panic!("expected simple state")
    };
    (
        label.as_str(),
        descriptions.iter().map(|d| d.text.as_str()).collect(),
    )
}
const EXAMPLE: &str = "state \"Waiting for work\" as Idle\nstate Running\nIdle : Ready for input\n[*] --> Idle\nIdle --> Running : submit [valid] / begin\nRunning --> Running : progress\nRunning --> Idle : retry\nRunning --> [*] : finish";
#[test]
fn flat_states_preserve_transitions_and_descriptions() {
    let p = parse(&format!("{EXAMPLE}\nRunning :\nRunning : second line")).unwrap();
    let s = states(&p);
    assert_eq!(s.nodes.len(), 4);
    assert_eq!(s.nodes[0].alias.as_deref(), Some("Idle"));
    assert_eq!(
        simple(&s.nodes[0]),
        ("Waiting for work", vec!["Ready for input"])
    );
    assert_eq!(simple(&s.nodes[1]), ("Running", vec!["", "second line"]));
    assert!(matches!(s.nodes[2].kind, StateNodeKind::Initial));
    assert!(matches!(s.nodes[3].kind, StateNodeKind::Final));
    assert_eq!(s.nodes[2].alias, None);
    let t: Vec<_> = s
        .transitions
        .iter()
        .map(|t| (t.from, t.to, t.label.as_str()))
        .collect();
    assert_eq!(
        t,
        vec![
            (2, 0, ""),
            (0, 1, "submit [valid] / begin"),
            (1, 1, "progress"),
            (1, 0, "retry"),
            (1, 3, "finish"),
        ]
    );
    assert_eq!(s.transitions[1].span.line, 6);
    assert_eq!(s.nodes[0].kind_descriptions()[0].span.line, 4);
}
trait Descriptions {
    fn kind_descriptions(&self) -> &[StateDescription];
}
impl Descriptions for StateNode {
    fn kind_descriptions(&self) -> &[StateDescription] {
        match &self.kind {
            StateNodeKind::Simple { descriptions, .. } => descriptions,
            _ => &[],
        }
    }
}
#[test]
fn compact_arrows_and_pseudostate_interning() {
    let p = parse("[*]->A\nA-->B\nB->[*]\n[*] --> B\nA --> [*] : done").unwrap();
    let s = states(&p);
    assert_eq!(s.nodes.len(), 4);
    let initial: Vec<_> = (0..4)
        .filter(|i| matches!(s.nodes[*i].kind, StateNodeKind::Initial))
        .collect();
    let finals: Vec<_> = (0..4)
        .filter(|i| matches!(s.nodes[*i].kind, StateNodeKind::Final))
        .collect();
    assert_eq!((initial.len(), finals.len()), (1, 1));
    assert_eq!(s.transitions[3].from, initial[0]);
    assert_eq!(s.transitions[4].to, finals[0]);
    assert_eq!(s.transitions[4].label, "done");
}
#[test]
fn implicit_states_upgrade_once_without_extra_charge() {
    let source = "A --> B\nstate \"Bee\" as B\nB : desc";
    let p = parse(source).unwrap();
    let s = states(&p);
    assert_eq!(s.nodes.len(), 2);
    assert_eq!(simple(&s.nodes[1]), ("Bee", vec!["desc"]));
    assert_eq!(s.nodes[1].span.line, 2);
    let mut options = Options::default();
    options.limits.elements = 4;
    assert!(parse_with(source, options.clone()).is_ok());
    options.limits.elements = 3;
    let err = parse_with(source, options).unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
    assert_eq!(err.span.unwrap().line, 4);
    for dup in ["state A\nstate A", "A --> B\nstate B\nstate \"x\" as B"] {
        assert_eq!(
            parse(dup).unwrap_err().code,
            DiagnosticCode::DuplicateAlias,
            "{dup}"
        );
    }
}
#[test]
fn state_budget_charges_before_each_insertion() {
    for (limit, line) in [(0, 2), (1, 3), (2, 4)] {
        let mut options = Options::default();
        options.limits.elements = limit;
        let err = parse_with("state A\nA : d\nA --> A", options).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::ResourceLimit);
        assert_eq!(err.span.unwrap().line, line, "limit {limit}");
    }
}
#[test]
fn states_allow_disconnected_and_nonterminal_graphs() {
    for source in [
        "state A\nstate B\nstate Lonely\nA --> B\nB --> A",
        "[*] --> A\nA --> B",
        "state A\nA --> [*]",
        "state Only",
        "state A\nA --> A\nA --> A : again",
    ] {
        parse(source).unwrap_or_else(|e| panic!("{source}: {e}"));
    }
}
#[test]
fn history_and_hierarchy_are_explicitly_unsupported() {
    for source in [
        "[H] --> A",
        "state A\nA --> [H*]",
        "state C <<history>>",
        "state E <<entry>>",
        "[*] --> [*]",
        "state A\nnote left of [*] : x",
        "state A #red",
        "state A\nA -left-> B",
        "state A\nA <-- B",
        "state A\nA ..> B",
        "state A\n--",
        "state A\nstate B as \"quoted alias\"",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
    }
    for source in ["state A\n[*] : desc", "state A\nA --> \"B\""] {
        assert!(parse(source).is_err(), "{source}");
    }
}
#[test]
fn state_diagnostics_keep_include_context() {
    for (content, line) in [
        ("state A\nstate A", 2),
        ("state A\n[H] --> A", 2),
        ("[*] --> A\nstate A {", 2),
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
        assert_eq!(err.context.len(), 2, "{err}");
        let span = err.span.unwrap();
        assert_eq!((span.source.as_str(), span.line), ("b", line), "{content}");
    }
}
#[test]
fn state_markers_do_not_leak_from_literal_text() {
    let p = parse("A -> B : [*]").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Sequence(_)));
    let p = parse("A -> B").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Sequence(_)));
    let p = parse("class A {\nstate Hidden\n[*] --> X\n}").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Class(_)));
    let p = parse("A -> B\nnote over A\nstate X\n[*] --> Y\nend note").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Sequence(_)));
    let p = parse("start\n:state X\n[*] --> Y;\nstop").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Activity(_)));
    let p = parse(
        "state A\nA : component Hidden\nA : skinparam defaultFontSize 80\nA : [Box] --> [Other]",
    )
    .unwrap();
    assert_eq!(
        simple(&states(&p).nodes[0]).1,
        vec![
            "component Hidden",
            "skinparam defaultFontSize 80",
            "[Box] --> [Other]"
        ]
    );
    assert_eq!(p.diagrams()[0].presentation.font_size, 14.0);
    let p = parse("state A\nA --> B : participant [*] class").unwrap();
    assert_eq!(states(&p).transitions[0].label, "participant [*] class");
}
#[test]
fn mixed_state_markers_are_ambiguous_at_conflicting_statement() {
    for (source, line) in [
        ("state A\nparticipant B", 3),
        ("participant B\nstate A", 3),
        ("state A\nclass B", 3),
        ("class B\n[*] --> A", 3),
        ("state A\nstart\n:x;\nstop", 3),
        ("start\n[*] --> A\nstop", 3),
        ("state A\ninterface I", 3),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::AmbiguousFamily, "{source}");
        assert_eq!(err.span.unwrap().line, line, "{source}");
    }
}
#[test]
fn state_labels_decode_once_and_escape_in_svg() {
    let p = parse("state \"Two\\nLines\" as A\nA : first\\nsecond\\\\n\nA --> B : x < y & \"z\"")
        .unwrap();
    let s = states(&p);
    assert_eq!(
        simple(&s.nodes[0]),
        ("Two\nLines", vec!["first\nsecond\\n"])
    );
    let source = "@startuml\nstate A\nA --> B : x < y & \"z\"\n@enduml";
    let a = render_svg(source, &Options::default()).unwrap();
    let b = render_svg(source, &Options::default()).unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
    let xml = std::str::from_utf8(&a[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    assert!(doc.descendants().any(|n| n.text() == Some("x < y & \"z\"")));
}
/// Node envelopes in model order: rounded state rectangles and outer pseudostate circles.
fn envelopes(scene: &Scene) -> Vec<Bounds> {
    let start = scene
        .primitives()
        .iter()
        .position(|p| matches!(p, Primitive::RoundedRect { .. } | Primitive::Ellipse { .. }))
        .unwrap();
    let mut result: Vec<Bounds> = Vec::new();
    let mut previous_ellipse: Option<Bounds> = None;
    for p in &scene.primitives()[start..] {
        match p {
            Primitive::RoundedRect { bounds, .. } => {
                result.push(*bounds);
                previous_ellipse = None;
            }
            Primitive::Ellipse { bounds, .. } => {
                let inner = previous_ellipse
                    .is_some_and(|o| bounds.x > o.x && bounds.x + bounds.width < o.x + o.width);
                if !inner {
                    result.push(*bounds);
                }
                previous_ellipse = Some(*bounds);
            }
            _ => previous_ellipse = None,
        }
    }
    result
}
#[test]
fn state_geometry_avoids_nodes_at_all_font_sizes() {
    for font in [4.0, 14.0, 48.0, 256.0] {
        let mut options = Options::default();
        options.presentation.font_size = font;
        let p = parse_with(
            &format!("{EXAMPLE}\nIdle --> Running : again\nstate Far\nIdle --> Far : skip\\nlong label\nRunning --> Far"),
            options,
        )
        .unwrap();
        let ends: Vec<_> = states(&p)
            .transitions
            .iter()
            .map(|t| (t.from, t.to))
            .collect();
        let laid = p.layout(&BundledFont).unwrap();
        let scene = &laid.scenes()[0];
        let nodes = envelopes(scene);
        assert_eq!(nodes.len(), 5);
        common::assert_nodes_disjoint(&nodes);
        let routes = common::polylines(scene);
        for (route, (from, to)) in routes.iter().zip(&ends) {
            common::assert_route(&nodes, route, *from, *to);
        }
        assert_ne!(routes[1], routes[5], "parallel transitions coincide");
        assert!(common::loop_area(&routes[2]) > 100.0);
        for label in [
            "submit [valid] / begin",
            "progress",
            "retry",
            "finish",
            "skip",
            "long label",
        ] {
            for b in common::text_bounds(scene, label) {
                common::assert_label_clear(&nodes, &b, 4.0);
            }
        }
        // Initial is a filled circle; final has an outer ring and filled center.
        let line = Presentation::default().line_color;
        let ellipses: Vec<_> = scene
            .primitives()
            .iter()
            .filter_map(|p| match p {
                Primitive::Ellipse { bounds, fill } => Some((*bounds, fill.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(ellipses.len(), 3);
        assert_eq!(ellipses[0].1, line);
        assert_ne!(ellipses[1].1, line);
        assert_eq!(ellipses[2].1, line);
    }
}
#[test]
fn state_descriptions_draw_separator_and_long_labels_widen_nodes() {
    let short = parse("state A").unwrap().layout(&BundledFont).unwrap();
    let long = parse("state A\nA : a very long description line that must widen the state")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let width = |p: &Pipeline<LaidOut>| envelopes(&p.scenes()[0])[0].width;
    assert!(width(&long) > width(&short) + 200.0);
    assert_eq!(common::polylines(&short.scenes()[0]).len(), 0);
    assert_eq!(common::polylines(&long.scenes()[0]).len(), 1);
}
#[test]
fn title_and_fragment_text_are_not_family_markers() {
    for (source, sequence) in [
        ("A -> B : hi\nalt [cache] --> [db]\nB -> A\nend", true),
        ("A -> B\nloop [x] .. [y]\nB -> A\nend", true),
        (
            "A -> B\nalt [*] --> X\nB -> A\nelse [*] --> [Y]\nA -> B\nend",
            true,
        ),
        ("class A\nclass B\ntitle [A] --> [B]\nA --> B", false),
        ("state S\ntitle [*] --> [Box]", false),
    ] {
        let p = parse(source).unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(
            matches!(p.diagrams()[0].model, Diagram::Sequence(_)),
            sequence,
            "{source}"
        );
    }
}
#[test]
fn state_declarations_require_quoted_display_and_identifier_alias() {
    for source in [
        "state Idle as \"Waiting\"\nIdle --> Run",
        "state Foo as Bar",
        "state \"A\" as \"B\"",
        "state \"Quoted only\"",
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
fn embedded_history_endpoint_selects_state_diagnostic() {
    let err = parse("A[H] --> B").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
    assert!(err.message.contains("history"), "{err}");
}
#[test]
fn interface_conflict_reports_first_conflicting_statement() {
    let err = parse("interface I\nstate S\nclass C").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::AmbiguousFamily);
    assert_eq!(err.span.unwrap().line, 3);
}
#[test]
fn state_cycles_spread_with_upward_routes_and_clear_labels() {
    for font in [4.0, 14.0, 48.0, 256.0] {
        let mut options = Options::default();
        options.presentation.font_size = font;
        let p = parse_with(
            "[*] --> A\nA --> B : go\nB --> C : on\nC --> A : back\\nhome\nC --> A : again\nB --> A : retry\nC --> [*]",
            options,
        )
        .unwrap();
        let ends: Vec<_> = states(&p)
            .transitions
            .iter()
            .map(|t| (t.from, t.to))
            .collect();
        let laid = p.layout(&BundledFont).unwrap();
        let scene = &laid.scenes()[0];
        let nodes = envelopes(scene);
        let routes = common::polylines(scene);
        let mut upward = 0;
        for (route, (from, to)) in routes.iter().zip(&ends) {
            common::assert_route(&nodes, route, *from, *to);
            upward += usize::from(nodes[*from].y > nodes[*to].y + 1.0);
        }
        assert!(upward >= 3, "font {font}");
        common::assert_labels_disjoint_and_clear(scene, &nodes, None);
    }
}

fn kind_of(p: &Pipeline<Validated>, alias: &str) -> String {
    let s = states(p);
    let node = s
        .nodes
        .iter()
        .find(|n| n.alias.as_deref() == Some(alias))
        .unwrap_or_else(|| panic!("no state {alias}"));
    format!("{:?}", node.kind)
}

#[test]
fn choice_node_kind_and_transitions() {
    let p = parse("state C <<choice>>\n[*] --> C\nC --> A : yes\nC --> B : no").unwrap();
    let s = states(&p);
    assert!(matches!(
        s.nodes[states_index(&p, "C")].kind,
        StateNodeKind::Choice
    ));
    let c = states_index(&p, "C");
    let t: Vec<_> = s
        .transitions
        .iter()
        .map(|t| (t.from, t.to, t.label.as_str()))
        .collect();
    assert_eq!(t[1], (c, states_index(&p, "A"), "yes"));
    assert_eq!(t[2], (c, states_index(&p, "B"), "no"));
    assert_eq!(kind_of(&p, "C"), "Choice");
}

fn states_index(p: &Pipeline<Validated>, alias: &str) -> usize {
    states(p)
        .nodes
        .iter()
        .position(|n| n.alias.as_deref() == Some(alias))
        .unwrap()
}

#[test]
fn fork_join_end_kinds_are_semantic() {
    let p = parse("state F <<fork>>\nstate J <<join>>\nstate E <<end>>\nF --> A\nA --> J\nJ --> E")
        .unwrap();
    assert!(matches!(
        states(&p).nodes[states_index(&p, "F")].kind,
        StateNodeKind::Fork
    ));
    assert!(matches!(
        states(&p).nodes[states_index(&p, "J")].kind,
        StateNodeKind::Join
    ));
    assert!(matches!(
        states(&p).nodes[states_index(&p, "E")].kind,
        StateNodeKind::End
    ));
}

#[test]
fn end_transition_targets_are_allowed_but_end_has_no_outgoing() {
    assert_eq!(
        parse("state E <<end>>\nE --> A").unwrap_err().code,
        DiagnosticCode::Syntax
    );
}

#[test]
fn pseudostate_descriptions_and_redeclaration_are_rejected() {
    for source in [
        "state C <<choice>>\nC : text",
        "state C <<choice>>\nstate C <<fork>>",
        "state C <<choice>>\nstate \"Named\" as C",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
}

#[test]
fn entry_stereotype_is_unsupported() {
    for source in [
        "state E <<entry>>",
        "state X <<exit>>",
        "state S <<sdlsend>>",
        "state H <<history>>",
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(
            err.code,
            DiagnosticCode::UnsupportedFeature,
            "{source}: {err}"
        );
    }
}

fn diamonds(scene: &Scene) -> Vec<Bounds> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polygon { points, .. } if points.len() == 4 => Some(p.bounds()),
            _ => None,
        })
        .collect()
}

#[test]
fn choice_transitions_end_on_diamond_boundary() {
    let mut options = Options::default();
    options.presentation.font_size = 14.0;
    let p = parse_with(
        "state C <<choice>>\n[*] --> C\nC --> A : yes\nC --> B : no\nA --> B",
        options,
    )
    .unwrap();
    let laid = p.layout(&BundledFont).unwrap();
    let scene = &laid.scenes()[0];
    let d = diamonds(scene);
    assert_eq!(d.len(), 1);
    let b = d[0];
    let (cx, cy, a, h) = (
        b.x + b.width / 2.0,
        b.y + b.height / 2.0,
        b.width / 2.0,
        b.height / 2.0,
    );
    let mut touching = 0;
    for line in common::polylines(scene) {
        for pt in [line[0], line[line.len() - 1]] {
            if ((pt.x - cx).abs() / a + (pt.y - cy).abs() / h - 1.0).abs() < 0.01 {
                touching += 1;
            }
        }
    }
    assert!(
        touching >= 3,
        "expected transitions to meet the diamond, got {touching}"
    );
}

#[test]
fn fork_bar_is_horizontal() {
    let p = parse("state F <<fork>>\n[*] --> F\nF --> A\nF --> B").unwrap();
    let laid = p.layout(&BundledFont).unwrap();
    let scene = &laid.scenes()[0];
    let bars: Vec<_> = scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect { bounds, .. } if bounds.height < bounds.width => Some(*bounds),
            _ => None,
        })
        .collect();
    assert_eq!(bars.len(), 1);
    assert!(
        (bars[0].width - 80.0).abs() < 0.01 && (bars[0].height - 8.0).abs() < 0.01,
        "{:?}",
        bars[0]
    );
}

#[test]
fn direction_sets_model_field() {
    let p = parse("left to right direction\nstate A\nstate B\nA --> B").unwrap();
    assert_eq!(states(&p).direction, GraphDirection::LeftToRight);
    let p = parse("state A\nstate B\nA --> B").unwrap();
    assert_eq!(states(&p).direction, GraphDirection::TopToBottom);
}

#[test]
fn second_direction_statement_is_syntax() {
    let err = parse("left to right direction\ntop to bottom direction\nstate A\nstate B\nA --> B")
        .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn unsupported_directions_stay_unsupported() {
    for direction in ["right to left direction", "bottom to top direction"] {
        let err = parse(&format!("{direction}\nstate A\nstate B\nA --> B")).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{direction}");
    }
}

#[test]
fn left_to_right_targets_have_larger_x() {
    let p = parse("left to right direction\nstate A\nstate B\nstate C\nA --> B\nB --> C")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let nodes = common::rects_with_role(&p.scenes()[0], &["state"]);
    assert_eq!(nodes.len(), 3);
    assert!(nodes[1].x >= nodes[0].x + nodes[0].width);
    assert!(nodes[2].x >= nodes[1].x + nodes[1].width);
}

#[test]
fn note_targets_declared_node() {
    let p = parse(
        "state A\nA --> B\nnote right of B : hi\nnote left of A\nline one\nstate X\nend note",
    )
    .unwrap();
    let Diagram::State(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(s.notes.len(), 2);
    assert_eq!(s.notes[0].target, 1);
    assert_eq!(s.notes[0].side, GraphNoteSide::Right);
    assert_eq!(s.notes[0].text, "hi");
    assert_eq!(s.notes[1].target, 0);
    assert_eq!(s.notes[1].text, "line one\nstate X");
}

#[test]
fn note_on_unknown_alias_is_unknown_identifier() {
    let err = parse("state A\nnote left of Missing : x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
}

#[test]
fn note_box_clear_of_all_nodes_and_routes() {
    for dir in ["", "left to right direction\n"] {
        for side in ["left", "right", "top", "bottom"] {
            let p = parse(&format!(
                "{dir}state A\nstate B\nstate C\nA --> B\nB --> C\nnote {side} of B : a note on B"
            ))
            .unwrap()
            .layout(&BundledFont)
            .unwrap();
            common::assert_note_boxes_clear(&p.scenes()[0]);
        }
    }
}

fn composite_frames(scene: &Scene) -> Vec<Bounds> {
    common::rects_with_role(scene, &["state-composite"])
}

fn contains(outer: &Bounds, inner: &Bounds) -> bool {
    inner.x > outer.x
        && inner.y > outer.y
        && inner.x + inner.width < outer.x + outer.width
        && inner.y + inner.height < outer.y + outer.height
}

#[test]
fn composite_children_are_indexed() {
    let p =
        parse("state Outer {\nstate A\nstate B\nA --> B\n}\nstate C\n[*] --> A\nC --> B").unwrap();
    let s = states(&p);
    assert_eq!(s.composites.len(), 1);
    assert_eq!(s.composites[0].alias, "Outer");
    assert_eq!(s.composites[0].label, "Outer");
    let index = |alias: &str| {
        s.nodes
            .iter()
            .position(|n| n.alias.as_deref() == Some(alias))
            .unwrap()
    };
    assert_eq!(s.nodes[index("A")].composite, Some(0));
    assert_eq!(s.nodes[index("B")].composite, Some(0));
    assert_eq!(s.nodes[index("C")].composite, None);
    assert_eq!(s.transitions.len(), 3);
}

#[test]
fn composite_display_name_and_empty_body_are_valid() {
    let p = parse("state \"Long name\" as Outer {\n}").unwrap();
    let s = states(&p);
    assert_eq!(s.composites[0].alias, "Outer");
    assert_eq!(s.composites[0].label, "Long name");
}

#[test]
fn child_states_inside_composite_frame() {
    let p = parse("state Outer {\nstate A\nstate B\nA --> B\n}")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let frames = composite_frames(scene);
    assert_eq!(frames.len(), 1);
    let states = common::rects_with_role(scene, &["state"]);
    assert_eq!(states.len(), 2);
    for b in &states {
        assert!(contains(&frames[0], b), "{b:?} outside {:?}", frames[0]);
    }
}

#[test]
fn outer_transition_enters_composite_border() {
    let p = parse("state Outer {\nstate A\n}\nstate B\nB --> A")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let frame = composite_frames(scene)[0];
    let a = common::rects_with_role(scene, &["state"])
        .into_iter()
        .find(|r| contains(&frame, r))
        .unwrap();
    let inside = |q: Point| {
        q.x > frame.x
            && q.x < frame.x + frame.width
            && q.y > frame.y
            && q.y < frame.y + frame.height
    };
    let route = common::polylines(scene)
        .into_iter()
        .find(|pts| {
            let last = pts[pts.len() - 1];
            last.x >= a.x && last.x <= a.x + a.width && last.y >= a.y && last.y <= a.y + a.height
        })
        .expect("route ending at A");
    assert!(!inside(route[0]), "transition starts outside the composite");
    assert!(
        route.iter().any(|q| inside(*q)),
        "transition enters the composite"
    );
}

#[test]
fn regions_remain_unsupported() {
    let err = parse("state X {\nstate A\n--\nstate B\n}").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{err}");
}

#[test]
fn pseudostate_in_composite_is_unsupported() {
    for source in [
        "state X {\nstate C <<choice>>\n}",
        "state X {\nstate F <<fork>>\n}",
        "state X {\nstate E <<end>>\n}",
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
fn composite_misuse_is_explicit() {
    for (source, code) in [
        ("state X <<x>> {\n}", DiagnosticCode::UnsupportedFeature),
        (
            "state X {\nstate A\n}\nstate X",
            DiagnosticCode::DuplicateAlias,
        ),
        ("state X {\nstate A\n", DiagnosticCode::Syntax),
        ("state A\n}", DiagnosticCode::Syntax),
        ("state X {\n}\nX --> A", DiagnosticCode::UnsupportedFeature),
        (
            "state X {\nstate A\n}\nstate Y {\nA\n}",
            DiagnosticCode::UnsupportedFeature,
        ),
        (
            "left to right direction\nstate X {\nstate A\n}",
            DiagnosticCode::UnsupportedFeature,
        ),
    ] {
        let err = parse(source).unwrap_err();
        assert_eq!(err.code, code, "{source}: {err}");
    }
}

#[test]
fn nested_composite_strictly_inside_parent() {
    let p = parse("state Outer {\nstate Inner {\nstate A\n}\nstate B\n}")
        .unwrap()
        .layout(&BundledFont)
        .unwrap();
    let scene = &p.scenes()[0];
    let frames = composite_frames(scene);
    assert_eq!(frames.len(), 2);
    let [outer, inner] = [frames[0], frames[1]];
    assert!(contains(&outer, &inner), "{inner:?} outside {outer:?}");
    let states = common::rects_with_role(scene, &["state"]);
    let a = states
        .iter()
        .find(|r| contains(&inner, r))
        .expect("A in Inner");
    assert!(contains(&inner, a));
    assert!(
        states
            .iter()
            .any(|r| contains(&outer, r) && !contains(&inner, r)),
        "B lies in Outer but outside Inner"
    );
}

#[test]
fn composite_pseudostates_are_per_scope() {
    let p = parse("[*] --> A\nstate X {\n[*] --> B\nB --> [*]\n}\nA --> [*]").unwrap();
    let s = states(&p);
    let initials = s
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, StateNodeKind::Initial))
        .map(|n| n.composite)
        .collect::<Vec<_>>();
    assert_eq!(initials, vec![None, Some(0)]);
    let finals = s
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, StateNodeKind::Final))
        .map(|n| n.composite)
        .collect::<Vec<_>>();
    assert_eq!(finals, vec![Some(0), None]);
}

#[test]
fn history_remains_unsupported_in_composites() {
    for source in [
        "state X {\n[H] --> A\n}",
        "state X {\nstate A\nA --> [H*]\n}",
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
fn deep_composites_are_bounded() {
    let nested = |depth: usize| {
        let mut text = String::new();
        for level in 0..depth {
            text.push_str(&format!("state S{level} {{\n"));
        }
        text.push_str("state Leaf");
        for _ in 0..depth {
            text.push_str("\n}");
        }
        text
    };
    let p = parse(&nested(16)).unwrap();
    assert_eq!(states(&p).composites.len(), 16);
    let err = parse(&nested(17)).unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit, "{err}");
    let err = parse(&nested(1000)).unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit, "{err}");
}
