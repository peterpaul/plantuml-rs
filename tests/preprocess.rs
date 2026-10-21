use plantuml_rs::adapters::memory::{DenyIncludes, MemoryResolver};
use plantuml_rs::*;
fn expand(text: &str, resolver: &impl IncludeResolver) -> Result<Pipeline<Expanded>, Diagnostic> {
    Pipeline::new(vec![SourceDocument::new("root", text)], Options::default())?.preprocess(resolver)
}
#[test]
fn multiple_blocks_preserve_order() {
    let p = expand(
        "@startuml first\nA -> B: one\n@enduml\n@startuml second\nB -> A: two\n@enduml",
        &DenyIncludes,
    )
    .unwrap();
    assert_eq!(p.blocks().len(), 2);
    assert_eq!(p.blocks()[1].name.as_deref(), Some("second"));
}
#[test]
fn comments_do_not_split_blocks() {
    let p = expand(
        "@startuml\n/'\n@enduml\n'/\nA -> B: yes\n@enduml",
        &DenyIncludes,
    )
    .unwrap();
    assert_eq!(p.blocks()[0].lines.len(), 1);
}
#[test]
fn include_cycle_is_bounded() {
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "!include a")]);
    assert_eq!(
        expand("@startuml\n!include a\n@enduml", &resolver)
            .unwrap_err()
            .code,
        DiagnosticCode::IncludeCycle
    );
}
#[test]
fn nested_include_diagnostic_retains_origins() {
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "!procedure nope")]);
    let err = expand("@startuml\n!include a\n@enduml", &resolver).unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
    assert_eq!(err.span.unwrap().source, "b");
    assert_eq!(err.context.len(), 2);
}
#[test]
fn unimplemented_directive_is_not_ignored() {
    assert_eq!(
        expand("@startuml\n!theme plain\n@enduml", &DenyIncludes)
            .unwrap_err()
            .code,
        DiagnosticCode::UnsupportedFeature
    );
}
#[test]
fn malformed_blocks_and_include_budget_fail() {
    for input in [
        "@startuml\nA -> B",
        "@startuml\n@startuml\n@enduml",
        "@startjson\n{}\n@endjson",
    ] {
        assert!(expand(input, &DenyIncludes).is_err());
    }
    let resolver = MemoryResolver::new([("a", "long long long long long")]);
    let mut options = Options::default();
    options.limits.source_bytes = 40;
    let p = Pipeline::new(
        vec![SourceDocument::new(
            "root",
            "@startuml\n!include a\n@enduml",
        )],
        options,
    )
    .unwrap();
    assert_eq!(
        p.preprocess(&resolver).unwrap_err().code,
        DiagnosticCode::ResourceLimit
    );
}
#[test]
fn escaped_quotes_and_line_comments_do_not_open_block_comments() {
    for input in [
        "@startuml\nparticipant \"A \\\" /' name\" as A\nA -> B: x\n@enduml",
        "@startuml\n' ignore /'\nA -> B: x\n@enduml",
    ] {
        let p = expand(input, &DenyIncludes).unwrap();
        assert!(
            p.blocks()[0]
                .lines
                .iter()
                .any(|line| line.text.trim() == "A -> B: x")
        );
    }
}
#[test]
fn block_extraction_errors_keep_nested_include_context() {
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "@startjson")]);
    let err = expand("@startuml\n!include a\n@enduml", &resolver).unwrap_err();
    assert_eq!(err.span.unwrap().source, "b");
    assert_eq!(err.context.len(), 2);
}

#[test]
fn unterminated_included_block_points_to_its_opening() {
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "@startuml\nA -> B: x")]);
    let err = expand("!include a", &resolver).unwrap_err();
    let span = err.span.unwrap();
    assert_eq!((span.source.as_str(), span.line, span.column), ("b", 1, 1));
    assert_eq!(err.context.len(), 2);
}
#[test]
fn source_line_budget_bounds_preserved_whitespace() {
    let mut options = Options::default();
    options.limits.source_lines = 10;
    let source = format!(
        "@startuml\nnote over A\n{}end note\n@enduml",
        "\n".repeat(20)
    );
    let p = Pipeline::new(vec![SourceDocument::new("root", source)], options).unwrap();
    assert_eq!(
        p.preprocess(&DenyIncludes).unwrap_err().code,
        DiagnosticCode::ResourceLimit
    );
}
#[test]
fn included_state_transitions_keep_provenance() {
    let resolver =
        plantuml_rs::adapters::memory::MemoryResolver::new([("states", "state A\nA --> B : go")]);
    let p = expand("@startuml\n!include states\n@enduml", &resolver)
        .unwrap()
        .parse()
        .unwrap();
    let Diagram::State(s) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(
        (s.nodes[1].span.source.as_str(), s.nodes[1].span.line),
        ("states", 2)
    );
    assert_eq!(s.transitions[0].span.source, "states");
    assert_eq!(s.transitions[0].context.len(), 1);
}
#[test]
fn allowlisted_c4_includes_pass_through_with_provenance() {
    let targets = [
        "!include <C4/C4_Context>",
        "!include <C4/C4_Context.puml>",
        "!include <C4/C4_Container>",
        "!include <C4/C4_Container.puml>",
        "!include <C4/C4_Component>",
        "!include <C4/C4_Component.puml>",
        "!include https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Container.puml",
        "!include https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/v2.13.0/C4_Component.puml",
        "!includeurl https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/release_2-1/C4_Context.puml",
        "!include \"<C4/C4_Container>\"",
        // Excluded libraries pass through so the C4 parser can name them.
        "!include <C4/C4_Deployment>",
        "!include <C4/C4_Dynamic.puml>",
        "!include <C4/C4_Sequence>",
        "!include <C4/C4>",
        "!includeurl https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Deployment.puml",
    ];
    // A resolver that would answer these targets must never be asked.
    let resolver = MemoryResolver::new(targets.map(|t| {
        let target = t.split_once(' ').unwrap().1.trim_matches('"');
        (target.to_owned(), "BAD -> RESOLVED".to_owned())
    }));
    for target in targets {
        let p = expand(&format!("@startuml\n{target}\n@enduml"), &resolver)
            .unwrap_or_else(|e| panic!("{target}: {e}"));
        let lines = &p.blocks()[0].lines;
        assert_eq!(lines.len(), 1, "{target}");
        assert_eq!(lines[0].text.trim(), target);
        assert_eq!(lines[0].span.line, 2);
        assert_eq!(lines[0].span.source, "root");
        assert!(lines[0].context.is_empty());
    }
    let nested = MemoryResolver::new([("lib", "  !include <C4/C4_Container>  ")]);
    let p = expand("@startuml\n!include lib\n@enduml", &nested).unwrap();
    let line = &p.blocks()[0].lines[0];
    assert_eq!(line.text.trim(), "!include <C4/C4_Container>");
    assert_eq!(line.span.source, "lib");
    assert_eq!(line.context.len(), 1);
    assert_eq!(line.context[0].message, "included lib");
}
#[test]
fn other_standard_library_and_url_includes_stay_denied() {
    #[cfg(feature = "cli")]
    let files =
        plantuml_rs::adapters::filesystem::FileResolver::new(&[std::env::temp_dir()], 1 << 20)
            .unwrap();
    for target in [
        "<C4/C4_Foo>",
        "<C4/C4_Container.iuml>",
        "<C4/sub/C4_Container>",
        "<c4/C4_Container>",
        "<tupadr3/font-awesome/server>",
        "<awslib/AWSCommon>",
        "https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Container",
        "https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Container.puml.bak",
        "https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/a/b/C4_Container.puml",
        "https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/../C4_Container.puml",
        "https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML//C4_Container.puml",
        "https://raw.githubusercontent.com/someone/C4-PlantUML/master/C4_Container.puml",
        "http://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/master/C4_Container.puml",
        "https://example.com/C4_Container.puml",
    ] {
        let source = format!("@startuml\n!include {target}\n@enduml");
        #[allow(unused_mut)]
        let mut errors = vec![expand(&source, &DenyIncludes).unwrap_err()];
        #[cfg(feature = "cli")]
        errors.push(expand(&source, &files).unwrap_err());
        for err in errors {
            assert_eq!(err.code, DiagnosticCode::IncludeDenied, "{target}: {err}");
            assert_eq!(err.context.len(), 1, "{target}");
        }
    }
    // `!includeurl` of anything else remains an unsupported directive.
    let err = expand(
        "@startuml\n!includeurl https://example.com/x.puml\n@enduml",
        &DenyIncludes,
    )
    .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
    // Local includes are unchanged.
    let resolver = MemoryResolver::new([("C4_Container.puml", "A -> B : local")]);
    let p = expand("@startuml\n!include C4_Container.puml\n@enduml", &resolver).unwrap();
    assert_eq!(p.blocks()[0].lines[0].text, "A -> B : local");
}
