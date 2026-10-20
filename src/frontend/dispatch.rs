//! Family selection belongs to source semantics, independently of input/output adapters.
use super::{
    blocks::{Block, BlockKind},
    classes, mindmap, sequence,
};
use crate::{CompiledDiagram, Diagnostic, DiagnosticCode, Diagram};
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    if block.kind == BlockKind::MindMap {
        return mindmap::parse(block, remaining);
    }
    let mut structural = None;
    let mut interaction = None;
    let mut activity = None;
    let mut literal = super::presentation::LiteralScope::default();
    for line in &block.lines {
        let text = line.text.trim();
        if literal.consume(text) {
            continue;
        }
        if text.starts_with("class ") || text.starts_with("interface ") {
            structural.get_or_insert(line);
        } else if text == "start"
            || text == "stop"
            || text.starts_with(':')
            || text.starts_with("if (")
            || text.starts_with("while (")
        {
            activity.get_or_insert(line);
        } else if text.starts_with("participant ") || text.starts_with("actor ") {
            interaction.get_or_insert(line);
        }
    }
    if let Some(line) = activity {
        if structural.is_some() || interaction.is_some() {
            return Err(line.error(
                DiagnosticCode::AmbiguousFamily,
                "mixed activity and UML declarations",
            ));
        }
        return super::activity::parse(block, remaining);
    }
    if structural.is_some() {
        if let Some(line) = interaction {
            return Err(line.error(
                DiagnosticCode::AmbiguousFamily,
                "mixed sequence and class declarations",
            ));
        }
        classes::parse(block, remaining)
    } else {
        sequence::parse(block, remaining)
    }
}
pub(crate) fn validate(diagram: &Diagram) -> Result<(), Diagnostic> {
    match diagram {
        Diagram::Sequence(s) => sequence::validate(s),
        Diagram::Class(_) => Ok(()),
        Diagram::MindMap(t) => mindmap::validate(t),
        Diagram::Activity(a) => super::activity::validate(a),
    }
}
