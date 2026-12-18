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

fn laid_out(text: &str) -> Pipeline<LaidOut> {
    Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{text}\n@enduml"),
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
    .layout(&BundledFont)
    .unwrap()
}

fn groups(text: &str) -> Vec<(String, usize, usize)> {
    let p = parse(text).unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    s.groups
        .iter()
        .map(|g| (g.title.clone(), g.first, g.last))
        .collect()
}

#[test]
fn box_records_its_title_and_contiguous_participants() {
    assert_eq!(
        groups("box \"Internal\"\nparticipant A\nparticipant B\nend box\nparticipant C\nA -> C: x"),
        vec![("Internal".to_string(), 0, 1)]
    );
}

#[test]
fn box_without_title_is_allowed() {
    assert_eq!(
        groups("box\nparticipant A\nend box\nA -> A: x"),
        vec![(String::new(), 0, 0)]
    );
}

#[test]
fn box_color_is_unsupported() {
    let error = parse("box \"T\" #LightBlue\nparticipant A\nend box").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn box_body_accepts_only_participant_declarations() {
    let error = parse("box\nparticipant A\nA -> A: x\nend box").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn end_box_without_box_is_syntax() {
    let error = parse("participant A\nend box").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Syntax);
}

#[test]
fn unclosed_box_is_syntax() {
    let error = parse("box\nparticipant A").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Syntax);
}

#[test]
fn empty_box_is_syntax() {
    let error = parse("box\nend box\nparticipant A\nA -> A: x").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Syntax);
}

#[test]
fn nested_box_is_unsupported() {
    let error = parse("box\nbox\nparticipant A\nend box\nend box").unwrap_err();
    assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
}

#[test]
fn box_named_participant_keeps_message_meaning() {
    let p = parse("box -> B: x").unwrap();
    assert!(matches!(p.diagrams()[0].model, Diagram::Sequence(_)));
}

fn rects(p: &Pipeline<LaidOut>, role: &str) -> Vec<Bounds> {
    p.scenes()[0]
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            Primitive::Rect {
                bounds, role: r, ..
            } if r == role => Some(*bounds),
            _ => None,
        })
        .collect()
}

#[test]
fn group_frame_surrounds_its_headers_and_excludes_others() {
    let p = laid_out("box \"G\"\nparticipant A\nparticipant B\nend box\nparticipant C\nA -> C: x");
    let frame = rects(&p, "participant-group");
    assert_eq!(frame.len(), 1);
    let frame = frame[0];
    let headers = rects(&p, "participant");
    assert_eq!(headers.len(), 3);
    let (a, b, c) = (headers[0], headers[1], headers[2]);
    assert!(frame.x <= a.x, "frame {frame:?} misses A {a:?}");
    assert!(
        frame.x + frame.width >= b.x + b.width,
        "frame {frame:?} misses B {b:?}"
    );
    assert!(
        c.x >= frame.x + frame.width,
        "frame {frame:?} reaches C {c:?}"
    );
}

#[test]
fn group_title_sits_inside_the_frame_above_headers() {
    let p = laid_out("box \"G\"\nparticipant A\nend box\nA -> A: x");
    let frame = rects(&p, "participant-group")[0];
    let header = rects(&p, "participant")[0];
    let title = p.scenes()[0]
        .primitives()
        .iter()
        .find_map(|prim| match prim {
            Primitive::Text { text, position, .. } if text == "G" => Some(*position),
            _ => None,
        })
        .expect("group title is drawn");
    assert!(title.y >= frame.y, "title above frame top");
    assert!(title.y < header.y, "title must sit above the headers");
    assert!(title.x >= frame.x, "title left of the frame");
}
