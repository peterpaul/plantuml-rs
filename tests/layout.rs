use plantuml_rs::adapters::memory::DenyIncludes;
use plantuml_rs::*;
fn layout(s: &str) -> Result<Pipeline<LaidOut>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new(
            "test",
            format!("@startuml\n{s}\n@enduml"),
        )],
        Options::default(),
    )?
    .preprocess(&DenyIncludes)?
    .parse()?
    .validate()?
    .layout(&BundledFont)
}
#[test]
fn long_message_expands_participant_spacing() {
    let short = layout("A -> B: x").unwrap();
    let long = layout("A -> B: this is a very long message that needs more space").unwrap();
    assert!(long.scenes()[0].bounds().width > short.scenes()[0].bounds().width + 100.0);
}
#[test]
fn self_message_has_loop_and_arrowhead() {
    let p = layout("A -> A: self").unwrap();
    let scene = &p.scenes()[0];
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p,Primitive::Polyline{points,..}if points.len()==4))
    );
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p, Primitive::Polygon { .. }))
    );
}
#[test]
fn nested_fragments_and_activations_fit_bounds() {
    let p=layout("alt available\nloop retry\nA -> B: long\nactivate B\nB --> A: ok\ndeactivate B\nend\nelse no\nA -> A: retry\nend").unwrap();
    let scene = &p.scenes()[0];
    assert!(scene.bounds().height > 200.0);
    for primitive in scene.primitives() {
        let b = primitive.bounds();
        assert!(b.x >= 0.0 && b.y >= 0.0);
        assert!(b.x + b.width <= scene.bounds().width + 0.01);
        assert!(b.y + b.height <= scene.bounds().height + 0.01);
    }
    assert!(
        scene
            .primitives()
            .iter()
            .filter(|p| matches!(p,Primitive::Rect{role,..}if role=="fragment"))
            .count()
            == 2
    );
    assert!(
        scene
            .primitives()
            .iter()
            .any(|p| matches!(p,Primitive::Rect{role,..}if role=="activation"))
    );
}
struct Bad;
impl TextMeasurer for Bad {
    fn measure(&self, _: &str, _: &TextStyle) -> Result<TextMetrics, Diagnostic> {
        Ok(TextMetrics {
            width: f64::NAN,
            ascent: 12.0,
            descent: 3.0,
        })
    }
}
#[test]
fn nonfinite_custom_metrics_are_rejected() {
    let p = Pipeline::new(
        vec![SourceDocument::new(
            "test",
            "@startuml\nA -> B: hi\n@enduml",
        )],
        Options::default(),
    )
    .unwrap()
    .preprocess(&DenyIncludes)
    .unwrap()
    .parse()
    .unwrap()
    .validate()
    .unwrap();
    assert_eq!(
        p.layout(&Bad).unwrap_err().code,
        DiagnosticCode::InvalidMetrics
    );
}
