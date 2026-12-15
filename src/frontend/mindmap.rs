use super::{blocks::Block, syntax::ModelBudget};
use crate::{CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, MindMap, TreeNode, TreeSide};
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut nodes: Vec<TreeNode> = Vec::new();
    let mut ancestors: Vec<usize> = Vec::new();
    let mut title = None;
    let mut side_mode: Option<bool> = None;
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
        // `*` markers give depth; `+`/`-` give depth and a side for depth-1 nodes.
        let marker = text.bytes().next().unwrap_or(b' ');
        let marker_side = match marker {
            b'+' => Some(TreeSide::Right),
            b'-' => Some(TreeSide::Left),
            _ => None,
        };
        // The root is a `*` node at depth 1, so a `+`/`-` side child is one level below it.
        let markers = if marker_side.is_some() {
            text.bytes().take_while(|b| *b == marker).count()
        } else {
            text.bytes().take_while(|b| *b == b'*').count()
        };
        if markers == 0 {
            return Err(line.error(
                DiagnosticCode::UnsupportedFeature,
                "expected mind-map * or +/- depth markers",
            ));
        }
        let depth = if marker_side.is_some() {
            markers + 1
        } else {
            markers
        };
        let label = text[markers..].trim();
        if label.is_empty() || !text[markers..].starts_with(char::is_whitespace) {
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
        let side = match parent {
            None => TreeSide::Root,
            Some(_) if side_mode.is_some_and(|m: bool| m != marker_side.is_some()) => {
                return Err(line.error(
                    DiagnosticCode::Syntax,
                    "mind-map cannot mix * markers with +/- side markers",
                ));
            }
            Some(p) if nodes[p].side == TreeSide::Root => marker_side.unwrap_or(TreeSide::Right),
            Some(p) => {
                let inherited = nodes[p].side;
                match marker_side {
                    Some(m) if m != inherited => {
                        return Err(line.error(
                            DiagnosticCode::Syntax,
                            "mind-map side cannot change below depth 1",
                        ));
                    }
                    _ => inherited,
                }
            }
        };
        if parent.is_some() {
            side_mode.get_or_insert(marker_side.is_some());
        }
        let id = nodes.len();
        ancestors.push(id);
        nodes.push(TreeNode {
            label: label.into(),
            parent,
            side,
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
