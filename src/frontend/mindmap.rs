use super::{blocks::Block, syntax::ModelBudget};
use crate::{CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, MindMap, TreeNode};
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut nodes = Vec::new();
    let mut ancestors = Vec::new();
    let mut title = None;
    let mut budget = ModelBudget::new(remaining);
    for line in block.lines {
        let text = line.text.trim();
        if let Some(label) = text.strip_prefix("title ") {
            if title.is_some() {
                return Err(line.error(DiagnosticCode::Syntax, "duplicate title"));
            }
            title = Some(label.into());
            continue;
        }
        let depth = text.bytes().take_while(|b| *b == b'*').count();
        if depth == 0 {
            return Err(line.error(
                DiagnosticCode::UnsupportedFeature,
                "expected mind-map * depth markers",
            ));
        }
        let label = text[depth..].trim();
        if label.is_empty() || !text[depth..].starts_with(char::is_whitespace) {
            return Err(line.error(
                DiagnosticCode::Syntax,
                "mind-map node needs a nonempty label after its markers",
            ));
        }
        if label.starts_with(['[', '_']) {
            return Err(line.error(
                DiagnosticCode::UnsupportedFeature,
                "styled/unboxed mind-map nodes are not implemented",
            ));
        }
        if (nodes.is_empty() && depth != 1)
            || (!nodes.is_empty() && depth == 1)
            || depth > ancestors.len() + 1
        {
            return Err(line.error(
                DiagnosticCode::Syntax,
                "expected one root and no skipped tree depths",
            ));
        }
        budget.charge().map_err(|_| {
            line.error(
                DiagnosticCode::ResourceLimit,
                "model element limit exceeded",
            )
        })?;
        ancestors.truncate(depth - 1);
        let parent = ancestors.last().copied();
        let id = nodes.len();
        ancestors.push(id);
        nodes.push(TreeNode {
            label: label.into(),
            parent,
            span: line.span,
            context: line.context,
        });
    }
    if nodes.is_empty() {
        return Err(block
            .origin
            .error(DiagnosticCode::Syntax, "mind map requires a root"));
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::MindMap(MindMap { nodes }),
    })
}
pub(crate) fn validate(tree: &MindMap) -> Result<(), Diagnostic> {
    for (i, node) in tree.nodes.iter().enumerate() {
        if (i == 0 && node.parent.is_some()) || (i > 0 && node.parent.is_none_or(|p| p >= i)) {
            let mut error = Diagnostic::new(DiagnosticCode::Syntax, "invalid tree parent")
                .at(node.span.clone());
            error.context = node.context.clone();
            return Err(error);
        }
    }
    Ok(())
}
