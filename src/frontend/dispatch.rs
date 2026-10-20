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
    let mut in_class = false;
    for line in &block.lines {
        let text = line.text.trim();
        if in_class {
            if text == "}" {
                in_class = false;
            }
            continue;
        }
        if text.starts_with("class ") || text.starts_with("interface ") {
            structural.get_or_insert(line);
            in_class = text.ends_with('{');
        } else if text.starts_with("participant ") || text.starts_with("actor ") {
            interaction.get_or_insert(line);
        }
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
    }
}
