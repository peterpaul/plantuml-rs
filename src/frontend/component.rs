//! Component diagrams (implemented in the component slice).
use super::blocks::Block;
use crate::{CompiledDiagram, ComponentDiagram, Diagnostic, DiagnosticCode};
pub(crate) fn parse(block: Block, _remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    Err(block.origin.error(
        DiagnosticCode::UnsupportedFeature,
        "component diagrams are not implemented",
    ))
}
pub(crate) fn validate(_diagram: &ComponentDiagram) -> Result<(), Diagnostic> {
    Ok(())
}
