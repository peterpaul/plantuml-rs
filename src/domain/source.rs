use std::sync::Arc;
/// Owned UTF-8 source. Names are canonical identities for include resolvers.
#[derive(Clone, Debug)]
pub struct SourceDocument {
    pub name: String,
    pub text: Arc<str>,
}
impl SourceDocument {
    pub fn new(name: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            text: Arc::from(text.into()),
        }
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
        let prefix = &self.text[..start];
        SourceSpan {
            source: self.name.clone(),
            start,
            end,
            line: prefix.bytes().filter(|b| *b == b'\n').count() + 1,
            column: prefix.rsplit('\n').next().unwrap_or("").chars().count() + 1,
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
