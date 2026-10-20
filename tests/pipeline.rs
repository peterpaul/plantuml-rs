use plantuml_rs::{DiagnosticCode, Options, Pipeline, SourceDocument};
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
