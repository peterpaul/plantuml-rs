use std::sync::Arc;
/// Owned UTF-8 source. Names are canonical identities for include resolvers.
#[derive(Clone, Debug)]
pub struct SourceDocument {
    pub name: String,
    pub(crate) text: Arc<str>,
    line_starts: Arc<[usize]>,
}
impl SourceDocument {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        let text = text.into();
        let line_starts: Vec<_> = std::iter::once(0)
            .chain(
                text.bytes()
                    .enumerate()
                    .filter(|(_, b)| *b == b'\n')
                    .map(|(i, _)| i + 1),
            )
            .collect();
        Self {
            name: name.into(),
            text: Arc::from(text),
            line_starts: Arc::from(line_starts),
        }
    }
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Returns a source location; byte offsets are clamped to UTF-8 boundaries.
    pub fn span(&self, start: usize, end: usize) -> SourceSpan {
        let mut start = start.min(self.text.len());
        while !self.text.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = end.max(start).min(self.text.len());
        while !self.text.is_char_boundary(end) {
            end -= 1;
        }
        let line = self.line_starts.partition_point(|offset| *offset <= start);
        let line_start = self.line_starts[line - 1];
        SourceSpan {
            source: self.name.clone(),
            start,
            end,
            line,
            column: self.text[line_start..start].chars().count() + 1,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSpan {
    pub source: String,
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}
