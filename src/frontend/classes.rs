use super::{
    blocks::Block,
    graph_notes::{self, OpenNote, Started},
    syntax,
};
use crate::{
    ClassDiagram, ClassKind, ClassNode, ClassPackage, ClassRelation, CompiledDiagram, Diagnostic,
    DiagnosticCode, Diagram, GraphNote, RelationKind,
};
use std::collections::BTreeMap;
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut budget = syntax::ModelBudget::new(remaining);
    let mut nodes: Vec<ClassNode> = Vec::new();
    let mut aliases: BTreeMap<String, usize> = BTreeMap::new();
    let mut declared: Vec<bool> = Vec::new();
    let mut relations = Vec::new();
    let mut title = None;
    let mut direction = None;
    let mut body: Option<usize> = None;
    let mut body_origin = None;
    let mut notes: Vec<GraphNote> = Vec::new();
    let mut note_block: Option<OpenNote> = None;
    let mut packages: Vec<ClassPackage> = Vec::new();
    let mut package_aliases: BTreeMap<String, usize> = BTreeMap::new();
    // Open package ids, innermost last, and the source line that opened each one.
    let mut open_packages: Vec<usize> = Vec::new();
    let mut package_origins = Vec::new();
    for line in block.lines {
        let text = line.text.trim();
        let result = (|| -> Result<(), Diagnostic> {
            if let Some(open) = note_block.as_mut() {
                if text == "end note" {
                    let done = note_block.take().expect("open note").finish()?;
                    notes.push(done);
                } else {
                    open.push(text);
                }
                return Ok(());
            }
            if let Some(id) = body {
                if text == "}" {
                    body = None;
                } else {
                    budget.charge()?;
                    nodes[id].members.push(text.into());
                }
                return Ok(());
            }
            if text == "}" && !open_packages.is_empty() {
                open_packages.pop();
                package_origins.pop();
                return Ok(());
            }
            if syntax::direction_statement(&mut direction, text)? {
                return Ok(());
            }
            if let Some(started) = graph_notes::start(
                text,
                &line,
                |alias| aliases.get(alias).copied(),
                &mut budget,
            )? {
                if !open_packages.is_empty() {
                    return Err(Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        "notes inside packages are unsupported",
                    ));
                }
                match started {
                    Started::Inline(note) => notes.push(note),
                    Started::Block(open) => note_block = Some(open),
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
            for keyword in ["package ", "namespace "] {
                let Some(rest) = text
                    .strip_prefix(keyword)
                    .and_then(|rest| rest.strip_suffix('{'))
                else {
                    continue;
                };
                let (alias, label) = syntax::declaration(rest.trim())?;
                if package_aliases.contains_key(&alias) {
                    return Err(Diagnostic::new(
                        DiagnosticCode::DuplicateAlias,
                        format!("duplicate package {alias}"),
                    ));
                }
                let id = packages.len();
                budget.charge()?;
                package_aliases.insert(alias.clone(), id);
                packages.push(ClassPackage {
                    alias,
                    label,
                    parent: open_packages.last().copied(),
                    span: line.span.clone(),
                    context: line.context.clone(),
                });
                open_packages.push(id);
                package_origins.push(line.clone());
                return Ok(());
            }
            let current_package = open_packages.last().copied();
            for (prefix, interface, kind) in [
                ("class ", false, ClassKind::Class),
                ("interface ", true, ClassKind::Class),
                ("abstract class ", false, ClassKind::AbstractClass),
                ("enum ", false, ClassKind::Enum),
                ("annotation ", false, ClassKind::Annotation),
            ] {
                if let Some(rest) = text.strip_prefix(prefix) {
                    let (has_body, rest) = if let Some(rest) = rest.strip_suffix("{}") {
                        (false, rest.trim())
                    } else if let Some(rest) = rest.strip_suffix('{') {
                        (true, rest.trim())
                    } else {
                        (false, rest)
                    };
                    let (rest, stereotype) = syntax::stereotype(rest)?;
                    let (alias, label) = syntax::declaration(rest)?;
                    let stereotype = if kind == ClassKind::Annotation {
                        if stereotype.is_some() {
                            return Err(Diagnostic::new(
                                DiagnosticCode::UnsupportedFeature,
                                "annotation takes no explicit stereotype",
                            ));
                        }
                        Some("annotation".to_string())
                    } else {
                        stereotype
                    };
                    let id = if let Some(&id) = aliases.get(&alias) {
                        if declared[id] {
                            return Err(Diagnostic::new(
                                DiagnosticCode::DuplicateAlias,
                                format!("duplicate class {alias}"),
                            ));
                        }
                        nodes[id].label = label;
                        nodes[id].interface = interface;
                        nodes[id].kind = kind;
                        nodes[id].package = current_package;
                        if stereotype.is_some() {
                            nodes[id].stereotype = stereotype;
                        }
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
                            stereotype,
                            members: Vec::new(),
                            kind,
                            package: current_package,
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
            let (left, arrow, right) = syntax::relation(
                head,
                &[
                    "<|--", "<|..", "--|>", "..|>", "-->", "<--", "..>", "<..", "*--", "o--",
                    "--*", "--o", "--", "..", "<|-", "-|>", "->", "<-", "*-", "-*", "o-", "-o",
                    "-",
                ],
            )
            .ok_or_else(|| {
                Diagnostic::new(
                    DiagnosticCode::UnsupportedFeature,
                    format!("unsupported class statement: {text}"),
                )
            })?;
            let arrow = syntax::double_dash(arrow);
            let (a_name, a_card) = endpoint(left, false)?;
            let (b_name, b_card) = endpoint(right, true)?;
            let mut ensure = |token: syntax::Token| -> Result<usize, Diagnostic> {
                if !token.quoted && !syntax::identifier(&token.value) {
                    return Err(Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        "unsupported class identifier or relationship",
                    ));
                }
                if package_aliases.contains_key(&token.value) {
                    return Err(Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        "relations to packages are unsupported",
                    ));
                }
                if let Some(id) = aliases.get(&token.value) {
                    return Ok(*id);
                }
                budget.charge()?;
                let id = nodes.len();
                aliases.insert(token.value.clone(), id);
                nodes.push(ClassNode {
                    alias: token.value.clone(),
                    label: token.value,
                    interface: false,
                    stereotype: None,
                    members: Vec::new(),
                    kind: ClassKind::Class,
                    package: current_package,
                });
                declared.push(false);
                Ok(id)
            };
            let a = ensure(a_name)?;
            let b = ensure(b_name)?;
            let reverse = matches!(arrow, "<|--" | "<|.." | "<--" | "<.." | "--*" | "--o");
            let kind = match arrow {
                "<|--" | "--|>" => RelationKind::Inheritance,
                "<|.." | "..|>" => RelationKind::Realization,
                "..>" | "<.." => RelationKind::Dependency,
                "*--" | "--*" => RelationKind::Composition,
                "o--" | "--o" => RelationKind::Aggregation,
                "--" => RelationKind::Undirected,
                ".." => RelationKind::DashedUndirected,
                _ => RelationKind::Association,
            };
            let (from, to, from_cardinality, to_cardinality) = if reverse {
                (b, a, b_card, a_card)
            } else {
                (a, b, a_card, b_card)
            };
            budget.charge()?;
            relations.push(ClassRelation {
                from_cardinality,
                to_cardinality,
                from,
                to,
                kind,
                label: label.into(),
                reversed_arrow: reverse,
            });
            Ok(())
        })();
        if let Err(mut err) = result {
            err.span = Some(line.span);
            err.context = line.context;
            return Err(err);
        }
    }
    if let Some(open) = note_block {
        return Err(open.unclosed());
    }
    if body.is_some() {
        return Err(body_origin
            .expect("body has source")
            .error(DiagnosticCode::Syntax, "unclosed class body"));
    }
    if let Some(origin) = package_origins.last() {
        return Err(origin.error(DiagnosticCode::Syntax, "unclosed package"));
    }
    if !packages.is_empty() && direction == Some(crate::GraphDirection::LeftToRight) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "left to right direction is unsupported with packages",
        ));
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::Class(ClassDiagram {
            nodes,
            relations,
            direction: direction.unwrap_or_default(),
            notes,
            packages,
        }),
    })
}

fn endpoint(
    input: &str,
    cardinality_first: bool,
) -> Result<(syntax::Token, Option<String>), Diagnostic> {
    let mut tokens = syntax::tokens(input)?;
    if tokens.len() == 1 {
        return Ok((tokens.remove(0), None));
    }
    if tokens.len() == 2 {
        let index = if cardinality_first { 0 } else { 1 };
        if tokens[index].quoted {
            let card = tokens.remove(index).value;
            return Ok((tokens.remove(0), Some(card)));
        }
    }
    Err(Diagnostic::new(
        DiagnosticCode::UnsupportedFeature,
        "expected class identifier with optional quoted cardinality",
    ))
}
