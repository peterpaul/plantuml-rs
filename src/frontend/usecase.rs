//! Flat use-case diagrams: actors, use cases and plain links.
use super::{
    blocks::{Block, SourceLine},
    graph_notes::{self, OpenNote, Started},
    presentation::decode,
    syntax::{self, ModelBudget},
};
use crate::{
    CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, GraphNote, UseCaseDiagram, UseCaseLink,
    UseCaseLinkKind as Link, UseCaseNode, UseCaseNodeKind as Kind,
};
use std::collections::BTreeMap;
/// Longest operators first at each position.
const ARROWS: [&str; 10] = [
    "<|--", "--|>", "<--", "-->", "<-", "->", "..>", "<..", "--", "..",
];
fn unsupported(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::UnsupportedFeature, message)
}
fn syntax_error(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::Syntax, message)
}
/// Split `(Name)rest`, decoding the name once with the shared label rules.
fn paren(text: &str) -> Result<(String, &str), Diagnostic> {
    let inner = text.strip_prefix('(').expect("caller checked parenthesis");
    let end = inner
        .find(')')
        .ok_or_else(|| syntax_error("unterminated (...) expression"))?;
    let raw = &inner[..end];
    if raw.trim_start().starts_with('*') {
        return Err(unsupported(
            "legacy activity (*) syntax is not supported; use start/stop activity syntax",
        ));
    }
    if raw.contains('(') {
        return Err(unsupported(
            "nested parentheses inside use-case names are not supported",
        ));
    }
    if raw.trim().is_empty() {
        return Err(syntax_error("use-case name must not be empty"));
    }
    Ok((decode(raw.trim()), inner[end + 1..].trim()))
}
enum End {
    Node(usize),
    Alias(String),
}
struct PendingLink {
    from: End,
    to: End,
    kind: Link,
    reverse: bool,
    label: String,
    line: SourceLine,
}
struct Builder {
    nodes: Vec<UseCaseNode>,
    /// Symbol key to node index and whether an explicit declaration has been seen.
    keys: BTreeMap<String, (usize, bool)>,
    links: Vec<PendingLink>,
    budget: ModelBudget,
    notes: Vec<GraphNote>,
    /// Block note whose literal body continues until `end note`.
    note: Option<OpenNote>,
}
impl Builder {
    fn node(
        &mut self,
        key: String,
        label: String,
        kind: Kind,
        explicit: bool,
        line: &SourceLine,
    ) -> Result<usize, Diagnostic> {
        match self.keys.get_mut(&key) {
            // Only an implicit use case may be upgraded, and only by a use-case declaration.
            Some((id, seen)) if explicit && (*seen || self.nodes[*id].kind != kind) => {
                Err(Diagnostic::new(
                    DiagnosticCode::DuplicateAlias,
                    format!("duplicate use-case diagram name {key}"),
                ))
            }
            Some((id, seen)) => {
                if explicit {
                    *seen = true;
                    self.nodes[*id].label = label;
                }
                Ok(*id)
            }
            None => {
                self.budget.charge()?;
                let id = self.nodes.len();
                self.nodes.push(UseCaseNode {
                    alias: key.clone(),
                    label,
                    kind,
                    span: line.span.clone(),
                    context: line.context.clone(),
                });
                self.keys.insert(key, (id, explicit));
                Ok(id)
            }
        }
    }
    /// `Id` or `"Name" as Id` after `usecase` or `actor`.
    fn declare(&mut self, rest: &str, kind: Kind, line: &SourceLine) -> Result<(), Diagnostic> {
        for token in syntax::tokens(rest)?.iter().filter(|t| !t.quoted) {
            let v = token.value.as_str();
            if v.starts_with("<<") || v.starts_with('#') || v.contains(['{', '}']) {
                return Err(unsupported(
                    "stereotypes, colors and bodies on use-case declarations are not implemented",
                ));
            }
        }
        let (alias, label) = syntax::display_declaration(rest)?;
        self.node(alias, label, kind, true, line).map(drop)
    }
    /// `(Name)` or `(Name) as Id`.
    fn declare_paren(&mut self, text: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        let (label, tail) = paren(text)?;
        let key = if tail.is_empty() {
            label.clone()
        } else {
            match tail.strip_prefix("as").map(str::trim) {
                Some(alias) if tail[2..].starts_with(char::is_whitespace) => {
                    if !syntax::identifier(alias) {
                        return Err(unsupported(
                            "use-case aliases must be identifiers, not parenthesized names",
                        ));
                    }
                    alias.to_owned()
                }
                _ if tail.contains(['-', '.', '<', '>', '#', '{']) => {
                    return Err(unsupported(format!(
                        "unsupported use-case link, stereotype or color near {tail:?}"
                    )));
                }
                _ => {
                    return Err(syntax_error(format!(
                        "expected end of statement or `as Alias`, found {tail:?}"
                    )));
                }
            }
        };
        self.node(key, label, Kind::UseCase, true, line).map(drop)
    }
    fn end(&mut self, text: &str, line: &SourceLine) -> Result<End, Diagnostic> {
        if text.starts_with('(') {
            let (label, tail) = paren(text)?;
            if !tail.is_empty() {
                return Err(unsupported(format!(
                    "unsupported use-case endpoint near {tail:?}"
                )));
            }
            let id = self.node(label.clone(), label, Kind::UseCase, false, line)?;
            return Ok(End::Node(id));
        }
        if text.contains(['(', ')']) {
            return Err(syntax_error(format!("unmatched parenthesis in {text:?}")));
        }
        if syntax::identifier(text) {
            return Ok(End::Alias(text.into()));
        }
        Err(unsupported(format!(
            "unsupported use-case endpoint or arrow near {text:?}"
        )))
    }
    fn statement(
        &mut self,
        text: &str,
        line: &SourceLine,
        title: &mut Option<String>,
    ) -> Result<(), Diagnostic> {
        if let Some(open) = self.note.as_mut() {
            if text == "end note" {
                let done = self.note.take().expect("open note").finish()?;
                self.notes.push(done);
            } else {
                open.push(text);
            }
            return Ok(());
        }
        if let Some(started) = graph_notes::start(
            text,
            line,
            |key| self.keys.get(key).map(|(id, _)| *id),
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
                return Err(syntax_error("duplicate title"));
            }
            *title = Some(label.into());
            return Ok(());
        }
        for (keyword, kind) in [("usecase", Kind::UseCase), ("actor", Kind::Actor)] {
            if let Some(rest) = text.strip_prefix(keyword)
                && rest.starts_with(char::is_whitespace)
            {
                return self.declare(rest, kind, line);
            }
        }
        // `:Name:` is a colon actor; its text is literal, like a parenthesized name.
        if text.len() >= 2 && text.starts_with(':') && text.ends_with(':') && !text.contains(';') {
            let name = decode(text[1..text.len() - 1].trim());
            if name.is_empty() {
                return Err(syntax_error("actor name must not be empty"));
            }
            return self
                .node(name.clone(), name, Kind::Actor, true, line)
                .map(drop);
        }
        let (head, label) = syntax::split_label_parens(text)?;
        // Unbalanced delimiters are malformed; balanced nesting is an excluded form.
        let (mut open, mut close, mut quote) = (0usize, 0usize, false);
        for c in head.chars() {
            match c {
                '"' => quote = !quote,
                '(' if !quote => open += 1,
                ')' if !quote => close += 1,
                _ => {}
            }
        }
        if open != close {
            return Err(syntax_error(format!("unmatched parenthesis in {text:?}")));
        }
        if let Some((left, arrow, right)) = syntax::paren_relation(head, &ARROWS)? {
            if left.is_empty() || right.is_empty() {
                return Err(syntax_error("use-case link needs two endpoints"));
            }
            // Validate both endpoint forms before creating implicit use cases.
            for side in [left, right] {
                if side.starts_with('(') {
                    paren(side)?;
                }
            }
            // Dotted undirected links are limited to plain endpoints; parenthesized ones stay excluded.
            if arrow == ".." && (left.starts_with('(') || right.starts_with('(')) {
                return Err(unsupported(
                    "dotted use-case links with parenthesized endpoints are not implemented",
                ));
            }
            let from = self.end(left, line)?;
            let to = self.end(right, line)?;
            let (kind, reverse) = match arrow {
                "--" => (Link::Association, false),
                ".." => (Link::DashedUndirected, false),
                "->" | "-->" => (Link::Directed, false),
                "<-" | "<--" => (Link::Directed, true),
                "..>" => (Link::Dependency, false),
                "<.." => (Link::Dependency, true),
                "--|>" => (Link::Generalization, false),
                _ => (Link::Generalization, true),
            };
            self.budget.charge()?;
            self.links.push(PendingLink {
                from,
                to,
                kind,
                reverse,
                label: label.into(),
                line: line.clone(),
            });
            return Ok(());
        }
        if head.starts_with('(') && head.len() == text.len() {
            return self.declare_paren(head, line);
        }
        Err(unsupported(format!(
            "unsupported use-case statement: {text}"
        )))
    }
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut build = Builder {
        nodes: Vec::new(),
        keys: BTreeMap::new(),
        links: Vec::new(),
        budget: ModelBudget::new(remaining),
        notes: Vec::new(),
        note: None,
    };
    let mut title = None;
    let mut direction = None;
    for line in &block.lines {
        if syntax::direction_statement(&mut direction, line.text.trim())
            .map_err(|e| line.error(e.code, e.message))?
        {
            continue;
        }
        build
            .statement(line.text.trim(), line, &mut title)
            .map_err(|e| line.error(e.code, e.message))?;
    }
    // Aliases may be declared after the links that use them.
    let mut links = Vec::with_capacity(build.links.len());
    for link in build.links {
        let resolve = |end: End| match end {
            End::Node(id) => Ok(id),
            End::Alias(alias) => build.keys.get(&alias).map(|(id, _)| *id).ok_or_else(|| {
                link.line.error(
                    DiagnosticCode::UnknownIdentifier,
                    format!("unknown use-case diagram name {alias}; declare it first"),
                )
            }),
        };
        let (a, b) = (resolve(link.from)?, resolve(link.to)?);
        let (from, to) = if link.reverse { (b, a) } else { (a, b) };
        links.push(UseCaseLink {
            from,
            to,
            kind: link.kind,
            label: link.label,
            span: link.line.span,
            context: link.line.context,
        });
    }
    if let Some(open) = build.note {
        return Err(open.unclosed());
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::UseCase(UseCaseDiagram {
            nodes: build.nodes,
            links,
            direction: direction.unwrap_or_default(),
            notes: build.notes,
        }),
    })
}
/// Model invariants: valid indexes, and generalization only between nodes of one kind.
pub(crate) fn validate(diagram: &UseCaseDiagram) -> Result<(), Diagnostic> {
    for link in &diagram.links {
        let fail = |code, message: &str| {
            let mut error = Diagnostic::new(code, message).at(link.span.clone());
            error.context = link.context.clone();
            error
        };
        let (Some(from), Some(to)) = (diagram.nodes.get(link.from), diagram.nodes.get(link.to))
        else {
            return Err(fail(
                DiagnosticCode::UnknownIdentifier,
                "use-case link endpoint does not name a node",
            ));
        };
        if link.kind == Link::Generalization && from.kind != to.kind {
            return Err(fail(
                DiagnosticCode::Syntax,
                "generalization must connect two actors or two use cases",
            ));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn usecase_model_indexes_and_kinds_are_validated() {
        let span = crate::SourceDocument::new("unit", "x").span(0, 1);
        let node = |kind| UseCaseNode {
            alias: "A".into(),
            label: "A".into(),
            kind,
            span: span.clone(),
            context: Vec::new(),
        };
        let link = |from, to, kind| UseCaseLink {
            from,
            to,
            kind,
            label: String::new(),
            span: span.clone(),
            context: vec![crate::DiagnosticContext {
                message: "included".into(),
                span: None,
            }],
        };
        let bad_index = UseCaseDiagram {
            nodes: vec![node(Kind::Actor)],
            links: vec![link(0, 3, Link::Directed)],
            direction: Default::default(),
            notes: Vec::new(),
        };
        let err = validate(&bad_index).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
        assert_eq!(err.context.len(), 1);
        let mixed = UseCaseDiagram {
            nodes: vec![node(Kind::Actor), node(Kind::UseCase)],
            links: vec![link(0, 1, Link::Generalization)],
            direction: Default::default(),
            notes: Vec::new(),
        };
        assert_eq!(validate(&mixed).unwrap_err().code, DiagnosticCode::Syntax);
    }
}
