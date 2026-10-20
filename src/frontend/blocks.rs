use crate::{Diagnostic, DiagnosticCode, SourceSpan};
#[derive(Clone, Debug)]
pub struct SourceLine {
    pub text: String,
    pub span: SourceSpan,
    pub context: Vec<crate::DiagnosticContext>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Uml,
    MindMap,
}
#[derive(Debug)]
pub struct Block {
    pub kind: BlockKind,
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
    let mut literal = super::presentation::LiteralScope::default();
    for line in lines {
        let text = line.text.trim();
        if let Some(block) = &mut current
            && !matches!(text, "@enduml" | "@endmindmap")
            && literal.consume(text)
        {
            block.lines.push(line);
            continue;
        }
        let directive = text.split_whitespace().next().unwrap_or("");
        if matches!(directive, "@startuml" | "@startmindmap") {
            if current.is_some() {
                return Err(line.error(DiagnosticCode::Syntax, "nested diagram block"));
            }
            current = Some(Block {
                kind: if directive == "@startuml" {
                    BlockKind::Uml
                } else {
                    BlockKind::MindMap
                },
                name: {
                    let name = text[directive.len()..].trim();
                    (!name.is_empty()).then(|| name.to_owned())
                },
                lines: Vec::new(),
                origin: line,
            });
        } else if matches!(text, "@enduml" | "@endmindmap") {
            let block = current
                .take()
                .ok_or_else(|| line.error(DiagnosticCode::Syntax, "unexpected end directive"))?;
            let expected = if block.kind == BlockKind::Uml {
                "@enduml"
            } else {
                "@endmindmap"
            };
            if text != expected {
                return Err(line.error(DiagnosticCode::Syntax, format!("expected {expected}")));
            }
            blocks.push(block);
            literal = super::presentation::LiteralScope::default();
        } else if text.starts_with('@') {
            return Err(line.error(
                DiagnosticCode::UnsupportedFeature,
                "unsupported block directive",
            ));
        } else if let Some(block) = &mut current {
            if !text.is_empty() {
                block.lines.push(line);
            }
        } else if !text.is_empty() {
            return Err(line.error(DiagnosticCode::Syntax, "content outside diagram block"));
        }
    }
    if let Some(block) = current {
        return Err(block
            .origin
            .error(DiagnosticCode::Syntax, "unterminated diagram block"));
    }
    if blocks.is_empty() {
        return Err(Diagnostic::new(DiagnosticCode::Syntax, "no diagram blocks"));
    }
    Ok(blocks)
}
