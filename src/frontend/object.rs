//! Object diagrams: declared objects, literal field lines and structural links.
use super::{
    blocks::{Block, SourceLine},
    graph_notes::{self, OpenNote, Started},
    syntax::{self, ModelBudget},
};
use crate::{
    CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, GraphNote, MapEntry, ObjectDiagram,
    ObjectField, ObjectLink, ObjectLinkKind as Kind, ObjectNode, ObjectNodeKind,
};
use std::collections::BTreeMap;
const ARROWS: [&str; 17] = [
    "-->", "<--", "..>", "<..", "*--", "o--", "--*", "--o", "--", "..", "->", "<-", "*-", "-*",
    "o-", "-o", "-",
];
fn unsupported(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::UnsupportedFeature, message)
}
/// A field or link recorded before alias resolution.
enum Pending {
    Field {
        alias: String,
        text: String,
    },
    Link {
        from: String,
        to: String,
        kind: Kind,
        label: String,
        from_cardinality: Option<String>,
        to_cardinality: Option<String>,
        reversed_arrow: bool,
    },
}
/// `Name` with an optional quoted cardinality before (`cardinality_first`) or after it.
fn endpoint(input: &str, cardinality_first: bool) -> Result<(String, Option<String>), Diagnostic> {
    let mut tokens = syntax::tokens(input)?;
    if tokens.is_empty() {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "object link needs an alias on both sides",
        ));
    }
    let card = match tokens.len() {
        1 => None,
        2 => {
            let index = if cardinality_first { 0 } else { 1 };
            if !tokens[index].quoted {
                return Err(unsupported(
                    "expected object alias with optional quoted cardinality",
                ));
            }
            Some(tokens.remove(index).value)
        }
        _ => {
            return Err(unsupported(
                "expected object alias with optional quoted cardinality",
            ));
        }
    };
    let name = tokens.remove(0);
    if name.quoted || !syntax::identifier(&name.value) {
        return Err(unsupported(
            "object link endpoints must be declared aliases",
        ));
    }
    Ok((name.value, card))
}
struct Builder {
    nodes: Vec<ObjectNode>,
    aliases: BTreeMap<String, usize>,
    pending: Vec<(Pending, SourceLine)>,
    budget: ModelBudget,
    /// Object receiving body lines, with the line that opened the body.
    body: Option<(usize, SourceLine)>,
    notes: Vec<GraphNote>,
    /// Block note whose literal body continues until `end note`.
    note: Option<OpenNote>,
}
impl Builder {
    fn declare(
        &mut self,
        rest: &str,
        line: &SourceLine,
        kind: ObjectNodeKind,
    ) -> Result<(), Diagnostic> {
        let rest = rest.trim();
        let empty_body = rest
            .strip_suffix('}')
            .and_then(|r| r.trim_end().strip_suffix('{'));
        let (rest, opens) = if let Some(r) = empty_body {
            (r.trim(), false)
        } else if let Some(r) = rest.strip_suffix('{') {
            (r.trim(), true)
        } else {
            (rest, false)
        };
        let (rest, stereotype) = syntax::stereotype(rest)?;
        if kind == ObjectNodeKind::Map && stereotype.is_some() {
            return Err(unsupported("map stereotypes are not supported"));
        }
        for token in syntax::tokens(rest)?.iter().filter(|t| !t.quoted) {
            let v = token.value.as_str();
            if v.contains(['{', '}']) {
                return Err(unsupported(
                    "inline object bodies with content are not supported; put fields on separate lines",
                ));
            }
            if v.starts_with("<<") {
                return Err(unsupported("stereotype must follow the object name"));
            }
            if v.starts_with('#') {
                return Err(unsupported("per-object colors are not implemented"));
            }
        }
        let (alias, label) = syntax::display_declaration(rest)?;
        if self.aliases.contains_key(&alias) {
            return Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate object {alias}"),
            ));
        }
        self.budget.charge()?;
        let id = self.nodes.len();
        self.nodes.push(ObjectNode {
            alias: alias.clone(),
            label,
            stereotype,
            fields: Vec::new(),
            kind,
            entries: Vec::new(),
            span: line.span.clone(),
            context: line.context.clone(),
        });
        self.aliases.insert(alias.clone(), id);
        if opens {
            self.body = Some((id, line.clone()));
        }
        Ok(())
    }
    /// One body line of a map: `key => value`, a blank line, or an unsupported form.
    fn map_row(&mut self, id: usize, text: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        let (key, value) = if text.is_empty() {
            ("", "")
        } else if text.starts_with('*') {
            return Err(unsupported("map header rows (*) are not supported"));
        } else if let Some((key, value)) = text.split_once("=>") {
            (key.trim(), value.trim())
        } else {
            return Err(unsupported(format!(
                "map rows need the form key => value: {text}"
            )));
        };
        self.budget.charge()?;
        self.nodes[id].entries.push(MapEntry {
            key: key.into(),
            value: value.into(),
            span: line.span.clone(),
            context: line.context.clone(),
        });
        Ok(())
    }

    fn statement(
        &mut self,
        raw: &str,
        line: &SourceLine,
        title: &mut Option<String>,
    ) -> Result<(), Diagnostic> {
        let text = raw.trim();
        if let Some(open) = self.note.as_mut() {
            if text == "end note" {
                let done = self.note.take().expect("open note").finish()?;
                self.notes.push(done);
            } else {
                open.push(text);
            }
            return Ok(());
        }
        if let Some((id, _)) = self.body.clone() {
            if text == "}" {
                self.body = None;
            } else if self.nodes[id].kind == ObjectNodeKind::Map {
                self.map_row(id, text, line)?;
            } else {
                self.budget.charge()?;
                let alias = self.nodes[id].alias.clone();
                self.pending.push((
                    Pending::Field {
                        alias,
                        text: text.into(),
                    },
                    line.clone(),
                ));
            }
            return Ok(());
        }
        if let Some(started) = graph_notes::start(
            text,
            line,
            |alias| self.aliases.get(alias).copied(),
            &mut self.budget,
        )? {
            match started {
                Started::Inline(note) => self.notes.push(note),
                Started::Block(open) => self.note = Some(open),
            }
            return Ok(());
        }
        if let Some(label) = text.strip_prefix("title ") {
            if title.is_some() {
                return Err(Diagnostic::new(DiagnosticCode::Syntax, "duplicate title"));
            }
            *title = Some(label.into());
            return Ok(());
        }
        if let Some(rest) = text.strip_prefix("object")
            && rest.starts_with(char::is_whitespace)
        {
            return self.declare(rest, line, ObjectNodeKind::Object);
        }
        if let Some(rest) = text.strip_prefix("map")
            && rest.starts_with(char::is_whitespace)
        {
            return self.declare(rest, line, ObjectNodeKind::Map);
        }
        let (head, label) = syntax::split_label(text);
        if label.starts_with(':') {
            return Err(unsupported(
                "ports such as A::x are not object link endpoints",
            ));
        }
        if head.contains("<|") || head.contains("|>") {
            return Err(unsupported(
                "inheritance and realization are not object links",
            ));
        }
        if let Some((left, arrow, right)) = syntax::relation(head, &ARROWS) {
            let arrow = syntax::double_dash(arrow);
            let (a, a_card) = endpoint(left, false)?;
            let (b, b_card) = endpoint(right, true)?;
            let (kind, reverse) = match arrow {
                "--" => (Kind::Association, false),
                "-->" => (Kind::Directed, false),
                "<--" => (Kind::Directed, true),
                ".." => (Kind::DashedAssociation, false),
                "..>" => (Kind::Dependency, false),
                "<.." => (Kind::Dependency, true),
                "*--" => (Kind::Composition, false),
                "--*" => (Kind::Composition, true),
                "o--" => (Kind::Aggregation, false),
                _ => (Kind::Aggregation, true),
            };
            let (from, to, from_cardinality, to_cardinality) = if reverse {
                (b, a, b_card, a_card)
            } else {
                (a, b, a_card, b_card)
            };
            self.budget.charge()?;
            self.pending.push((
                Pending::Link {
                    from,
                    to,
                    kind,
                    label: label.into(),
                    from_cardinality,
                    to_cardinality,
                    reversed_arrow: reverse,
                },
                line.clone(),
            ));
            return Ok(());
        }
        if head.len() < text.len() && syntax::identifier(head.trim()) {
            self.budget.charge()?;
            self.pending.push((
                Pending::Field {
                    alias: head.trim().into(),
                    text: label.into(),
                },
                line.clone(),
            ));
            return Ok(());
        }
        Err(unsupported(format!("unsupported object statement: {text}")))
    }
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut build = Builder {
        nodes: Vec::new(),
        aliases: BTreeMap::new(),
        pending: Vec::new(),
        budget: ModelBudget::new(remaining),
        body: None,
        notes: Vec::new(),
        note: None,
    };
    let mut title = None;
    let mut direction = None;
    for line in &block.lines {
        // Body lines are literal fields or map rows, so direction applies only outside bodies.
        if build.body.is_none()
            && syntax::direction_statement(&mut direction, line.text.trim())
                .map_err(|e| line.error(e.code, e.message))?
        {
            continue;
        }
        build
            .statement(&line.text, line, &mut title)
            .map_err(|e| line.error(e.code, e.message))?;
    }
    if let Some((_, origin)) = build.body {
        return Err(origin.error(DiagnosticCode::Syntax, "unclosed object body"));
    }
    if let Some(open) = build.note {
        return Err(open.unclosed());
    }
    // Fields and links may precede the declarations they reference.
    let mut links = Vec::new();
    for (pending, line) in build.pending {
        let resolve = |alias: &str| {
            build.aliases.get(alias).copied().ok_or_else(|| {
                line.error(
                    DiagnosticCode::UnknownIdentifier,
                    format!("unknown object {alias}; declare it with object {alias}"),
                )
            })
        };
        match pending {
            Pending::Field { alias, text } => {
                let id = resolve(&alias)?;
                if build.nodes[id].kind == ObjectNodeKind::Map {
                    return Err(line.error(
                        DiagnosticCode::UnsupportedFeature,
                        format!("map {alias} takes key => value rows inside its body"),
                    ));
                }
                build.nodes[id].fields.push(ObjectField {
                    text,
                    span: line.span.clone(),
                    context: line.context.clone(),
                });
            }
            Pending::Link {
                from,
                to,
                kind,
                label,
                from_cardinality,
                to_cardinality,
                reversed_arrow,
            } => {
                links.push(ObjectLink {
                    from: resolve(&from)?,
                    to: resolve(&to)?,
                    kind,
                    label,
                    from_cardinality,
                    to_cardinality,
                    span: line.span.clone(),
                    context: line.context.clone(),
                    reversed_arrow,
                });
            }
        }
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::Object(ObjectDiagram {
            nodes: build.nodes,
            links,
            direction: direction.unwrap_or_default(),
            notes: build.notes,
        }),
    })
}
/// Model invariants for public or adapter-built models: every link names existing objects.
pub(crate) fn validate(diagram: &ObjectDiagram) -> Result<(), Diagnostic> {
    for link in &diagram.links {
        if link.from >= diagram.nodes.len() || link.to >= diagram.nodes.len() {
            let mut error = Diagnostic::new(
                DiagnosticCode::UnknownIdentifier,
                "object link endpoint does not name an object",
            )
            .at(link.span.clone());
            error.context = link.context.clone();
            return Err(error);
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn object_model_indexes_are_validated() {
        let span = crate::SourceDocument::new("unit", "x").span(0, 1);
        let link = |from, to| ObjectLink {
            from,
            to,
            kind: Kind::Directed,
            label: String::new(),
            from_cardinality: None,
            to_cardinality: None,
            span: span.clone(),
            context: vec![crate::DiagnosticContext {
                message: "included".into(),
                span: None,
            }],
            reversed_arrow: false,
        };
        let node = ObjectNode {
            alias: "A".into(),
            label: "A".into(),
            stereotype: None,
            fields: Vec::new(),
            kind: ObjectNodeKind::Object,
            entries: Vec::new(),
            span: span.clone(),
            context: Vec::new(),
        };
        let diagram = ObjectDiagram {
            nodes: vec![node],
            links: vec![link(0, 0), link(0, 4)],
            direction: Default::default(),
            notes: Vec::new(),
        };
        let err = validate(&diagram).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
        assert_eq!(err.context.len(), 1);
    }
}
