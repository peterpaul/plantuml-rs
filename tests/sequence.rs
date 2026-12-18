use plantuml_rs::adapters::memory::{DenyIncludes, MemoryResolver};
use plantuml_rs::*;
mod common;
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
#[test]
fn opt_break_critical_par_group_parse_as_fragments() {
    let p = parse(
        "opt maybe\nA -> B: x\nend\nbreak stop\nA -> B: y\nend\ncritical lock\nA -> B: z\nend\npar left\nA -> B: p\nend\ngroup team\nA -> B: g\nend",
    )
    .unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let fragments: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| {
            if let SequenceEventKind::FragmentStart { kind, label } = &e.kind {
                Some((kind.as_str(), label.as_str()))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        fragments,
        vec![
            ("opt", "maybe"),
            ("break", "stop"),
            ("critical", "lock"),
            ("par", "left"),
            ("group", "team"),
        ]
    );
    assert_eq!(
        messages(s),
        vec![
            (0, 1, false, "x"),
            (0, 1, false, "y"),
            (0, 1, false, "z"),
            (0, 1, false, "p"),
            (0, 1, false, "g"),
        ]
    );
    let ends = s
        .events
        .iter()
        .filter(|e| matches!(e.kind, SequenceEventKind::FragmentEnd))
        .count();
    assert_eq!(ends, 5);
}
#[test]
fn else_rejected_for_opt_loop_and_break() {
    for text in [
        "opt a\nA -> B: x\nelse b\nend",
        "loop a\nA -> B: x\nelse b\nend",
        "break a\nA -> B: x\nelse b\nend",
        "alt a\nA -> B: x\nopt b\nB -> A: y\nelse c\nend\nend",
    ] {
        let err = parse(text).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::Syntax, "{text}: {err}");
        assert!(err.span.is_some(), "{text}: {err}");
    }
}
#[test]
fn else_accepted_for_par_critical_group() {
    for kind in ["par", "critical", "group"] {
        let text = format!("{kind} first\nA -> B: one\nelse second\nA -> B: two\nelse\nend");
        let p = parse(&text).unwrap_or_else(|err| panic!("{text}: {err}"));
        let Diagram::Sequence(s) = &p.diagrams()[0].model else {
            panic!("wrong family")
        };
        let elses: Vec<_> = s
            .events
            .iter()
            .filter_map(|e| {
                if let SequenceEventKind::Else(label) = &e.kind {
                    Some(label.as_str())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(elses, vec!["second", ""], "{kind}");
    }
}
#[test]
fn fragment_keywords_as_participant_names_keep_message_meaning() {
    let p = parse("loop -> B: x\nopt -> group: y").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(messages(s), vec![(0, 1, false, "x"), (2, 3, false, "y")]);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e.kind, SequenceEventKind::FragmentStart { .. })),
        "keyword-named participants must not open fragments"
    );
}
#[test]
fn fragment_label_may_contain_arrows() {
    let p = parse("opt [cache] --> [db]\nA -> B: m\nend").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let labels: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| {
            if let SequenceEventKind::FragmentStart { label, .. } = &e.kind {
                Some(label.as_str())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(labels, vec!["[cache] --> [db]"]);
    assert_eq!(messages(s), vec![(0, 1, false, "m")]);
}
#[test]
fn note_over_list_keeps_order() {
    let p = parse("participant A\nparticipant B\nnote over B, A : shared").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let spans: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::SpanNote { first, last, label } => {
                Some((*first, *last, label.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(spans, vec![(1, 0, "shared")]);
}
#[test]
fn side_notes_record_side_and_target() {
    let p = parse("participant A\nparticipant B\nnote left of A : l\nnote right of B : r").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let sides: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::SideNote { over, right, label } => {
                Some((*over, *right, label.as_str()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(sides, vec![(0, false, "l"), (1, true, "r")]);
}
#[test]
fn note_left_of_unknown_participant_is_unknown_identifier() {
    let err = parse("participant A\nnote left of Z : x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
}
#[test]
fn block_side_and_span_notes_keep_lines() {
    let p = parse(
        "participant A\nparticipant B\nnote right of A\nfirst\n\nsecond\nend note\nnote over A, B\nspan\nend note",
    )
    .unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let labels: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::SideNote { label, .. }
            | SequenceEventKind::SpanNote { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(labels, vec!["first\n\nsecond", "span"]);
}
#[test]
fn unsupported_note_forms_stay_explicit() {
    for text in [
        "note across : x",
        "note top of A : x",
        "note over A, A : x",
        "note over A, B, C : x",
        "note left of A #red : x",
    ] {
        let err = parse(&format!(
            "participant A\nparticipant B\nparticipant C\n{text}"
        ))
        .unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnsupportedFeature, "{text}");
    }
}

#[test]
fn database_declaration_sets_kind_and_alias() {
    let p = parse("database \"Main DB\" as DB\nA -> DB: query").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(s.participants[0].alias, "DB");
    assert_eq!(s.participants[0].label, "Main DB");
    assert_eq!(s.participants[0].kind, ParticipantKind::Database);
    assert!(!s.participants[0].actor);
    assert_eq!(s.participants[1].kind, ParticipantKind::Plain);
    assert_eq!(messages(s), vec![(1, 0, false, "query")]);
}

#[test]
fn participant_kinds_keep_actor_flag_consistent() {
    let p = parse(
        "actor Alice\nparticipant Bob\nentity E\ncontrol C\nboundary B\nqueue Q\ncollections K\nAlice -> Bob: hi",
    )
    .unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let kinds: Vec<_> = s.participants.iter().map(|p| (p.kind, p.actor)).collect();
    assert_eq!(
        kinds,
        vec![
            (ParticipantKind::Actor, true),
            (ParticipantKind::Plain, false),
            (ParticipantKind::Entity, false),
            (ParticipantKind::Control, false),
            (ParticipantKind::Boundary, false),
            (ParticipantKind::Queue, false),
            (ParticipantKind::Collections, false),
        ]
    );
}

#[test]
fn participant_order_clause_is_unsupported() {
    let error = parse("participant X order 2\nX -> X: x").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn divider_and_delay_parse_with_labels() {
    let p = parse("participant A\nparticipant B\n== Init ==\n...\n...later...\nA -> B: x").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let kinds: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::Divider(label) => Some(format!("divider:{label}")),
            SequenceEventKind::Delay(label) => Some(format!("delay:{label}")),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, vec!["divider:Init", "delay:", "delay:later"]);
}

#[test]
fn unbalanced_divider_is_syntax() {
    let err = parse("participant A\n== open\nA -> A: x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
    let err = parse("participant A\n...open\nA -> A: x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn ref_over_records_span_in_source_order() {
    let p = parse("participant A\nparticipant B\nref over B, A : shared flow\nref over A : one")
        .unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let refs: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::Ref { first, last, label } => Some((*first, *last, label.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(refs, vec![(1, 0, "shared flow"), (0, 0, "one")]);
}

#[test]
fn ref_block_form_and_unknown_participant_are_explicit() {
    let err = parse("participant A\nref over A\nbody\nend ref").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
    let err = parse("participant A\nref over Z : x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
}

#[test]
fn create_and_destroy_record_lifecycle_events() {
    let p = parse("participant A\nA -> B: hi\ncreate C\nA -> C: make\ndestroy C").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let lifecycle: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e.kind {
            SequenceEventKind::Create(id) => Some(("create", id)),
            SequenceEventKind::Destroy(id) => Some(("destroy", id)),
            _ => None,
        })
        .collect();
    assert_eq!(lifecycle, vec![("create", 2), ("destroy", 2)]);
    assert_eq!(s.participants[2].alias, "C");
}

#[test]
fn use_before_create_is_syntax() {
    let err = parse("participant A\nA -> B: x\ncreate B").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
    let err = parse("participant A\nnote over B : x\ncreate B").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn event_after_destroy_is_syntax() {
    let err = parse("participant A\nparticipant B\ndestroy B\nA -> B: x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
    let err = parse("participant A\ndestroy A\ndestroy A").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn second_create_is_syntax() {
    let err = parse("participant A\ncreate B\ncreate B").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn create_keyword_is_not_a_participant_name() {
    let p = parse("create -> B: x").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    assert_eq!(s.participants[0].alias, "create");
}

mod participant_box {
    use super::*;

    /// PlantUML 1.2026.10 (`plantuml.jar`, development reference, scratch output): a one-line
    /// participant is its label width + 14 wide and 30.099 high, with the label centred.
    /// Our boxes must match within 1 unit.
    const JAR_HEIGHT: f64 = 30.099;
    const JAR_WIDTHS: [(&str, f64); 3] =
        [("API", 36.565), ("Order Service", 100.358), ("Web", 42.786)];
    const TOLERANCE: f64 = 1.0;

    fn laid_out(source: &str) -> Pipeline<LaidOut> {
        Pipeline::new(
            vec![SourceDocument::new("input", source)],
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
    fn participant_box_matches_plantuml_size_and_centres_label() {
        for (label, jar_width) in JAR_WIDTHS {
            let p = laid_out(&format!("@startuml\nparticipant \"{label}\"\n@enduml"));
            let scene = &p.scenes()[0];
            let boxes = common::rects_with_role(scene, &["participant"]);
            assert_eq!(boxes.len(), 1, "{label}: one participant box");
            let b = boxes[0];
            let texts = common::text_bounds(scene, label);
            assert_eq!(texts.len(), 1, "{label}: one label");
            let t = texts[0];
            assert!(
                (b.width - jar_width).abs() <= TOLERANCE,
                "{label}: width {:.3}, PlantUML {jar_width}",
                b.width
            );
            assert!(
                (b.height - JAR_HEIGHT).abs() <= TOLERANCE,
                "{label}: height {:.3}, PlantUML {JAR_HEIGHT}",
                b.height
            );
            let dx = (t.x + t.width / 2.0) - (b.x + b.width / 2.0);
            let dy = (t.y + t.height / 2.0) - (b.y + b.height / 2.0);
            assert!(
                dx.abs() <= TOLERANCE,
                "{label}: label off-centre by {dx:.3} horizontally"
            );
            assert!(
                dy.abs() <= TOLERANCE,
                "{label}: label off-centre by {dy:.3} vertically"
            );
        }
    }

    /// Measured from PlantUML 1.2026.10 (`plantuml.jar`, SHA-256 142e5069...). Participant
    /// boxes are centred on their lifelines. With short labels, the lifeline distance of two
    /// adjacent participants is the sum of their half box widths plus a 10-unit box gap:
    /// API (36.565) and Web (42.786) sit 49.675 apart.
    const JAR_GAP_API_WEB: f64 = 49.675;
    /// Consecutive single-line messages are 28.949 apart (arrow to arrow).
    const JAR_ROW_PITCH: f64 = 28.949;
    const SPACING_TOLERANCE: f64 = 2.0;

    fn lifeline_x(scene: &Scene, label: &str) -> f64 {
        let boxes = common::rects_with_role(scene, &["participant"]);
        let texts = common::text_bounds(scene, label);
        assert_eq!(texts.len(), 1, "{label}: one label");
        let t = texts[0];
        boxes
            .iter()
            .find(|b| b.x <= t.x && t.x <= b.x + b.width)
            .map(|b| b.x + b.width / 2.0)
            .unwrap_or_else(|| panic!("{label}: no participant box holds its label"))
    }

    /// Y of every horizontal solid message arrow, top to bottom.
    fn arrow_rows(scene: &Scene) -> Vec<f64> {
        let mut rows: Vec<f64> = common::polylines_with(scene, false)
            .iter()
            .filter(|p| p.len() == 2 && (p[0].y - p[1].y).abs() < 1e-9 && p[0].x != p[1].x)
            .map(|p| p[0].y)
            .collect();
        rows.sort_by(f64::total_cmp);
        rows
    }

    #[test]
    fn adjacent_lifeline_gap_matches_plantuml_for_short_labels() {
        let p = laid_out("@startuml\nparticipant API\nparticipant Web\nAPI -> Web: hi\n@enduml");
        let scene = &p.scenes()[0];
        let gap = lifeline_x(scene, "Web") - lifeline_x(scene, "API");
        assert!(
            (gap - JAR_GAP_API_WEB).abs() <= SPACING_TOLERANCE,
            "API-Web lifeline gap {gap:.3}, PlantUML {JAR_GAP_API_WEB}"
        );
    }

    #[test]
    fn consecutive_message_row_pitch_matches_plantuml() {
        let p = laid_out(
            "@startuml\nparticipant API\nparticipant Web\nAPI -> Web: hi\nWeb -> API: back\n@enduml",
        );
        let rows = arrow_rows(&p.scenes()[0]);
        assert_eq!(rows.len(), 2, "two message arrows: {rows:?}");
        let pitch = rows[1] - rows[0];
        assert!(
            (pitch - JAR_ROW_PITCH).abs() <= SPACING_TOLERANCE,
            "row pitch {pitch:.3}, PlantUML {JAR_ROW_PITCH}"
        );
    }

    /// A message across a middle participant must not run its label through that lifeline.
    #[test]
    fn spanning_label_clears_the_lifeline_it_crosses() {
        let p = laid_out(
            "@startuml\nparticipant A\nparticipant B\nparticipant C\nA -> C: a fairly long message label\n@enduml",
        );
        let scene = &p.scenes()[0];
        let label = common::text_bounds(scene, "a fairly long message label")[0];
        let middle = lifeline_x(scene, "B");
        assert!(
            middle >= label.x + label.width + 6.0,
            "label ends at {:.3}, lifeline B at {middle:.3}",
            label.x + label.width
        );
    }
}

#[test]
fn class_kind_keywords_as_participants_keep_message_meaning() {
    for source in ["enum -> B: x", "annotation --> B: x", "abstract -> B: x"] {
        let p = parse(source).unwrap_or_else(|e| panic!("{source}: {}", e.message));
        assert!(
            matches!(p.diagrams()[0].model, Diagram::Sequence(_)),
            "{source} left sequence family"
        );
    }
}

fn svg_height(source: &str) -> f64 {
    let svg = render_svg(source, &Options::default()).unwrap();
    let xml = String::from_utf8_lossy(&svg[0].bytes).into_owned();
    let start = xml.find("height=\"").unwrap() + "height=\"".len();
    let end = start + xml[start..].find('"').unwrap();
    xml[start..end].parse().unwrap()
}

#[test]
fn spacer_adds_vertical_space_between_rows() {
    let plain = "@startuml\nA -> B: one\nA -> B: two\n@enduml";
    let spaced = "@startuml\nA -> B: one\n|||\nA -> B: two\n@enduml";
    assert!(parse("A -> B: one\n|||\nA -> B: two").is_ok());
    assert!(svg_height(spaced) > svg_height(plain));
}

#[test]
fn spacer_must_be_exactly_three_bars() {
    for text in [
        "A -> B: one\n||\nA -> B: two",
        "A -> B: one\n|||x\nA -> B: two",
        "A -> B: one\n||||\nA -> B: two",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}

#[test]
fn autonumber_stop_pauses_and_resume_continues_the_count() {
    let p = parse(
        "autonumber\nA -> B: one\nautonumber stop\nA -> B: hidden\nautonumber resume\nA -> B: two",
    )
    .unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let numbers: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::Message { number, .. } => Some(*number),
            _ => None,
        })
        .collect();
    assert_eq!(numbers, vec![Some(1), None, Some(2)]);
}

#[test]
fn autonumber_stop_leaves_returns_unnumbered() {
    let p = parse("autonumber\nA -> B: call\nautonumber stop\nreturn done").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let last = s.events.last().unwrap();
    assert!(matches!(
        &last.kind,
        SequenceEventKind::Message {
            number: None,
            dashed: true,
            ..
        }
    ));
}

#[test]
fn autonumber_resume_without_numbering_is_syntax() {
    let err = parse("autonumber resume\nA -> B: x").unwrap_err();
    assert_eq!(err.code, DiagnosticCode::Syntax);
}

#[test]
fn autonumber_stop_and_resume_reject_arguments() {
    for text in [
        "autonumber stop 5\nA -> B: x",
        "autonumber\nautonumber resume 5\nA -> B: x",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}
