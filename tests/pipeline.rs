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
