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
