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

fn svg_height(text: &str) -> f64 {
    let svg = render_svg(&format!("@startuml\n{text}\n@enduml"), &Options::default()).unwrap();
    let xml = String::from_utf8_lossy(&svg[0].bytes).into_owned();
    let start = xml.find("height=\"").unwrap() + "height=\"".len();
    let end = start + xml[start..].find('"').unwrap();
    xml[start..end].parse().unwrap()
}

#[test]
fn parallel_flag_is_set_only_on_the_ampersand_message() {
    let p =
        parse("participant A\nparticipant B\nparticipant C\nA -> B: one\n&A -> C: two").unwrap();
    let Diagram::Sequence(s) = &p.diagrams()[0].model else {
        panic!("wrong family")
    };
    let flags: Vec<bool> = s
        .events
        .iter()
        .filter_map(|e| match &e.kind {
            SequenceEventKind::Message { parallel, .. } => Some(*parallel),
            _ => None,
        })
        .collect();
    assert_eq!(flags, vec![false, true]);
}

#[test]
fn parallel_message_saves_a_row() {
    let plain = "A -> B: one\nA -> C: two";
    let parallel = "A -> B: one\n&A -> C: two";
    assert!(svg_height(parallel) < svg_height(plain));
}

#[test]
fn parallel_message_is_drawn_on_the_previous_message_row() {
    let p = laid_out("participant A\nparticipant B\nparticipant C\nA -> B: one\n&A -> C: two");
    let ys: Vec<f64> = p.scenes()[0]
        .primitives()
        .iter()
        .filter_map(|prim| match prim {
            // Horizontal polylines are message shafts; lifelines are vertical.
            Primitive::Polyline { points, .. }
                if points.len() == 2
                    && points[0].y == points[1].y
                    && points[0].x != points[1].x =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
        .collect();
    assert_eq!(ys.len(), 2, "{ys:?}");
    assert_eq!(ys[0], ys[1]);
}

#[test]
fn parallel_without_a_preceding_message_is_syntax() {
    for text in ["&A -> B: x", "A -> B: x\nnote over A: n\n&A -> B: y"] {
        let error = parse(text).unwrap_err();
        assert_eq!(error.code, DiagnosticCode::Syntax, "{text}");
    }
}

#[test]
fn parallel_prefix_applies_to_messages_only() {
    for text in [
        "A -> B: x\n&note over A: y",
        "A -> B: x\n&return y",
        "A -> B: x\n&activate B",
    ] {
        let error = parse(text).unwrap_err();
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature, "{text}");
    }
}
