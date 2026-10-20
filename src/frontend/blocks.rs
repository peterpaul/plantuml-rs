use crate::{Diagnostic, DiagnosticCode, SourceSpan};
#[derive(Clone, Debug)]
pub struct SourceLine {
    pub text: String,
    pub span: SourceSpan,
    pub context: Vec<crate::DiagnosticContext>,
}
#[derive(Debug)]
pub struct Block {
    pub name: Option<String>,
    pub lines: Vec<SourceLine>,
    pub(crate) origin: SourceLine,
}
impl SourceLine {
    pub(crate) fn error(&self, code: DiagnosticCode, message: impl Into<String>) -> Diagnostic {
        let mut error = Diagnostic::new(code, message).at(self.span.clone());
        error.context = self.context.clone();
        error
    }
}
pub(crate) fn extract(lines: Vec<SourceLine>) -> Result<Vec<Block>, Diagnostic> {
    let mut blocks = Vec::new();
    let mut current: Option<Block> = None;
    for line in lines {
        let text = line.text.trim();
        if text == "@startuml" || text.starts_with("@startuml ") {
            if current.is_some() {
                return Err(line.error(DiagnosticCode::Syntax, "nested diagram block"));
            }
            current = Some(Block {
                name: text
                    .strip_prefix("@startuml")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                lines: Vec::new(),
                origin: line,
            });
        } else if text == "@enduml" {
            blocks.push(
                current
                    .take()
                    .ok_or_else(|| line.error(DiagnosticCode::Syntax, "unexpected @enduml"))?,
            );
        } else if text.starts_with('@') {
            return Err(line.error(
                DiagnosticCode::UnsupportedFeature,
                "unsupported block directive",
            ));
        } else if let Some(block) = &mut current {
            block.lines.push(line);
        } else if !text.is_empty() {
            return Err(line.error(DiagnosticCode::Syntax, "content outside diagram block"));
        }
    }
    if let Some(block) = current {
        return Err(block
            .origin
            .error(DiagnosticCode::Syntax, "unterminated @startuml block"));
    }
    if blocks.is_empty() {
        return Err(Diagnostic::new(DiagnosticCode::Syntax, "no diagram blocks"));
    }
    Ok(blocks)
}
