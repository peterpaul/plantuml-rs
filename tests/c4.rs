//! C4-PlantUML frontend: macro subset, model, diagnostics and family selection.
use plantuml_rs::adapters::memory::{DenyIncludes, MemoryResolver};
use plantuml_rs::*;

const INCLUDE: &str = "!include <C4/C4_Component>";

fn compile_with(
    text: &str,
    options: Options,
    resolver: &impl IncludeResolver,
) -> Result<Pipeline<Validated>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{text}\n@enduml"),
        )],
        options,
    )?
    .preprocess(resolver)?
    .parse()?
    .validate()
}
fn compile(text: &str) -> Result<Pipeline<Validated>, Diagnostic> {
    compile_with(text, Options::default(), &DenyIncludes)
}
/// Compile `body` after the component-level C4 include.
fn c4(body: &str) -> Result<Pipeline<Validated>, Diagnostic> {
    compile(&format!("{INCLUDE}\n{body}"))
}
fn model(p: &Pipeline<Validated>) -> &C4Diagram {
    let Diagram::C4(c) = &p.diagrams()[0].model else {
        panic!("expected C4 family, got {:?}", p.diagrams()[0].model)
    };
    c
}
fn err(body: &str) -> Diagnostic {
    match c4(body) {
        Ok(p) => panic!("{body}: expected an error, got {:?}", p.diagrams()[0].model),
        Err(e) => e,
    }
}
fn family(p: &Pipeline<Validated>) -> &'static str {
    match &p.diagrams()[0].model {
        Diagram::Sequence(_) => "sequence",
        Diagram::Class(_) => "class",
        Diagram::MindMap(_) => "mindmap",
        Diagram::Activity(_) => "activity",
        Diagram::State(_) => "state",
        Diagram::Component(_) => "component",
        Diagram::Object(_) => "object",
        Diagram::UseCase(_) => "usecase",
        Diagram::C4(_) => "c4",
    }
}

#[test]
fn every_element_macro_maps_to_kind_shape_and_external() {
    use C4ElementKind::*;
    use C4Shape::*;
    let cases = [
        ("Person", Person, Box, false, false),
        ("Person_Ext", Person, Box, true, false),
        ("System", System, Box, false, false),
        ("System_Ext", System, Box, true, false),
        ("SystemDb", System, Database, false, false),
        ("SystemDb_Ext", System, Database, true, false),
        ("SystemQueue", System, Queue, false, false),
        ("SystemQueue_Ext", System, Queue, true, false),
        ("Container", Container, Box, false, true),
        ("Container_Ext", Container, Box, true, true),
        ("ContainerDb", Container, Database, false, true),
        ("ContainerDb_Ext", Container, Database, true, true),
        ("ContainerQueue", Container, Queue, false, true),
        ("ContainerQueue_Ext", Container, Queue, true, true),
        ("Component", Component, Box, false, true),
        ("Component_Ext", Component, Box, true, true),
        ("ComponentDb", Component, Database, false, true),
        ("ComponentDb_Ext", Component, Database, true, true),
        ("ComponentQueue", Component, Queue, false, true),
        ("ComponentQueue_Ext", Component, Queue, true, true),
    ];
    for (name, kind, shape, external, technology) in cases {
        let source = if technology {
            format!("{name}(a, \"Label\", \"Tech\", \"Descr\")")
        } else {
            format!("{name}(a, \"Label\", \"Descr\")")
        };
        let p = c4(&source).unwrap_or_else(|e| panic!("{source}: {e}"));
        let e = &model(&p).elements[0];
        assert_eq!(
            (e.alias.as_str(), e.kind, e.shape, e.external),
            ("a", kind, shape, external),
            "{source}"
        );
        assert_eq!(e.label, "Label", "{source}");
        assert_eq!(e.description.as_deref(), Some("Descr"), "{source}");
        let tech = technology.then_some("Tech");
        assert_eq!(e.technology.as_deref(), tech, "{source}");
        assert_eq!(e.boundary, None);
        assert_eq!(e.span.line, 3, "{source}");
    }
}

#[test]
fn arguments_are_positional_or_keyword_with_c4_defaults() {
    let p = c4(concat!(
        "Person(p, \"P\")\n",
        "Container(c, \"C\")\n",
        "Container(k, $label=\"K\", $descr=\"D\")\n",
        "Component(m, \"M\", $techn = \"Rust\")\n",
        "System(s, Bare label, $descr=\"\")\n",
        "Person( q , \"Q\" , \"Spaced\" )",
    ))
    .unwrap();
    let e: Vec<_> = model(&p)
        .elements
        .iter()
        .map(|e| {
            (
                e.alias.as_str(),
                e.label.as_str(),
                e.technology.as_deref(),
                e.description.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        e,
        [
            ("p", "P", None, None),
            ("c", "C", None, None),
            ("k", "K", None, Some("D")),
            ("m", "M", Some("Rust"), None),
            ("s", "Bare label", None, None),
            ("q", "Q", None, Some("Spaced")),
        ]
    );
}

#[test]
fn escapes_decode_exactly_once() {
    let p = c4(concat!(
        "Person(a, \"Two\\nlines \\\"quoted\\\" back\\\\slash\")\n",
        "Person(b, \"literal \\\\n stays\")\n",
        "Person(c, Bare\\nline)\n",
        "Rel(a, b, \"uses, (and) ) more\", \"x\\ny\")",
    ))
    .unwrap();
    let m = model(&p);
    assert_eq!(m.elements[0].label, "Two\nlines \"quoted\" back\\slash");
    assert_eq!(m.elements[1].label, "literal \\n stays");
    assert_eq!(m.elements[2].label, "Bare\nline");
    assert_eq!(m.relations[0].label, "uses, (and) ) more");
    assert_eq!(m.relations[0].technology.as_deref(), Some("x\ny"));
    assert_eq!(
        err("Person(a, \"tab\\t\")").code,
        DiagnosticCode::UnsupportedFeature
    );
}

#[test]
fn relations_normalize_back_and_record_hints() {
    use C4Direction::*;
    let cases: [(&str, bool, bool, Option<C4Direction>); 21] = [
        ("Rel", false, false, None),
        ("Rel_Back", true, false, None),
        ("BiRel", false, true, None),
        ("Rel_U", false, false, Some(Up)),
        ("Rel_Up", false, false, Some(Up)),
        ("Rel_D", false, false, Some(Down)),
        ("Rel_Down", false, false, Some(Down)),
        ("Rel_L", false, false, Some(Left)),
        ("Rel_Left", false, false, Some(Left)),
        ("Rel_R", false, false, Some(Right)),
        ("Rel_Right", false, false, Some(Right)),
        ("BiRel_U", false, true, Some(Up)),
        ("BiRel_Up", false, true, Some(Up)),
        ("BiRel_D", false, true, Some(Down)),
        ("BiRel_Down", false, true, Some(Down)),
        ("BiRel_L", false, true, Some(Left)),
        ("BiRel_Left", false, true, Some(Left)),
        ("BiRel_R", false, true, Some(Right)),
        ("BiRel_Right", false, true, Some(Right)),
        ("Rel_Neighbor", false, false, Some(Neighbor)),
        ("Rel_Back_Neighbor", true, false, Some(Neighbor)),
    ];
    for (name, back, bi, hint) in cases {
        let source =
            format!("Person(a, \"A\")\nSystem(b, \"B\")\n{name}(a, b, \"Uses\", \"HTTPS\")");
        let p = c4(&source).unwrap_or_else(|e| panic!("{name}: {e}"));
        let r = &model(&p).relations[0];
        let (from, to) = if back { (1, 0) } else { (0, 1) };
        assert_eq!(r.from, C4Endpoint::Element(from), "{name}");
        assert_eq!(r.to, C4Endpoint::Element(to), "{name}");
        assert_eq!(r.bidirectional, bi, "{name}");
        assert_eq!(r.hint, hint, "{name}");
        assert_eq!(r.label, "Uses", "{name}");
        assert_eq!(r.technology.as_deref(), Some("HTTPS"), "{name}");
        assert_eq!(r.span.line, 5, "{name}");
    }
    let p = c4("Person(a, \"A\")\nRel(a, a, $label=\"Self\", $techn=\"\")").unwrap();
    let r = &model(&p).relations[0];
    assert_eq!((r.label.as_str(), r.technology.as_deref()), ("Self", None));
}

#[test]
fn boundaries_nest_with_forward_aliases_and_boundary_endpoints() {
    let p = c4(concat!(
        "Rel(user, bank, \"Uses\")\n",
        "Rel(bank, user, \"Notifies\")\n",
        "Rel(bank, other, \"Syncs\")\n",
        "Rel(db, bank, \"Belongs\")\n",
        "Person(user, \"User\")\n",
        "Enterprise_Boundary(ent, \"Enterprise\") {\n",
        "  System_Boundary(bank, \"Bank\") {\n",
        "    Container_Boundary(api, \"API\") {\n",
        "      Component(ctl, \"Controller\", \"Rust\")\n",
        "    }\n",
        "    ContainerDb(db, \"Database\", \"SQL\")\n",
        "  }\n",
        "  Boundary(other, \"Other\", \"team\") {\n",
        "  }\n",
        "}\n",
        "Boundary(plain, \"Plain\")\n",
        "System(after, \"After\")",
    ))
    .unwrap();
    let m = model(&p);
    let b: Vec<_> = m
        .boundaries
        .iter()
        .map(|b| (b.alias.as_str(), b.label.as_str(), b.kind.clone(), b.parent))
        .collect();
    assert_eq!(
        b,
        [
            ("ent", "Enterprise", C4BoundaryKind::Enterprise, None),
            ("bank", "Bank", C4BoundaryKind::System, Some(0)),
            ("api", "API", C4BoundaryKind::Container, Some(1)),
            (
                "other",
                "Other",
                C4BoundaryKind::Generic("team".into()),
                Some(0)
            ),
            (
                "plain",
                "Plain",
                C4BoundaryKind::Generic(String::new()),
                None
            ),
        ]
    );
    let e: Vec<_> = m
        .elements
        .iter()
        .map(|e| (e.alias.as_str(), e.boundary))
        .collect();
    assert_eq!(
        e,
        [
            ("user", None),
            ("ctl", Some(2)),
            ("db", Some(1)),
            ("after", None)
        ]
    );
    use C4Endpoint::*;
    let r: Vec<_> = m.relations.iter().map(|r| (r.from, r.to)).collect();
    assert_eq!(
        r,
        [
            (Element(0), Boundary(1)),
            (Boundary(1), Element(0)),
            (Boundary(1), Boundary(3)),
            (Element(2), Boundary(1)),
        ]
    );
    assert_eq!(m.boundaries[2].span.line, 10);
    assert!(!m.legend);
}

#[test]
fn legend_layout_and_title_statements() {
    let p = c4("title Bank\nLAYOUT_TOP_DOWN()\nHIDE_STEREOTYPE()\nPerson(a, \"A\")").unwrap();
    assert!(!model(&p).legend);
    assert_eq!(p.diagrams()[0].title.as_deref(), Some("Bank"));
    for legend in ["SHOW_LEGEND()", "LAYOUT_WITH_LEGEND()"] {
        let p = c4(&format!("Person(a, \"A\")\n{legend}")).unwrap();
        assert!(model(&p).legend, "{legend}");
    }
    let e = err("SHOW_LEGEND($hideStereotype=\"false\")");
    assert_eq!(e.code, DiagnosticCode::UnsupportedFeature, "{e}");
    assert!(e.message.contains("SHOW_LEGEND"), "{e}");
    assert_eq!(err("title A\ntitle B").code, DiagnosticCode::Syntax);
}

#[test]
fn aliases_are_unique_across_elements_and_boundaries() {
    for (source, line) in [
        ("Person(a, \"A\")\nSystem(a, \"B\")", 4),
        ("Person(a, \"A\")\nSystem_Boundary(a, \"B\") {\n}", 4),
        ("System_Boundary(a, \"B\") {\nPerson(a, \"A\")\n}", 4),
        ("Boundary(a, \"B\")\nBoundary(a, \"C\")", 4),
    ] {
        let e = err(source);
        assert_eq!(e.code, DiagnosticCode::DuplicateAlias, "{source}: {e}");
        assert_eq!(e.span.as_ref().unwrap().line, line, "{source}");
        assert!(e.message.contains('a'), "{e}");
    }
}

#[test]
fn unknown_relation_endpoints_are_reported_at_the_relation() {
    let e = err("Person(a, \"A\")\nRel(a, missing, \"x\")\nPerson(b, \"B\")");
    assert_eq!(e.code, DiagnosticCode::UnknownIdentifier, "{e}");
    assert!(e.message.contains("missing"), "{e}");
    assert_eq!(e.span.as_ref().unwrap().line, 4);
}

#[test]
fn malformed_calls_and_unbalanced_braces_are_syntax_errors() {
    for (source, line) in [
        ("}", 3),
        ("Person(a, \"A\")\n}", 4),
        ("System_Boundary(b, \"B\") {\nPerson(a, \"A\")", 3),
        (
            "System_Boundary(b, \"B\") {\nSystem_Boundary(c, \"C\") {\n}",
            3,
        ),
        ("Person(a, \"unterminated)", 3),
        ("Person(a, \"A\"", 3),
        ("Person(a, \"A\") trailing", 3),
        ("Person(a)", 3),
        ("Person()", 3),
        ("Rel(a, b)", 3),
        (
            "Person(a, \"A\", \"D\", \"\", \"\", \"\", \"\", \"extra\")",
            3,
        ),
        (
            "Container(a, \"A\", \"T\", \"D\", \"\", \"\", \"\", \"\", \"extra\")",
            3,
        ),
        ("Person(, \"A\")", 3),
        ("Person(a b, \"A\")", 3),
        ("Person(a, $descr=\"D\", \"A\")", 3),
        ("Person(a, \"A\", $label=\"B\")", 3),
        ("Person(a, \"A\", $descr=\"x\", $descr=\"y\")", 3),
        ("Person(a, \"A\" \"B\")", 3),
        ("Person(a, A\"B\")", 3),
        ("{", 3),
    ] {
        let e = err(source);
        assert_eq!(e.code, DiagnosticCode::Syntax, "{source}: {e}");
        assert_eq!(e.span.as_ref().unwrap().line, line, "{source}");
    }
}

#[test]
fn excluded_macros_arguments_and_statements_are_unsupported() {
    for (source, name) in [
        (
            "AddElementTag(\"v1\", $bgColor=\"#d73027\")",
            "AddElementTag",
        ),
        ("AddRelTag(\"async\", $lineStyle=\"x\")", "AddRelTag"),
        ("AddBoundaryTag(\"x\")", "AddBoundaryTag"),
        (
            "UpdateElementStyle(person, $bgColor=\"red\")",
            "UpdateElementStyle",
        ),
        ("UpdateRelStyle(\"red\", \"blue\")", "UpdateRelStyle"),
        (
            "UpdateBoundaryStyle($bgColor=\"red\")",
            "UpdateBoundaryStyle",
        ),
        ("LAYOUT_LEFT_RIGHT()", "LAYOUT_LEFT_RIGHT"),
        ("LAYOUT_LANDSCAPE()", "LAYOUT_LANDSCAPE"),
        ("LAYOUT_AS_SKETCH()", "LAYOUT_AS_SKETCH"),
        ("SET_SKETCH_STYLE($bgColor=\"x\")", "SET_SKETCH_STYLE"),
        ("SHOW_FLOATING_LEGEND()", "SHOW_FLOATING_LEGEND"),
        ("SHOW_PERSON_OUTLINE()", "SHOW_PERSON_OUTLINE"),
        ("SHOW_PERSON_SPRITE()", "SHOW_PERSON_SPRITE"),
        ("SHOW_PERSON_PORTRAIT()", "SHOW_PERSON_PORTRAIT"),
        ("Person(a, \"A\")\nPerson(b, \"B\")\nLay_R(a, b)", "Lay_R"),
        ("Lay_Distance(a, b, 1)", "Lay_Distance"),
        ("Deployment_Node(n, \"N\") {\n}", "Deployment_Node"),
        ("Node(n, \"N\")", "Node"),
        ("RelIndex(1, a, b, \"x\")", "RelIndex"),
        ("Person(a, \"A\", $sprite=\"robot\")", "$sprite"),
        ("Person(a, \"A\", \"D\", \"robot\")", "$sprite"),
        ("Person(a, \"A\", $tags=\"v1\")", "$tags"),
        ("Person(a, \"A\", $link=\"https://x\")", "$link"),
        ("System(a, \"A\", $baseShape=\"rectangle\")", "$baseShape"),
        ("Person(a, \"A\", $type=\"x\")", "$type"),
        ("Person(a, \"A\", $unknown=\"x\")", "$unknown"),
        ("Person(a, \"A\")\nRel(a, a, \"x\", $tags=\"t\")", "$tags"),
        ("Person(a, $alias)", "variable"),
        ("Person(a, \"A\") {\n}", "Person"),
        ("rectangle \"x\" as r", "rectangle"),
        ("Person(a, \"A\")\nPerson(b, \"B\")\na --> b", "a --> b"),
        ("note \"x\" as N", "note"),
        ("hide stereotype", "hide stereotype"),
        ("participant_like(a)", "participant_like"),
    ] {
        let e = err(source);
        assert_eq!(e.code, DiagnosticCode::UnsupportedFeature, "{source}: {e}");
        assert!(e.message.contains(name), "{source}: {e}");
    }
}

#[test]
fn excluded_libraries_and_directives_are_unsupported() {
    for library in [
        "!include <C4/C4_Deployment>",
        "!include <C4/C4_Dynamic.puml>",
        "!include <C4/C4_Sequence>",
        "!include <C4/C4>",
        "!includeurl https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Dynamic.puml",
    ] {
        let e = compile(&format!("{library}\nPerson(a, \"A\")")).unwrap_err();
        assert_eq!(e.code, DiagnosticCode::UnsupportedFeature, "{library}: {e}");
        assert!(e.message.contains("C4"), "{library}: {e}");
        assert_eq!(e.span.as_ref().unwrap().line, 2, "{library}");
    }
    for directive in ["!procedure $x()", "!define X", "!$v = 1", "!theme plain"] {
        let e = c4(directive).unwrap_err();
        assert_eq!(
            e.code,
            DiagnosticCode::UnsupportedFeature,
            "{directive}: {e}"
        );
    }
}

#[test]
fn macros_require_the_library_level_that_defines_them() {
    let ok =
        compile("!include <C4/C4_Container>\nContainer(c, \"C\")\nContainer_Boundary(b, \"B\")")
            .unwrap();
    assert_eq!(model(&ok).elements.len(), 1);
    for (source, name) in [
        ("!include <C4/C4_Context>\nContainer(c, \"C\")", "Container"),
        (
            "!include <C4/C4_Context>\nContainer_Boundary(b, \"B\")",
            "Container_Boundary",
        ),
        (
            "!include <C4/C4_Container>\nComponentDb(c, \"C\")",
            "ComponentDb",
        ),
        ("Person(a, \"A\")\n!include <C4/C4_Context>", "Person"),
    ] {
        let e = compile(source).unwrap_err();
        assert_eq!(e.code, DiagnosticCode::Syntax, "{source}: {e}");
        assert!(e.message.contains(name), "{source}: {e}");
        let line = if source.starts_with('!') { 3 } else { 2 };
        assert_eq!(e.span.as_ref().unwrap().line, line, "{source}");
    }
}

#[test]
fn boundary_self_relations_are_rejected() {
    let e = err("System_Boundary(b, \"B\") {\nPerson(a, \"A\")\n}\nRel(b, b, \"loop\")");
    assert_eq!(e.code, DiagnosticCode::UnsupportedFeature, "{e}");
    assert!(e.message.contains("itself"), "{e}");
    assert_eq!(e.span.as_ref().unwrap().line, 6);
}

#[test]
fn included_lines_keep_provenance_on_items_and_errors() {
    let resolver = MemoryResolver::new([
        ("parts", "Person(a, \"A\")\nRel(a, b, \"x\")"),
        ("broken", "Person(a, \"A\"\n"),
        ("lib", "!include <C4/C4_Container>"),
    ]);
    let p = compile_with(
        "!include <C4/C4_Context>\n!include parts\nSystem(b, \"B\")",
        Options::default(),
        &resolver,
    )
    .unwrap();
    let m = model(&p);
    assert_eq!(m.elements[0].span.source, "parts");
    assert_eq!(m.elements[0].context.len(), 1);
    assert!(m.elements[0].context[0].message.contains("parts"));
    assert_eq!(m.relations[0].span.source, "parts");
    assert_eq!(m.relations[0].context.len(), 1);
    assert!(m.elements[1].context.is_empty());
    let e = compile_with(
        "!include <C4/C4_Context>\n!include broken",
        Options::default(),
        &resolver,
    )
    .unwrap_err();
    assert_eq!(e.code, DiagnosticCode::Syntax, "{e}");
    assert_eq!(e.span.as_ref().unwrap().source, "broken");
    assert!(e.context[0].message.contains("broken"));
    // The library include itself may come from an included file.
    let p = compile_with(
        "!include lib\nContainer(c, \"C\")",
        Options::default(),
        &resolver,
    )
    .unwrap();
    assert_eq!(model(&p).elements[0].kind, C4ElementKind::Container);
}

#[test]
fn budgets_are_charged_before_insertion_including_buffered_relations() {
    let source =
        "Person(a, \"A\")\nSystem_Boundary(b, \"B\") {\n}\nRel(a, b, \"x\")\nRel(b, a, \"y\")";
    let mut options = Options::default();
    options.limits.elements = 4;
    let p = compile_with(
        &format!("{INCLUDE}\n{source}"),
        options.clone(),
        &DenyIncludes,
    )
    .unwrap();
    assert_eq!(model(&p).relations.len(), 2);
    options.limits.elements = 3;
    let e = compile_with(
        &format!("{INCLUDE}\n{source}"),
        options.clone(),
        &DenyIncludes,
    )
    .unwrap_err();
    assert_eq!(e.code, DiagnosticCode::ResourceLimit, "{e}");
    assert_eq!(
        e.span.as_ref().unwrap().line,
        7,
        "relations are charged when buffered"
    );
    options.limits.elements = 1;
    let e = compile_with(&format!("{INCLUDE}\n{source}"), options, &DenyIncludes).unwrap_err();
    assert_eq!(e.code, DiagnosticCode::ResourceLimit, "{e}");
    assert_eq!(e.span.as_ref().unwrap().line, 4, "boundaries are charged");
}

#[test]
fn rendering_reports_the_missing_renderer_explicitly() {
    let e = render_svg(
        &format!("@startuml\n{INCLUDE}\nPerson(a, \"A\")\n@enduml"),
        &Options::default(),
    )
    .unwrap_err();
    assert_eq!(e.code, DiagnosticCode::UnsupportedFeature);
    assert!(e.message.contains("C4"), "{e}");
}

#[test]
fn c4_include_selects_c4_in_either_position() {
    for source in [
        "!include <C4/C4_Container>\nPerson(a, \"A\")",
        "title T\nskinparam defaultFontSize 12\n!include <C4/C4_Container.puml>\nPerson(a, \"A\")",
        "!includeurl https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/v2.13.0/C4_Container.puml\nPerson(a, \"A\")",
        "!include https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Context.puml\nPerson(a, \"A\")",
        "!include <C4/C4_Context>",
    ] {
        let p = compile(source).unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(family(&p), "c4", "{source}");
    }
    // A late include still selects C4; the parser then reports the early macro precisely.
    let e = compile("Person(a, \"A\")\n!include <C4/C4_Context>").unwrap_err();
    assert_eq!(e.code, DiagnosticCode::Syntax, "{e}");
    assert!(e.message.contains("before"), "{e}");
}

#[test]
fn c4_macros_without_the_include_keep_existing_diagnostics() {
    for source in [
        "Person(customer, \"Customer\")",
        "Rel(a, b, \"Uses\")",
        "System_Boundary(b, \"B\") {",
    ] {
        let e = compile(source).unwrap_err();
        assert_eq!(e.code, DiagnosticCode::UnsupportedFeature, "{source}");
        assert_eq!(
            e.message,
            format!("unsupported sequence statement: {source}"),
            "{source}"
        );
    }
    // Family-looking calls without the include keep their former family markers.
    let e = compile("Rel(a) --> (Go)\nclass X").unwrap_err();
    assert_eq!(e.code, DiagnosticCode::AmbiguousFamily, "{e}");
}

#[test]
fn c4_with_another_family_is_ambiguous_at_the_first_conflict() {
    for (source, line) in [
        ("!include <C4/C4_Context>\nparticipant A", 3),
        ("participant A\n!include <C4/C4_Context>", 3),
        ("!include <C4/C4_Context>\nPerson(a, \"A\")\nclass X", 4),
        ("!include <C4/C4_Context>\n[A] --> [B]", 3),
        ("!include <C4/C4_Context>\n(Use) --> (Case)", 3),
        ("!include <C4/C4_Context>\nstart", 3),
        ("!include <C4/C4_Context>\nstate S", 3),
        ("!include <C4/C4_Context>\nobject O", 3),
        ("!include <C4/C4_Context>\nactor A", 3),
        ("!include <C4/C4_Context>\nusecase U", 3),
        ("!include <C4/C4_Context>\n[*] --> S", 3),
        (
            "!include <C4/C4_Context>\nclass X {\nPerson(a, \"A\")\n}",
            3,
        ),
    ] {
        let e = compile(source).unwrap_err();
        assert_eq!(e.code, DiagnosticCode::AmbiguousFamily, "{source}: {e}");
        assert!(e.message.contains("C4"), "{source}: {e}");
        assert_eq!(e.span.as_ref().unwrap().line, line, "{source}");
    }
}

#[test]
fn family_looking_text_inside_c4_calls_is_literal() {
    let p = c4(concat!(
        "Person(a, \"class Foo\", \"participant B\")\n",
        "Container(c, \"[Api]\", \"state\", \"[*] --> [B]\")\n",
        "System(s, \"(Use) --> (Case)\", \"start\")\n",
        "Rel(a, c, \"x) --> (Go\")\n",
        "Rel(c, s, \"usecase U\", \"[Q] --> (R)\")\n",
        "Rel(s, a, \"note over A\")\n",
        "Rel(a, s, \":act\")",
    ))
    .unwrap();
    assert_eq!(model(&p).relations.len(), 4);
}

#[test]
fn c4_looking_text_in_other_families_never_selects_c4() {
    for (source, expected) in [
        ("A -> B : Person(a, \"x\")", "sequence"),
        ("A -> B : !include <C4/C4_Container>", "sequence"),
        (
            "participant \"Person(a, x)\" as P\nP -> P : Rel(a, b, \"c\")",
            "sequence",
        ),
        (
            "note over A\nPerson(a, \"x\")\nRel(a, b, \"c\")\nend note",
            "sequence",
        ),
        ("class X {\nPerson(a, \"b\")\nRel(a, b)\n}", "class"),
        ("object O {\nx = Rel(a, b)\n}", "object"),
        ("start\n:Person(a,\nRel(a, b, \"c\"));\nstop", "activity"),
        ("[A] --> [B] : Rel(a, b, \"x\")", "component"),
        ("state S\nS : Person(a, \"A\")", "state"),
    ] {
        let p = compile(source).unwrap_or_else(|e| panic!("{source}: {e}"));
        assert_eq!(family(&p), expected, "{source}");
    }
}
