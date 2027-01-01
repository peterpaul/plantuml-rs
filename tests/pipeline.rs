use plantuml_rs::{DiagnosticCode, LayoutBackend, Options, Pipeline, SourceDocument};
#[test]
fn loaded_rejects_source_over_budget() {
    let mut options = Options::default();
    options.limits.source_bytes = 2;
    let result = Pipeline::new(vec![SourceDocument::new("in", "abc")], options);
    assert_eq!(result.err().unwrap().code, DiagnosticCode::ResourceLimit);
}
#[test]
fn unicode_span_uses_correct_line_column() {
    let source = SourceDocument::new("in", "line\néβ bad");
    let span = source.span(7, 9);
    assert_eq!((span.line, span.column), (2, 2));
}
#[cfg(not(feature = "dot-engine"))]
#[test]
fn dot_backend_without_feature_is_diagnostic() {
    let mut options = Options::default();
    options.layout = LayoutBackend::GraphvizDot;
    let err = Pipeline::new(
        vec![SourceDocument::new("x", "@startuml\nA -> B\n@enduml")],
        options,
    )
    .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::UnsupportedFeature);
    assert!(err.message.contains("dot-engine"));
}
#[test]
fn default_backend_is_orthogonal() {
    assert_eq!(Options::default().layout, LayoutBackend::Orthogonal);
}
#[cfg(feature = "dot-engine")]
#[test]
fn sequence_ignores_dot_backend() {
    // Sequence diagrams are not graph families: the backend never reaches their layout,
    // so both configurations must emit identical SVG bytes.
    let source = "@startuml\nAlice -> Bob: hello\nBob --> Alice: ack\n@enduml";
    let default = plantuml_rs::render_svg(source, &Options::default()).unwrap();
    let options = Options {
        layout: LayoutBackend::GraphvizDot,
        ..Options::default()
    };
    let dot = plantuml_rs::render_svg(source, &options).unwrap();
    assert_eq!(default.len(), dot.len());
    for (a, b) in default.iter().zip(&dot) {
        assert_eq!(a.bytes, b.bytes);
    }
}
#[cfg(feature = "dot-engine")]
#[test]
fn dot_backend_renders_state_diagrams() {
    // The state family is implemented in dot mode: a transition renders as a
    // spline (Bezier path), not the stub diagnostic.
    let options = Options {
        layout: LayoutBackend::GraphvizDot,
        ..Options::default()
    };
    let artifacts =
        plantuml_rs::render_svg("@startuml\nstate A\nstate B\nA --> B\n@enduml", &options).unwrap();
    let svg = String::from_utf8(artifacts[0].bytes.clone()).unwrap();
    assert!(
        svg.contains(" C"),
        "state dot-mode SVG has no spline: {svg}"
    );
}

#[cfg(feature = "dot-engine")]
#[test]
fn dot_backend_renders_c4() {
    // C4 diagrams now have a dot-engine layout (the final family); a minimal
    // context diagram renders in dot mode.
    let options = Options {
        layout: LayoutBackend::GraphvizDot,
        ..Options::default()
    };
    let artifacts = plantuml_rs::render_svg(
        "@startuml\n!include <C4/C4_Context>\ntitle Stub check\nPerson(user, \"User\")\n@enduml",
        &options,
    )
    .unwrap();
    let svg = String::from_utf8(artifacts[0].bytes.clone()).unwrap();
    assert!(
        svg.contains("User"),
        "c4 dot-mode SVG has no person label: {svg}"
    );
    assert!(
        svg.contains("data-role=\"c4-element\""),
        "c4 dot-mode SVG has no element rect: {svg}"
    );
}
