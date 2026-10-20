use super::{blocks::Block, syntax};
use crate::{
    ClassDiagram, ClassNode, ClassRelation, CompiledDiagram, Diagnostic, DiagnosticCode, Diagram,
    RelationKind,
};
use std::collections::BTreeMap;
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut budget = syntax::ModelBudget::new(remaining);
    let mut nodes: Vec<ClassNode> = Vec::new();
    let mut aliases: BTreeMap<String, usize> = BTreeMap::new();
    let mut declared: Vec<bool> = Vec::new();
    let mut relations = Vec::new();
    let mut title = None;
    let mut body: Option<usize> = None;
    let mut body_origin = None;
    for line in block.lines {
        let text = line.text.trim();
        let result = (|| -> Result<(), Diagnostic> {
            if let Some(id) = body {
                if text == "}" {
                    body = None;
                } else {
                    budget.charge()?;
                    nodes[id].members.push(text.into());
                }
                return Ok(());
            }
            if let Some(label) = text.strip_prefix("title ") {
                if title.is_some() {
                    return Err(Diagnostic::new(DiagnosticCode::Syntax, "duplicate title"));
                }
                title = Some(label.into());
                return Ok(());
            }
            for (prefix, interface) in [("class ", false), ("interface ", true)] {
                if let Some(rest) = text.strip_prefix(prefix) {
                    let (has_body, rest) = if let Some(rest) = rest.strip_suffix('{') {
                        (true, rest.trim())
                    } else {
                        (false, rest)
                    };
                    let (alias, label) = syntax::declaration(rest)?;
                    let id = if let Some(&id) = aliases.get(&alias) {
                        if declared[id] {
                            return Err(Diagnostic::new(
                                DiagnosticCode::DuplicateAlias,
                                format!("duplicate class {alias}"),
                            ));
                        }
                        nodes[id].label = label;
                        nodes[id].interface = interface;
                        declared[id] = true;
                        id
                    } else {
                        let id = nodes.len();
                        aliases.insert(alias.clone(), id);
                        budget.charge()?;
                        nodes.push(ClassNode {
                            alias,
                            label,
                            interface,
                            members: Vec::new(),
                        });
                        declared.push(true);
                        id
                    };
                    if has_body {
                        body = Some(id);
                        body_origin = Some(line.clone());
                    }
                    return Ok(());
                }
            }
            let (head, label) = syntax::split_label(text);
            let (left, arrow, right) = syntax::relation(head, &["<|--", "<|..", "-->", "..>"])
                .ok_or_else(|| {
                    Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        format!("unsupported class statement: {text}"),
                    )
                })?;
            let mut ensure = |name: &str| -> Result<usize, Diagnostic> {
                let t = syntax::tokens(name)?;
                if t.len() != 1 || (!t[0].quoted && !syntax::identifier(&t[0].value)) {
                    return Err(Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        "unsupported class identifier, relationship, or cardinality",
                    ));
                }
                let name = &t[0].value;
                if let Some(id) = aliases.get(name) {
                    return Ok(*id);
                }
                let id = nodes.len();
                aliases.insert(name.clone(), id);
                budget.charge()?;
                nodes.push(ClassNode {
                    alias: name.clone(),
                    label: name.clone(),
                    interface: false,
                    members: Vec::new(),
                });
                declared.push(false);
                Ok(id)
            };
            let a = ensure(left)?;
            let b = ensure(right)?;
            let (from, to, kind) = match arrow {
                "<|--" => (b, a, RelationKind::Inheritance),
                "<|.." => (b, a, RelationKind::Realization),
                "..>" => (a, b, RelationKind::Dependency),
                _ => (a, b, RelationKind::Association),
            };
            budget.charge()?;
            relations.push(ClassRelation {
                from,
                to,
                kind,
                label: label.into(),
            });
            Ok(())
        })();
        if let Err(mut err) = result {
            err.span = Some(line.span);
            err.context = line.context;
            return Err(err);
        }
    }
    if body.is_some() {
        return Err(body_origin
            .expect("body has source")
            .error(DiagnosticCode::Syntax, "unclosed class body"));
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::Class(ClassDiagram { nodes, relations }),
    })
}
