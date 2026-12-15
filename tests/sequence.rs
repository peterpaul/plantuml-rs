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
                ..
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
#[test]
fn numbering_and_multiline_notes_preserve_original_content() {
    let p=parse("autonumber 10 5\nparticipant A\nparticipant B\nA -> B: first\nnote over B\nclass literal\nskinparam defaultFontSize 99\nend note\nB --> A: second").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("family")
    };
    let numbers: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| {
            if let SequenceEventKind::Message { number, label, .. } = &e.kind {
                Some((*number, label.as_str()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(numbers, vec![(Some(10), "first"), (Some(15), "second")]);
    assert!(s.events.iter().any(|e|matches!(&e.kind,SequenceEventKind::Note{label,..}if label=="class literal\nskinparam defaultFontSize 99")));
    let svg = render_svg(
        "@startuml\nautonumber\nA -> B: first\n@enduml",
        &Options::default(),
    )
    .unwrap();
    assert!(String::from_utf8_lossy(&svg[0].bytes).contains("1. first"));
}
#[test]
fn invalid_numbering_and_unclosed_notes_fail() {
    for text in [
        "autonumber 0 0\nA -> B: x",
        "autonumber 18446744073709551615 1\nA -> B: x\nA -> B: overflow",
        "note over A\nunclosed",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}
#[test]
fn multiline_notes_preserve_blank_and_leading_empty_lines() {
    let p = parse("note over A\n\nfirst\n\nthird\nend note").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert!(
        s.events.iter().any(
            |e| matches!(&e.kind,SequenceEventKind::Note{label,..}if label=="\nfirst\n\nthird")
        )
    );
}
fn messages(s: &Sequence) -> Vec<(usize, usize, bool, &str)> {
    s.events
        .iter()
        .filter_map(|e| {
            if let SequenceEventKind::Message {
                from,
                to,
                dashed,
                label,
                ..
            } = &e.kind
            {
                Some((*from, *to, *dashed, label.as_str()))
            } else {
                None
            }
        })
        .collect()
}
#[test]
fn double_head_arrows_match_single_head_indexes() {
    let single = parse("A -> B: one\nB --> A: two").unwrap();
    let double = parse("A ->> B: one\nB -->> A: two").unwrap();
    let (Diagram::Sequence(single), Diagram::Sequence(double)) =
        (&single.diagrams()[0].model, &double.diagrams()[0].model)
    else {
        panic!("wrong family")
    };
    assert_eq!(messages(double), messages(single));
    assert_eq!(
        messages(double),
        vec![(0, 1, false, "one"), (1, 0, true, "two")]
    );
}
#[test]
fn return_replies_callee_to_caller_dashed() {
    let p = parse("A -> B: call\nB -> C: nested\nreturn inner\nreturn").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(
        messages(s),
        vec![
            (0, 1, false, "call"),
            (1, 2, false, "nested"),
            (2, 1, true, "inner"),
            (1, 0, true, ""),
        ]
    );
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e.kind, SequenceEventKind::Deactivate(_))),
        "return must not deactivate"
    );
}
#[test]
fn return_without_pending_message_is_syntax() {
    for text in ["return", "A -> B: x\nreturn\nreturn"] {
        let err = parse(text).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{text}: {err}");
        assert!(err.span.is_some(), "{text}: {err}");
    }
}
#[test]
fn return_is_numbered_under_autonumber() {
    let p = parse("autonumber\nA -> B: call\nreturn done").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let numbers: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| {
            if let SequenceEventKind::Message { number, label, .. } = &e.kind {
                Some((*number, label.as_str()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(numbers, vec![(Some(1), "call"), (Some(2), "done")]);
}
#[test]
fn return_participant_identifier_keeps_message_meaning() {
    let p = parse("return -> B: x").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(messages(s), vec![(0, 1, false, "x")]);
    assert_eq!(s.participants[0].alias, "return");
}
