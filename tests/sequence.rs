use plantuml_rs::adapters::memory::{DenyIncludes, MemoryResolver};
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
fn aliases_arrows_and_fragments_preserve_meaning() {
    let p=parse("actor \"Alice A\" as A\nparticipant B\nalt available\nA -> B: one\nactivate B\nB --> A: two\ndeactivate B\nelse retry\nloop twice\nA <- B: three\nB -> B: self\nend\nend").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(s.participants[0].label, "Alice A");
    let messages: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| {
            if let SequenceEventKind::Message {
                from,
                to,
                dashed,
                label,
            } = &e.kind
            {
                Some((*from, *to, *dashed, label.as_str()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        messages,
        vec![
            (0, 1, false, "one"),
            (1, 0, true, "two"),
            (1, 0, false, "three"),
            (1, 1, false, "self")
        ]
    );
}
#[test]
fn invalid_syntax_and_semantics_are_explicit() {
    for (text, code) in [
        ("nonsense", DiagnosticCode::UnsupportedFeature),
        ("participant A\nclass B", DiagnosticCode::AmbiguousFamily),
        ("alt x\nA -> B: x", DiagnosticCode::Syntax),
        (
            "participant A\nparticipant A",
            DiagnosticCode::DuplicateAlias,
        ),
        ("deactivate A", DiagnosticCode::InvalidActivation),
        (
            "skinparam shadowing false",
            DiagnosticCode::UnsupportedFeature,
        ),
        ("A -[#red]> B: x", DiagnosticCode::UnsupportedFeature),
    ] {
        let err = parse(text).unwrap_err();
        assert_eq!(err.code, code, "{text}: {err}");
        assert!(err.span.is_some(), "{err}");
    }
}
#[test]
fn include_parser_error_keeps_origins() {
    let r = MemoryResolver::new([("a", "bad syntax")]);
    let err = Pipeline::new(
        vec![SourceDocument::new(
            "root",
            "@startuml\n!include a\n@enduml",
        )],
        Options::default(),
    )
    .unwrap()
    .preprocess(&r)
    .unwrap()
    .parse()
    .unwrap_err();
    assert_eq!(err.span.unwrap().source, "a");
    assert_eq!(err.context.len(), 1);
}
#[test]
fn quoted_colons_and_unicode_identifiers_work() {
    let p = parse("participant \"A: ü\" as 用户\n用户 -> Bob: a:b\nnote over Bob: done").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(s.participants[0].label, "A: ü");
    assert_eq!(s.participants.len(), 2);
}
#[test]
fn benchmark_inputs_preserve_every_message() {
    for n in [10, 100, 1000] {
        let input = (0..n)
            .map(|i| format!("A -> B: message {i}\n"))
            .collect::<String>();
        let p = parse(&input).unwrap();
        let Diagram::Sequence(s) = &p.diagrams()[0].model else {
            panic!("wrong family")
        };
        assert_eq!(s.events.len(), n);
    }
}
#[test]
fn unclosed_fragment_keeps_include_context() {
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "alt x\nA -> B: x")]);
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
    .unwrap()
    .validate()
    .unwrap_err();
    assert_eq!(err.context.len(), 2);
    let span = err.span.unwrap();
    assert_eq!((span.source.as_str(), span.line), ("b", 1));
}
#[test]
fn model_budget_stops_before_later_invalid_sequence_line() {
    let mut options = Options::default();
    options.limits.elements = 3;
    let p=Pipeline::new(vec![SourceDocument::new("root","@startuml\nparticipant A\nparticipant B\nA -> B: first\nA -> B: over budget\nunknown later\n@enduml")],options).unwrap().preprocess(&DenyIncludes).unwrap();
    assert_eq!(p.parse().unwrap_err().code, DiagnosticCode::ResourceLimit);
}

#[test]
fn model_budget_is_cumulative_across_blocks() {
    let mut options = Options::default();
    options.limits.elements = 5;
    let source =
        "@startuml\nA -> B: first\n@enduml\n@startuml\nC -> D: second\nunknown later\n@enduml";
    let err = Pipeline::new(vec![SourceDocument::new("root", source)], options)
        .unwrap()
        .preprocess(&DenyIncludes)
        .unwrap()
        .parse()
        .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}
