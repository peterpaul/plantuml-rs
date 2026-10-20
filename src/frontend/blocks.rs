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
}
pub(crate) fn extract(lines: Vec<SourceLine>) -> Result<Vec<Block>, Diagnostic> {
    let mut blocks = Vec::new();
    let mut current: Option<Block> = None;
    for line in lines {
        let text = line.text.trim();
        if text == "@startuml" || text.starts_with("@startuml ") {
            if current.is_some() {
                return Err(
                    Diagnostic::new(DiagnosticCode::Syntax, "nested diagram block").at(line.span),
                );
            }
            current = Some(Block {
                name: text
                    .strip_prefix("@startuml")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                lines: Vec::new(),
            });
        } else if text == "@enduml" {
            blocks.push(current.take().ok_or_else(|| {
                Diagnostic::new(DiagnosticCode::Syntax, "unexpected @enduml").at(line.span)
            })?);
        } else if text.starts_with('@') {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "unsupported block directive",
            )
            .at(line.span));
        } else if let Some(block) = &mut current {
            block.lines.push(line);
        } else if !text.is_empty() {
            return Err(
                Diagnostic::new(DiagnosticCode::Syntax, "content outside diagram block")
                    .at(line.span),
            );
        }
    }
    if current.is_some() {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "unterminated @startuml block",
        ));
    }
    if blocks.is_empty() {
        return Err(Diagnostic::new(DiagnosticCode::Syntax, "no diagram blocks"));
    }
    Ok(blocks)
}
