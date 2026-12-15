//! C4-PlantUML frontend: macro subset, model, diagnostics and family selection.
use plantuml_rs::adapters::memory::{DenyIncludes, MemoryResolver};
use plantuml_rs::*;
mod common;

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
}

#[test]
fn unknown_string_escapes_stay_literal_and_decode_once() {
    // Source bytes: C:\temp, \\temp (escaped backslash, then temp), trailing escaped backslash.
    let p = c4(concat!(
        "Person(a, \"C:\\temp\")\n",
        "Person(b, \"\\\\temp\")\n",
        "Person(c, \"end\\\\\")\n",
        "Person(d, \"\\\\n\\\\t\")\n",
        "Person(e, \"\\q\\n\")",
    ))
    .unwrap();
    let labels: Vec<_> = model(&p)
        .elements
        .iter()
        .map(|e| e.label.as_str())
        .collect();
    assert_eq!(labels, ["C:\\temp", "\\temp", "end\\", "\\n\\t", "\\q\n"]);
}

#[test]
fn relations_normalize_back_and_record_hints() {
    use C4Direction::*;
    let cases: [(&str, bool, bool, Option<C4Direction>); 22] = [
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
        ("BiRel_Neighbor", false, true, Some(Neighbor)),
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
fn birel_neighbor_draws_arrowheads_at_both_ends_like_birel() {
    let heads_for = |relation: &str| {
        let body = format!("Person(a, \"Alice\")\nSystem(b, \"Bank\")\n{relation}(a, b, \"Uses\")");
        let p = laid_out(&body, 14.0);
        heads(&p.scenes()[0]).len()
    };
    assert_eq!(heads_for("BiRel"), 2);
    assert_eq!(heads_for("BiRel_Neighbor"), 2);
    assert_eq!(heads_for("Rel_Neighbor"), 1);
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

// Rendering: measured scene geometry at extreme fonts.

const FONTS: [f64; 4] = [4.0, 14.0, 48.0, 256.0];
const WHITE: &str = "#FFFFFF";
const BLACK: &str = "#000000";
const E: f64 = 0.01;

fn laid_out_with(body: &str, options: Options, measurer: &impl TextMeasurer) -> Pipeline<LaidOut> {
    compile_with(&format!("{INCLUDE}\n{body}"), options, &DenyIncludes)
        .unwrap_or_else(|e| panic!("{e}"))
        .layout(measurer)
        .unwrap_or_else(|e| panic!("{e}"))
}
fn laid_out(body: &str, font: f64) -> Pipeline<LaidOut> {
    let mut options = Options::default();
    options.presentation.font_size = font;
    laid_out_with(body, options, &BundledFont)
}
fn texts(scene: &Scene) -> Vec<(&str, Bounds, &TextStyle)> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Text { text, style, .. } => Some((text.as_str(), p.bounds(), style)),
            _ => None,
        })
        .collect()
}
/// The single text primitive with this content.
fn text_named<'a>(scene: &'a Scene, wanted: &str) -> (Bounds, &'a TextStyle) {
    let found: Vec<_> = texts(scene)
        .into_iter()
        .filter(|(t, ..)| *t == wanted)
        .collect();
    assert_eq!(found.len(), 1, "text {wanted:?}");
    (found[0].1, found[0].2)
}
/// Element envelopes: rounded rectangles and cylinder silhouettes, with fill and whether
/// the envelope is a rounded rectangle.
fn envelopes(scene: &Scene) -> Vec<(Bounds, &str, bool)> {
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::RoundedRect {
                bounds, fill, role, ..
            } if role == "c4-element" => Some((*bounds, fill.as_str(), true)),
            Primitive::Polygon { points, fill } if points.len() > 3 => {
                Some((p.bounds(), fill.as_str(), false))
            }
            _ => None,
        })
        .collect()
}
fn inside(inner: &Bounds, outer: &Bounds, pad: f64) -> bool {
    inner.x - outer.x >= pad - E
        && inner.y - outer.y >= pad - E
        && outer.x + outer.width - (inner.x + inner.width) >= pad - E
        && outer.y + outer.height - (inner.y + inner.height) >= pad - E
}
/// The envelope of the element whose bold name is `name`.
fn element<'a>(scene: &'a Scene, name: &str) -> (Bounds, &'a str, bool) {
    let (text, style) = text_named(scene, name);
    assert_eq!(style.weight, FontWeight::Bold, "{name}");
    let found: Vec<_> = envelopes(scene)
        .into_iter()
        .filter(|(b, ..)| inside(&text, b, 0.0))
        .collect();
    assert_eq!(found.len(), 1, "envelope of {name}");
    found[0]
}
fn is_closed_rect(points: &[Point]) -> bool {
    points.len() == 5
        && points[0] == points[4]
        && points
            .windows(2)
            .all(|s| (s[0].x - s[1].x).abs() < E || (s[0].y - s[1].y).abs() < E)
}
/// Boundary outlines: closed dashed rectangles outside the legend.
fn boundaries(scene: &Scene) -> Vec<Bounds> {
    let legend = common::rects_with_role(scene, &["c4-legend"]);
    scene
        .primitives()
        .iter()
        .filter_map(|p| match p {
            Primitive::Polyline {
                points,
                dashed: true,
            } if is_closed_rect(points) => Some(p.bounds()),
            _ => None,
        })
        .filter(|b| !legend.iter().any(|l| inside(b, l, 0.0)))
        .collect()
}
/// The smallest boundary containing the bold header label `label`.
fn boundary(scene: &Scene, label: &str) -> Bounds {
    let (text, style) = text_named(scene, label);
    assert_eq!(style.weight, FontWeight::Bold, "{label}");
    boundaries(scene)
        .into_iter()
        .filter(|b| inside(&text, b, 0.0))
        .min_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
        .unwrap_or_else(|| panic!("boundary of {label}"))
}
fn orthogonal(points: &[Point]) -> bool {
    points
        .windows(2)
        .all(|s| (s[0].x - s[1].x).abs() < E || (s[0].y - s[1].y).abs() < E)
}
/// Relation routes: solid orthogonal polylines.
fn routes(scene: &Scene) -> Vec<Vec<Point>> {
    common::polylines_with(scene, false)
        .into_iter()
        .filter(|p| p.len() >= 2 && orthogonal(p))
        .collect()
}
/// Open arrowheads: solid two-segment polylines with diagonal wings; the tip is the middle.
fn heads(scene: &Scene) -> Vec<Vec<Point>> {
    common::polylines_with(scene, false)
        .into_iter()
        .filter(|p| p.len() == 3 && !orthogonal(p))
        .collect()
}
fn on_border(b: &Bounds, p: Point) -> bool {
    common::on_boundary(b, p)
}

#[test]
fn elements_use_the_c4_palette_shapes_and_text_colors() {
    let body = concat!(
        "Person(p, \"Pn\")\nPerson_Ext(pe, \"P\")\nSystem(s, \"Sn\")\nSystem_Ext(se, \"Se\")\n",
        "Container(c, \"Cn\")\nContainerDb(cd, \"Cd\")\nContainerQueue(cq, \"Cq\")\n",
        "Component(k, \"Kn\")\nComponent_Ext(ke, \"Ke\")\nComponentDb_Ext(kd, \"Kd\")\n",
        "SystemQueue_Ext(sq, \"Sq\")",
    );
    let cases = [
        ("Pn", "#08427B", WHITE, true),
        ("P", "#999999", WHITE, true),
        ("Sn", "#1168BD", WHITE, true),
        ("Se", "#999999", WHITE, true),
        ("Cn", "#438DD5", WHITE, true),
        ("Cd", "#438DD5", WHITE, false),
        ("Cq", "#438DD5", WHITE, false),
        ("Kn", "#85BBF0", BLACK, true),
        ("Ke", "#999999", WHITE, true),
        ("Kd", "#999999", WHITE, false),
        ("Sq", "#999999", WHITE, false),
    ];
    for font in FONTS {
        let p = laid_out(body, font);
        let scene = &p.scenes()[0];
        assert_eq!(envelopes(scene).len(), cases.len(), "font {font}");
        for (name, fill, color, rounded) in cases {
            let (b, f, r) = element(scene, name);
            assert_eq!((f, r), (fill, rounded), "{name} at {font}");
            let (_, style) = text_named(scene, name);
            assert_eq!(style.color, color, "{name}");
            assert!((style.size - 1.15 * font).abs() < 1e-9, "{name}");
            if !rounded {
                // A cylinder lid: a curved polyline spanning the full width (database) or the
                // full height (queue) of the silhouette.
                let lids: Vec<_> = common::polylines_with(scene, false)
                    .into_iter()
                    .filter(|l| l.len() > 3 && !orthogonal(l))
                    .map(|l| bounds_of(&l))
                    .filter(|l| inside(l, &b, 0.0))
                    .collect();
                assert_eq!(lids.len(), 1, "{name} lid");
                let lid = lids[0];
                let database = name.ends_with('d');
                if database {
                    assert!(
                        (lid.width - b.width).abs() < E && lid.height > 0.0,
                        "{name}"
                    );
                } else {
                    assert!(
                        (lid.height - b.height).abs() < E && lid.width > 0.0,
                        "{name}"
                    );
                }
            }
        }
        // Person glyphs: a head inside the envelope, above the name.
        for name in ["Pn", "P"] {
            let (b, ..) = element(scene, name);
            let (text, _) = text_named(scene, name);
            let heads: Vec<_> = scene
                .primitives()
                .iter()
                .filter(|p| matches!(p, Primitive::Ellipse { .. }))
                .map(Primitive::bounds)
                .filter(|e| inside(e, &b, 0.0) && e.y + e.height <= text.y + E)
                .collect();
            assert_eq!(heads.len(), 1, "{name} glyph at {font}");
            let shoulders = common::rects_with_role(scene, &["c4-glyph"])
                .into_iter()
                .filter(|s| inside(s, &b, 0.0) && s.y + s.height <= text.y + E)
                .count();
            assert_eq!(shoulders, 1, "{name} shoulders at {font}");
        }
    }
}

fn bounds_of(points: &[Point]) -> Bounds {
    Primitive::Polyline {
        points: points.to_vec(),
        dashed: false,
    }
    .bounds()
}

#[test]
fn element_text_is_styled_wrapped_measured_and_inside() {
    let description = "Serves the public JSON interface for mobile and web clients over HTTPS";
    let body = format!(
        "Container(api, \"API\", \"Rust, Axum\", \"{description}\")\nPerson(u, \"User\", \"A user\")\nSystemDb(s, \"Store\", $descr=\"Keeps everything that matters\")"
    );
    for font in FONTS {
        let p = laid_out(&body, font);
        let scene = &p.scenes()[0];
        let (b, ..) = element(scene, "API");
        let (name, _) = text_named(scene, "API");
        let (tech, style) = text_named(scene, "[Rust, Axum]");
        assert_eq!(
            (style.weight, style.style, style.color.as_str()),
            (FontWeight::Regular, FontStyle::Italic, WHITE)
        );
        assert!((style.size - 0.85 * font).abs() < 1e-9);
        assert!(name.y + name.height <= tech.y + E, "name above technology");
        let lines: Vec<_> = texts(scene)
            .into_iter()
            .filter(|(t, r, _)| inside(r, &b, 0.0) && !["API", "[Rust, Axum]"].contains(t))
            .collect();
        let joined: Vec<_> = lines.iter().map(|(t, ..)| *t).collect();
        assert_eq!(joined.join(" "), description, "font {font}");
        if font == 14.0 {
            assert!(lines.len() > 1, "description wraps");
        }
        for (t, r, s) in &lines {
            assert_eq!(
                (s.weight, s.style),
                (FontWeight::Regular, FontStyle::Normal)
            );
            assert!((s.size - font).abs() < 1e-9);
            assert!(
                r.width <= 200.0 + E || !t.contains(' '),
                "{t:?} exceeds the wrap"
            );
            assert!(
                tech.y + tech.height <= r.y + E,
                "technology above description"
            );
        }
        // Every run lies inside its element with padding.
        for name in ["API", "User", "Store"] {
            let (b, ..) = element(scene, name);
            for (_, r, _) in texts(scene)
                .into_iter()
                .filter(|(_, r, _)| inside(r, &b, 0.0))
            {
                assert!(
                    inside(&r, &b, 4.0),
                    "{name} run {r:?} near the edge of {b:?}"
                );
            }
        }
        // Every run was measured with the face it is drawn with.
        for p in scene.primitives() {
            if let Primitive::Text {
                text,
                style,
                metrics,
                ..
            } = p
            {
                let m = BundledFont.measure(text, style).unwrap();
                assert_eq!(m.width, metrics.width, "{text}");
                assert_eq!(m.ascent, metrics.ascent, "{text}");
            }
        }
    }
}

const EXAMPLE: &str = concat!(
    "title Internet banking\n",
    "Person(customer, \"Customer\", \"A bank customer\")\n",
    "System_Ext(mail, \"Mail system\", \"Delivers e-mail\")\n",
    "Enterprise_Boundary(ent, \"Enterprise\") {\n",
    "  System_Boundary(bank, \"Internet Banking\") {\n",
    "    Container(web, \"Web App\", \"Java, Spring\", \"Delivers content\")\n",
    "    ContainerDb(db, \"Database\", \"PostgreSQL\", \"Stores accounts\")\n",
    "  }\n",
    "  System_Boundary(ops, \"Operations\") {\n",
    "    ContainerQueue(q, \"Events\", \"Kafka\")\n",
    "  }\n",
    "}\n",
    "Rel(customer, web, \"Uses\", \"HTTPS\")\n",
    "Rel_R(web, db, \"Reads/writes\", \"JDBC\")\n",
    "Rel_Back(mail, web, \"Sends e-mail\")\n",
    "Rel(db, q, \"Publishes\")\n",
    "Rel(customer, ops, \"Audits\")\n",
    "SHOW_LEGEND()",
);
const EXAMPLE_LABELS: [&str; 7] = [
    "Uses",
    "[HTTPS]",
    "Reads/writes",
    "[JDBC]",
    "Sends e-mail",
    "Publishes",
    "Audits",
];

#[test]
fn boundaries_are_dashed_nested_and_headed() {
    for font in FONTS {
        let p = laid_out(EXAMPLE, font);
        let scene = &p.scenes()[0];
        assert_eq!(boundaries(scene).len(), 3, "font {font}");
        let ent = boundary(scene, "Enterprise");
        let bank = boundary(scene, "Internet Banking");
        let ops = boundary(scene, "Operations");
        for (b, members) in [
            (ent, &["Web App", "Database", "Events"][..]),
            (bank, &["Web App", "Database"][..]),
            (ops, &["Events"][..]),
        ] {
            for m in members {
                assert!(inside(&element(scene, m).0, &b, 8.0), "{m} in {b:?}");
            }
        }
        for name in ["Customer", "Mail system"] {
            let e = element(scene, name).0;
            assert!(common::rect_gap_at_least(&e, &ent, 0.0), "{name} outside");
        }
        assert!(
            inside(&bank, &ent, 1.0) && inside(&ops, &ent, 1.0),
            "nested"
        );
        assert!(
            common::rect_gap_at_least(&bank, &ops, 1.0),
            "siblings disjoint"
        );
        let elements: Vec<_> = envelopes(scene).into_iter().map(|e| e.0).collect();
        let labels: Vec<_> = EXAMPLE_LABELS
            .iter()
            .map(|l| text_named(scene, l).0)
            .collect();
        for (header, caption, b) in [
            ("Enterprise", "[enterprise]", ent),
            ("Internet Banking", "[system]", bank),
            ("Operations", "[system]", ops),
        ] {
            let (h, style) = text_named(scene, header);
            assert_eq!(style.weight, FontWeight::Bold);
            let captions: Vec<_> = texts(scene)
                .into_iter()
                .filter(|(t, r, _)| *t == caption && inside(r, &b, 0.0))
                .map(|(_, r, _)| r)
                .filter(|r| r.y >= h.y + h.height - E && r.y - (h.y + h.height) <= 4.0 + E)
                .collect();
            assert_eq!(captions.len(), 1, "{caption} under {header}");
            for t in [h, captions[0]] {
                assert!(inside(&t, &b, 4.0), "{header} header inside");
                for e in elements.iter().chain(&labels) {
                    assert!(common::rect_gap_at_least(&t, e, 0.0), "{header} clear");
                }
            }
        }
    }
}

#[test]
fn relations_have_open_heads_two_line_labels_and_boundary_ends() {
    let body = concat!(
        "Person(a, \"Alice\")\n",
        "System_Boundary(bank, \"Bank\") {\n",
        "  Container(web, \"Web\", \"Java\")\n",
        "  ContainerDb(db, \"Db\", \"SQL\")\n",
        "}\n",
        "System(m, \"Mail\")\n",
        "Rel(a, web, \"Uses\", \"HTTPS\")\n",
        "Rel_Back(m, web, \"Sends\")\n",
        "BiRel(web, db, \"Reads\", \"JDBC\")\n",
        "Rel(a, bank, \"Visits\")\n",
        "Rel(bank, m, \"Notifies\")",
    );
    for font in FONTS {
        let p = laid_out(body, font);
        let scene = &p.scenes()[0];
        let elements: Vec<_> = envelopes(scene).into_iter().map(|e| e.0).collect();
        let bank = boundary(scene, "Bank");
        let routes = routes(scene);
        assert_eq!(routes.len(), 5, "font {font}");
        for r in &routes {
            for (i, s) in r.windows(2).enumerate() {
                for e in &elements {
                    assert!(!common::segment_hits(e, s[0], s[1], -E), "route enters");
                    if i != 0 && i != r.len() - 2 {
                        assert!(!common::segment_hits(e, s[0], s[1], E), "route touches");
                    }
                }
            }
        }
        let heads = heads(scene);
        assert_eq!(heads.len(), 6, "font {font}");
        let tips_on = |b: &Bounds| heads.iter().filter(|h| on_border(b, h[1])).count();
        let owners = [("Alice", 0), ("Web", 2), ("Db", 1), ("Mail", 2)];
        for (name, count) in owners {
            assert_eq!(tips_on(&element(scene, name).0), count, "{name} at {font}");
        }
        assert_eq!(tips_on(&bank), 1, "bank heads at {font}");
        for h in &heads {
            assert!(
                routes
                    .iter()
                    .any(|r| r[0] == h[1] || r[r.len() - 1] == h[1])
            );
            for wing in [h[0], h[2]] {
                let d = (wing.x - h[1].x).hypot(wing.y - h[1].y);
                assert!((d - 9.0f64.hypot(4.5)).abs() < 1e-6);
            }
        }
        let border_ends = routes
            .iter()
            .flat_map(|r| [r[0], r[r.len() - 1]])
            .filter(|p| {
                ((p.y - bank.y).abs() < E || (p.y - bank.y - bank.height).abs() < E)
                    && p.x > bank.x
                    && p.x < bank.x + bank.width
            })
            .count();
        assert_eq!(border_ends, 2, "boundary ends at {font}");
        let (uses, style) = text_named(scene, "Uses");
        assert_eq!(style.weight, FontWeight::Bold);
        let (techn, style) = text_named(scene, "[HTTPS]");
        assert_eq!(
            (style.weight, style.style),
            (FontWeight::Regular, FontStyle::Italic)
        );
        assert!((style.size - 0.85 * font).abs() < 1e-9);
        assert!(techn.y >= uses.y + uses.height - E && techn.y - uses.y < 2.0 * font + 8.0);
        let labels: Vec<_> = [
            "Uses", "[HTTPS]", "Sends", "Reads", "[JDBC]", "Visits", "Notifies",
        ]
        .iter()
        .map(|l| text_named(scene, l).0)
        .collect();
        for (i, l) in labels.iter().enumerate() {
            common::assert_label_clear(&elements, l, 4.0);
            for o in &labels[i + 1..] {
                assert!(common::rect_gap_at_least(l, o, 0.0), "labels overlap");
            }
            for h in &heads {
                assert!(
                    common::rect_gap_at_least(l, &bounds_of(h), 0.0),
                    "label on head"
                );
            }
        }
    }
}

/// Nested, sibling and empty boundaries with element, boundary, back, self and rank-skipping
/// relations, several of them ending under or inside headed boundaries.
const RICH: &str = concat!(
    "Person(user, \"Customer\", \"A customer of the bank with a very long description that wraps\")\n",
    "Person_Ext(auditor, \"Auditor\")\n",
    "System_Ext(mail, \"Mail system\", \"Sends e-mail\")\n",
    "Enterprise_Boundary(ent, \"Bank Enterprise\") {\n",
    "  System_Boundary(bank, \"Internet Banking\") {\n",
    "    Container(web, \"Web App\", \"Java, Spring\", \"Delivers content\")\n",
    "    ContainerDb(db, \"Database\", \"PostgreSQL\", \"Stores accounts\")\n",
    "    ContainerQueue(q, \"Events\", \"Kafka\", \"Domain events\")\n",
    "    Container_Boundary(api, \"API\") {\n",
    "      Component(ctl, \"Controller\", \"Rust\", \"Handles requests\")\n",
    "      ComponentDb_Ext(cache, \"Cache\", \"Redis\")\n",
    "    }\n",
    "  }\n",
    "  System_Boundary(ops, \"Operations\") {\n",
    "    SystemQueue(alerts, \"Alerts\")\n",
    "  }\n",
    "  Boundary(team, \"Empty\", \"team\") {\n",
    "  }\n",
    "}\n",
    "Rel(user, web, \"Uses\", \"HTTPS\")\n",
    "Rel_R(web, db, \"Reads/writes\", \"JDBC\")\n",
    "Rel_Back(mail, web, \"Sends e-mail\")\n",
    "BiRel(ctl, cache, \"Caches\")\n",
    "Rel(web, ctl, \"Calls\", \"JSON\")\n",
    "Rel(ctl, ctl, \"Retries\")\n",
    "Rel(auditor, bank, \"Audits\")\n",
    "Rel(bank, alerts, \"Raises\")\n",
    "Rel(ctl, api, \"Reports\")\n",
    "Rel(q, team, \"Feeds\")\n",
    "Rel(db, q, \"Publishes\")\n",
    "SHOW_LEGEND()",
);

#[test]
fn routes_never_cross_boundary_header_text() {
    let headers = [
        "Bank Enterprise",
        "Enterprise",
        "[enterprise]",
        "Internet Banking",
        "[system]",
        "API",
        "[container]",
        "Operations",
        "Empty",
        "[team]",
    ];
    for (body, count) in [(RICH, 10), (EXAMPLE, 6)] {
        for font in FONTS {
            let p = laid_out(body, font);
            let scene = &p.scenes()[0];
            let legend = common::rects_with_role(scene, &["c4-legend"]);
            let texts: Vec<Bounds> = texts(scene)
                .into_iter()
                .filter(|(t, r, _)| {
                    headers.contains(t) && !legend.iter().any(|l| inside(r, l, 0.0))
                })
                .map(|(_, r, _)| r)
                .collect();
            assert_eq!(texts.len(), count, "font {font}");
            for route in routes(scene) {
                for s in route.windows(2) {
                    for t in &texts {
                        assert!(
                            !common::segment_hits(t, s[0], s[1], 0.0),
                            "font {font}: route {route:?} crosses header {t:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn element_self_relations_render_as_loops() {
    let body = "System_Boundary(b, \"B\") {\n  Container(c, \"Poller\")\n}\nRel(c, c, \"Polls\")";
    for font in FONTS {
        let p = laid_out(body, font);
        let scene = &p.scenes()[0];
        let (c, ..) = element(scene, "Poller");
        let routes = routes(scene);
        assert_eq!(routes.len(), 1);
        let r = &routes[0];
        assert_eq!(r.len(), 5, "loop {r:?}");
        assert!(on_border(&c, r[0]) && on_border(&c, r[4]));
        let heads = heads(scene);
        assert_eq!(heads.len(), 1);
        assert!(on_border(&c, heads[0][1]));
        common::assert_label_clear(&[c], &text_named(scene, "Polls").0, 4.0);
    }
}

#[test]
fn legend_lists_exactly_the_kinds_used_right_of_the_graph() {
    let body = concat!(
        "Person(p, \"P\")\nContainer_Ext(x, \"X\")\nContainerDb(d, \"D\")\n",
        "System_Boundary(b, \"B\") {\n  Component(k, \"K\")\n}\n",
        "Boundary(g, \"G\", \"team\") {\n}\nRel(p, b, \"uses\")\n",
    );
    let expected = [
        ("person", Some("#08427B")),
        ("container", Some("#438DD5")),
        ("external container", Some("#999999")),
        ("component", Some("#85BBF0")),
        ("system boundary", None),
        ("boundary", None),
    ];
    for font in FONTS {
        for legend in ["SHOW_LEGEND()", "LAYOUT_WITH_LEGEND()"] {
            let p = laid_out(&format!("{body}{legend}"), font);
            let scene = &p.scenes()[0];
            let index = scene
                .primitives()
                .iter()
                .position(|p| matches!(p, Primitive::Rect { role, .. } if role == "c4-legend"))
                .expect("legend box");
            let frame = scene.primitives()[index].bounds();
            for p in &scene.primitives()[..index] {
                let b = p.bounds();
                assert!(
                    b.x + b.width + 20.0 <= frame.x + E,
                    "{p:?} reaches the legend"
                );
            }
            let mut entries = Vec::new();
            for p in &scene.primitives()[index + 1..] {
                assert!(inside(&p.bounds(), &frame, 0.0), "{p:?} outside the legend");
                if let Primitive::Text { text, .. } = p {
                    entries.push(text.clone());
                }
            }
            assert_eq!(entries[0], "Legend");
            let names: Vec<_> = expected.iter().map(|e| e.0).collect();
            assert_eq!(entries[1..], names, "font {font}");
            let swatches: Vec<_> = scene.primitives()[index..]
                .iter()
                .filter_map(|p| match p {
                    Primitive::RoundedRect {
                        fill, role, bounds, ..
                    } if role == "c4-legend-swatch" => Some((fill.as_str(), *bounds)),
                    _ => None,
                })
                .collect();
            let fills: Vec<_> = expected.iter().filter_map(|e| e.1).collect();
            assert_eq!(swatches.iter().map(|s| s.0).collect::<Vec<_>>(), fills);
            let dashed = scene.primitives()[index..]
                .iter()
                .filter(|p| matches!(p, Primitive::Polyline { dashed: true, .. }))
                .count();
            assert_eq!(dashed, 2, "boundary swatches");
            // Swatches, filled or dashed, are separated from each other.
            let mut all: Vec<_> = swatches.iter().map(|s| s.1).collect();
            all.extend(scene.primitives()[index..].iter().filter_map(|p| match p {
                Primitive::Polyline { dashed: true, .. } => Some(p.bounds()),
                _ => None,
            }));
            for (i, a) in all.iter().enumerate() {
                for b in &all[i + 1..] {
                    assert!(
                        common::rect_gap_at_least(a, b, 1.0),
                        "swatches touch at {font}"
                    );
                }
            }
            for (name, swatch) in names.iter().zip(&swatches) {
                let (t, _) = text_named(scene, name);
                assert!(
                    swatch.1.x + swatch.1.width < t.x,
                    "{name} swatch left of text"
                );
            }
        }
        let p = laid_out(body, font);
        let scene = &p.scenes()[0];
        assert!(common::rects_with_role(scene, &["c4-legend"]).is_empty());
        assert!(!texts(scene).iter().any(|(t, ..)| *t == "Legend"));
    }
}

#[test]
fn output_is_deterministic_escaped_finite_and_limited() {
    let source = format!(
        "@startuml\n{INCLUDE}\n{}\nRel(web, mail, \"a<b & \\\"c\\\"\", \"x>y\")\n@enduml",
        EXAMPLE.replace("Rel_Back(mail, web, \"Sends e-mail\")\n", "")
    );
    let a = render_svg(&source, &Options::default()).unwrap();
    let b = render_svg(&source, &Options::default()).unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
    let xml = std::str::from_utf8(&a[0].bytes).unwrap();
    assert!(xml.contains(">a&lt;b &amp; &quot;c&quot;</text>"), "{xml}");
    assert!(xml.contains(">[x&gt;y]</text>"));
    assert!(xml.contains("font-weight=\"bold\"") && xml.contains("font-style=\"italic\""));
    for font in FONTS {
        let p = laid_out(EXAMPLE, font);
        let scene = &p.scenes()[0];
        let b = scene.bounds();
        assert!(b.width.is_finite() && b.height.is_finite());
        for p in scene.primitives() {
            let q = p.bounds();
            assert!([q.x, q.y, q.width, q.height].iter().all(|v| v.is_finite()));
            assert!(q.x + q.width <= b.width && q.y + q.height <= b.height);
        }
    }
    for limits in [
        Limits {
            primitives: 5,
            ..Limits::default()
        },
        Limits {
            dimension: 150.0,
            ..Limits::default()
        },
    ] {
        let options = Options {
            limits,
            ..Options::default()
        };
        let e = compile_with(&format!("{INCLUDE}\n{EXAMPLE}"), options, &DenyIncludes)
            .unwrap()
            .layout(&BundledFont)
            .unwrap_err();
        assert_eq!(e.code, DiagnosticCode::ResourceLimit, "{e}");
    }
}

/// Every char is half the font size wide; records the requested weight and slant.
#[derive(Default)]
struct Recorder(std::cell::RefCell<Vec<(FontWeight, FontStyle)>>);
impl TextMeasurer for Recorder {
    fn measure(&self, text: &str, style: &TextStyle) -> Result<TextMetrics, Diagnostic> {
        self.0.borrow_mut().push((style.weight, style.style));
        Ok(TextMetrics {
            width: text.chars().count() as f64 * style.size * 0.5,
            ascent: style.size * 0.8,
            descent: style.size * 0.2,
        })
    }
}

#[test]
fn custom_measurers_receive_the_drawn_styles() {
    let recorder = Recorder::default();
    let p = laid_out_with(EXAMPLE, Options::default(), &recorder);
    let seen = recorder.0.borrow();
    assert!(seen.contains(&(FontWeight::Bold, FontStyle::Normal)));
    assert!(seen.contains(&(FontWeight::Regular, FontStyle::Italic)));
    assert!(seen.contains(&(FontWeight::Regular, FontStyle::Normal)));
    for p in p.scenes()[0].primitives() {
        if let Primitive::Text {
            text,
            style,
            metrics,
            ..
        } = p
        {
            assert_eq!(
                metrics.width,
                text.chars().count() as f64 * style.size * 0.5
            );
        }
    }
}

#[test]
fn relation_description_is_stored() {
    let source = concat!(
        "Person(a, \"A\")\nSystem(b, \"B\")\n",
        "Rel(a, b, \"Uses\", \"HTTPS\", \"Reads the catalog\")\n",
        "BiRel_Neighbor(b, a, \"Syncs\", \"\", \"Both ways\")\n",
        "Rel_Back(a, b, \"Asks\", \"\", \"\")\n",
        "Rel(a, b, \"Plain\")",
    );
    let p = c4(source).unwrap_or_else(|e| panic!("{e}"));
    let relations = &model(&p).relations;
    assert_eq!(
        relations[0].description.as_deref(),
        Some("Reads the catalog")
    );
    assert_eq!(relations[0].technology.as_deref(), Some("HTTPS"));
    assert_eq!(relations[1].description.as_deref(), Some("Both ways"));
    assert_eq!(relations[1].technology, None);
    assert_eq!(relations[2].description, None);
    assert_eq!(relations[3].description, None);
}

#[test]
fn dollar_descr_on_rel_is_unsupported() {
    for source in [
        "Person(a, \"A\")\nSystem(b, \"B\")\nRel(a, b, \"x\", $descr=\"d\")",
        "Person(a, \"A\")\nSystem(b, \"B\")\nRel_Back(a, b, \"x\", \"t\", $descr=\"d\")",
        "Person(a, \"A\")\nSystem(b, \"B\")\nBiRel(a, b, \"x\", $descr=\"\")",
    ] {
        let e = err(source);
        assert_eq!(e.code, DiagnosticCode::UnsupportedFeature, "{source}: {e}");
        assert!(e.message.contains("$descr"), "{source}: {e}");
    }
}

#[test]
fn person_and_system_captions_are_drawn_above_names_inside_elements() {
    let body = concat!(
        "Person(p, \"Visitor\")\n",
        "Person_Ext(q, \"Guest\")\n",
        "SystemDb(s, \"Store\")\n",
        "System_Ext(t, \"Bank\")\n",
        "Container(c, \"Web\", \"Rust\")\n",
    );
    for font in FONTS {
        let p = laid_out(body, font);
        let scene = &p.scenes()[0];
        for (name, caption) in [
            ("Visitor", "«person»"),
            ("Guest", "«person»"),
            ("Store", "«system»"),
            ("Bank", "«system»"),
        ] {
            let (name_bounds, _) = text_named(scene, name);
            let (envelope, ..) = element(scene, name);
            let inside_element: Vec<_> = texts(scene)
                .into_iter()
                .filter(|(t, b, _)| *t == caption && inside(b, &envelope, 0.0))
                .collect();
            assert_eq!(inside_element.len(), 1, "{caption} of {name} at {font}");
            let (_, cap, style) = inside_element[0];
            assert_eq!(style.weight, FontWeight::Regular, "{caption} at {font}");
            assert!(
                cap.y + cap.height <= name_bounds.y + E,
                "{caption} above {name} at {font}"
            );
        }
        let captions = texts(scene)
            .into_iter()
            .filter(|(t, ..)| t.starts_with('«'))
            .count();
        assert_eq!(captions, 4, "only Person and System kinds are captioned");
    }
}

#[test]
fn relation_description_inside_label_band() {
    let body = concat!(
        "Person(a, \"Alice\")\n",
        "System(b, \"Bank\")\n",
        "Rel(a, b, \"Uses\", \"HTTPS\", \"Reads the catalog\")",
    );
    for font in FONTS {
        let p = laid_out(body, font);
        let scene = &p.scenes()[0];
        let (uses, _) = text_named(scene, "Uses");
        let (tech, _) = text_named(scene, "[HTTPS]");
        let (descr, descr_style) = text_named(scene, "Reads the catalog");
        assert_eq!(descr_style.weight, FontWeight::Regular, "font {font}");
        assert!(tech.y >= uses.y + uses.height - E, "technology below label");
        assert!(
            descr.y >= tech.y + tech.height - E,
            "description below technology"
        );
        for (e, ..) in envelopes(scene) {
            let overlap = descr.x < e.x + e.width
                && e.x < descr.x + descr.width
                && descr.y < e.y + e.height
                && e.y < descr.y + descr.height;
            assert!(!overlap, "description overlaps an element at font {font}");
        }
        for r in routes(scene) {
            for s in r.windows(2) {
                assert!(
                    !common::segment_hits(&descr, s[0], s[1], 0.0),
                    "route crosses the description at font {font}"
                );
            }
        }
    }
}
