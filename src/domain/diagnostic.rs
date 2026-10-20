use super::source::SourceSpan;
use std::fmt;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticCode {
    Syntax,
    UnsupportedFeature,
    ResourceLimit,
    IncludeCycle,
    IncludeDenied,
    AmbiguousFamily,
    DuplicateAlias,
    UnknownIdentifier,
    InvalidActivation,
    InvalidMetrics,
    Io,
}
#[derive(Clone, Debug)]
pub struct DiagnosticContext {
    pub message: String,
    pub span: Option<SourceSpan>,
}
#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub message: String,
    pub span: Option<SourceSpan>,
    pub context: Vec<DiagnosticContext>,
}
impl Diagnostic {
    pub fn new(code: DiagnosticCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            span: None,
            context: Vec::new(),
        }
    }
    pub fn at(mut self, span: SourceSpan) -> Self {
        self.span = Some(span);
        self
    }
}
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(s) = &self.span {
            write!(f, "{}:{}:{}: ", s.source, s.line, s.column)?;
        }
        write!(f, "{:?}: {}", self.code, self.message)?;
        for c in &self.context {
            write!(f, "\n  {}", c.message)?;
            if let Some(s) = &c.span {
                write!(f, " at {}:{}:{}", s.source, s.line, s.column)?;
            }
        }
        Ok(())
    }
}
impl std::error::Error for Diagnostic {}
