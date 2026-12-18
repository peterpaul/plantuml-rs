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

struct Seq {
    /// (alias, label) in display order.
    participants: Vec<(String, String)>,
    /// (title, first, last).
    groups: Vec<(String, usize, usize)>,
}

fn sequence(text: &str) -> Seq {
    let p = parse(text).unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    Seq {
        participants: s
            .participants
            .iter()
            .map(|p| (p.alias.clone(), p.label.clone()))
            .collect(),
        groups: s
            .groups
            .iter()
            .map(|g| (g.title.clone(), g.first, g.last))
            .collect(),
    }
}

fn aliases(text: &str) -> Vec<String> {
    sequence(text)
        .participants
        .into_iter()
        .map(|(alias, _)| alias)
        .collect()
}

fn messages(text: &str) -> Vec<(usize, usize)> {
    let p = parse(text).unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    s.events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::Message { from, to, .. } => Some((*from, *to)),
            _ => None,
        })
        .collect()
}

#[test]
fn order_sorts_participants_and_remaps_message_indices() {
    let source =
        "participant C order 3\nparticipant A order 1\nparticipant B order 2\nA -> B: x\nB -> C: y";
    assert_eq!(aliases(source), vec!["A", "B", "C"]);
    // A is 0, B is 1, C is 2 in display order; declaration indices were C=0, A=1, B=2.
    assert_eq!(messages(source), vec![(0, 1), (1, 2)]);
}

#[test]
fn equal_order_keeps_declaration_order() {
    assert_eq!(
        aliases("participant B order 1\nparticipant A order 1"),
        vec!["B", "A"]
    );
}

#[test]
fn unordered_participants_come_before_ordered_ones() {
    assert_eq!(
        aliases("participant A order 2\nparticipant B\nparticipant C order 1"),
        vec!["B", "C", "A"]
    );
}

#[test]
fn order_text_inside_a_quoted_label_is_literal() {
    let s = sequence("participant \"a order 2\" as X\nX -> X: x");
    assert_eq!(
        s.participants[0],
        ("X".to_string(), "a order 2".to_string())
    );
}

#[test]
fn invalid_order_value_is_an_error() {
    for text in [
        "participant A order x\nA -> A: x",
        "participant A order -1\nA -> A: x",
    ] {
        assert!(parse(text).is_err(), "{text}");
    }
}

#[test]
fn box_members_must_stay_contiguous_after_ordering() {
    let error =
        parse("box\nparticipant A order 3\nparticipant B order 1\nend box\nparticipant C order 2")
            .unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Syntax);
}

#[test]
fn box_members_may_reorder_within_their_span() {
    let s = sequence("box\nparticipant A order 2\nparticipant B order 1\nend box\nparticipant C");
    let aliases: Vec<_> = s.participants.iter().map(|(a, _)| a.as_str()).collect();
    assert_eq!(aliases, vec!["C", "B", "A"]);
    assert_eq!(s.groups, vec![(String::new(), 1, 2)]);
}
