//! Flat component diagrams: declared or bracket components and directed/undirected links.
use super::{
    blocks::{Block, SourceLine},
    graph_notes::{self, OpenNote, Started},
    presentation::decode,
    syntax::{self, ModelBudget},
};
use crate::{
    CompiledDiagram, ComponentDiagram, ComponentLink, ComponentLinkKind, ComponentNode,
    ComponentNodeKind, ComponentPackage, Diagnostic, DiagnosticCode, Diagram, GraphDirection,
    GraphNote,
};
use std::collections::BTreeMap;
fn unsupported(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::UnsupportedFeature, message)
}
fn syntax_error(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::Syntax, message)
}
/// Split `[label]rest`, decoding the label once with the shared label rules.
fn bracket(text: &str) -> Result<(String, &str), Diagnostic> {
    let inner = text.strip_prefix('[').expect("caller checked bracket");
    let end = inner
        .find(']')
        .ok_or_else(|| syntax_error("unterminated bracket expression"))?;
    let raw = &inner[..end];
    // An odd run of trailing backslashes escapes the closing bracket.
    let trailing = raw.chars().rev().take_while(|c| *c == '\\').count();
    if raw.contains('[') || trailing % 2 == 1 {
        return Err(unsupported(
            "literal or escaped brackets inside component labels are not supported",
        ));
    }
    if raw.trim().is_empty() {
        return Err(syntax_error("component bracket label must not be empty"));
    }
    Ok((decode(raw.trim()), inner[end + 1..].trim()))
}
/// A link endpoint before alias resolution.
enum End {
    Node(usize),
    Alias(String),
}
struct PendingLink {
    from: End,
    to: End,
    kind: ComponentLinkKind,
    reverse: bool,
    label: String,
    line: SourceLine,
}
struct Builder {
    nodes: Vec<ComponentNode>,
    /// Symbol key to node index and whether an explicit declaration has been seen.
    keys: BTreeMap<String, (usize, bool)>,
    links: Vec<PendingLink>,
    budget: ModelBudget,
    notes: Vec<GraphNote>,
    /// Block note whose literal body continues until `end note`.
    note: Option<OpenNote>,
    packages: Vec<ComponentPackage>,
    /// Package alias to index; aliases are unique across packages.
    package_keys: BTreeMap<String, usize>,
    /// Open package from a `package Name {` block; packages do not nest.
    package: Option<usize>,
    /// Line that opened the open package, for the unclosed-block diagnostic.
    package_origin: Option<SourceLine>,
}
impl Builder {
    fn node(
        &mut self,
        key: String,
        label: String,
        explicit: bool,
        kind: ComponentNodeKind,
        line: &SourceLine,
    ) -> Result<usize, Diagnostic> {
        match self.keys.get_mut(&key) {
            Some((_, true)) if explicit => Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate component {key}"),
            )),
            Some((id, seen)) => {
                if explicit {
                    *seen = true;
                    self.nodes[*id].label = label;
                    self.nodes[*id].kind = kind;
                    self.nodes[*id].package = self.package;
                }
                Ok(*id)
            }
            None => {
                self.budget.charge()?;
                let id = self.nodes.len();
                self.nodes.push(ComponentNode {
                    alias: key.clone(),
                    label,
                    stereotype: None,
                    kind,
                    package: self.package,
                    span: line.span.clone(),
                    context: line.context.clone(),
                });
                self.keys.insert(key, (id, explicit));
                Ok(id)
            }
        }
    }
    /// `[Label]`, `[Label] as Id`, `Id` or `"Label" as Id` after `component`.
    fn declare(&mut self, rest: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        self.declare_as(rest, line, ComponentNodeKind::Component)
    }

    /// Declaration body shared by `component`, `interface` and `()` lollipops. Interfaces
    /// take only the `Id` and `"Label" as Id` forms.
    fn declare_as(
        &mut self,
        rest: &str,
        line: &SourceLine,
        kind: ComponentNodeKind,
    ) -> Result<(), Diagnostic> {
        let (rest, stereotype) = syntax::stereotype(rest.trim())?;
        if kind == ComponentNodeKind::Interface && stereotype.is_some() {
            return Err(unsupported("stereotypes on interfaces are not implemented"));
        }
        if rest.starts_with('[') {
            let (label, tail) = bracket(rest)?;
            let key = if tail.is_empty() {
                label.clone()
            } else {
                self.alias_suffix(tail)?
            };
            let id = self.node(key, label, true, kind, line)?;
            self.nodes[id].stereotype = stereotype;
            return Ok(());
        }
        for token in syntax::tokens(rest)?.iter().filter(|t| !t.quoted) {
            let v = token.value.as_str();
            if v.contains(['{', '}']) {
                return Err(unsupported("nested components are not implemented"));
            }
            if v.starts_with("<<") {
                return Err(unsupported("stereotype must follow the component name"));
            }
            if v.starts_with('#') {
                return Err(unsupported("per-component colors are not implemented"));
            }
        }
        let (alias, label) = syntax::display_declaration(rest)?;
        let id = self.node(alias, label, true, kind, line)?;
        self.nodes[id].stereotype = stereotype;
        Ok(())
    }
    /// `package Name {` or `package "Name" as Id {`; the block closes with `}`.
    fn open_package(&mut self, rest: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        if self.package.is_some() {
            return Err(unsupported("nested component packages are not supported"));
        }
        let (alias, label) = syntax::declaration(rest.trim())?;
        if self.package_keys.contains_key(&alias) {
            return Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate package {alias}"),
            ));
        }
        self.budget.charge()?;
        let id = self.packages.len();
        self.package_keys.insert(alias.clone(), id);
        self.packages.push(ComponentPackage {
            alias,
            label,
            span: line.span.clone(),
            context: line.context.clone(),
        });
        self.package = Some(id);
        self.package_origin = Some(line.clone());
        Ok(())
    }
    fn alias_suffix(&self, tail: &str) -> Result<String, Diagnostic> {
        match tail.strip_prefix("as").map(str::trim) {
            Some(alias) if tail[2..].starts_with(char::is_whitespace) => {
                if syntax::identifier(alias) {
                    Ok(alias.into())
                } else {
                    Err(syntax_error("component alias must be an identifier"))
                }
            }
            _ if tail.contains(['-', '.', '<', '>', '(', ')']) => Err(unsupported(format!(
                "unsupported component arrow or notation: {tail}"
            ))),
            _ => Err(syntax_error(format!(
                "expected end of statement or `as Alias`, found {tail:?}"
            ))),
        }
    }
    fn end(&mut self, text: &str, line: &SourceLine) -> Result<End, Diagnostic> {
        if text.starts_with('[') {
            let (label, tail) = bracket(text)?;
            if !tail.is_empty() {
                return Err(unsupported(format!(
                    "unsupported component endpoint near {tail:?}"
                )));
            }
            return Ok(End::Node(self.node(
                label.clone(),
                label,
                false,
                ComponentNodeKind::Component,
                line,
            )?));
        }
        if syntax::identifier(text) {
            return Ok(End::Alias(text.into()));
        }
        if text.starts_with('"') {
            syntax::tokens(text)?;
            return Err(unsupported(
                "quoted link endpoints are not supported; declare an alias or use [Name]",
            ));
        }
        Err(unsupported(format!(
            "unsupported component endpoint or arrow near {text:?}"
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
        if text == "}" && self.package.is_some() {
            self.package = None;
            self.package_origin = None;
            return Ok(());
        }
        if let Some(started) = graph_notes::start(
            text,
            line,
            |key| self.keys.get(key).map(|(id, _)| *id),
            &mut self.budget,
        )? {
            if self.package.is_some() {
                return Err(unsupported("notes inside packages are not supported"));
            }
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
        if let Some(rest) = text.strip_prefix("package ")
            && let Some(rest) = rest.strip_suffix('{')
        {
            return self.open_package(rest, line);
        }
        if let Some(rest) = text.strip_prefix("interface")
            && rest.starts_with(char::is_whitespace)
        {
            let rest = rest.trim_start();
            if rest.starts_with('[') || rest.starts_with('(') {
                return Err(unsupported(
                    "interface declarations take an Id or \"Name\" as Id",
                ));
            }
            return self.declare_as(rest, line, ComponentNodeKind::Interface);
        }
        // `() Id` and `() "Name" as Id` are lollipop interfaces; `()` inside a link is not.
        if let Some(rest) = text.strip_prefix("()")
            && (rest.is_empty() || rest.starts_with(char::is_whitespace))
        {
            if rest.trim().is_empty() {
                return Err(syntax_error("lollipop interface needs a name"));
            }
            return self.declare_as(rest, line, ComponentNodeKind::Interface);
        }
        if let Some(rest) = text.strip_prefix("component")
            && rest.starts_with(char::is_whitespace)
        {
            return self.declare(rest, line);
        }
        let (head, label) = syntax::split_label_scoped(text)?;
        if let Some((left, arrow, right)) = syntax::component_relation(head)? {
            // `--o`/`..o` are upstream decorations, not links to an `o...` component.
            let after = arrow.as_ptr() as usize - head.as_ptr() as usize + arrow.len();
            if matches!(arrow, "-" | "--" | "..") && head[after..].starts_with('o') {
                return Err(unsupported(
                    "decorated component links such as --o are not implemented",
                ));
            }
            if left.is_empty() || right.is_empty() {
                return Err(syntax_error("component link needs two endpoints"));
            }
            // Validate both endpoint forms before creating implicit components.
            for side in [left, right] {
                if side.starts_with('[') {
                    bracket(side)?;
                }
            }
            let from = self.end(left, line)?;
            let to = self.end(right, line)?;
            let (kind, reverse) = match syntax::double_dash(arrow) {
                "-->" => (ComponentLinkKind::Directed, false),
                "<--" => (ComponentLinkKind::Directed, true),
                "..>" => (ComponentLinkKind::Dependency, false),
                "<.." => (ComponentLinkKind::Dependency, true),
                "--" => (ComponentLinkKind::Undirected, false),
                _ => (ComponentLinkKind::DashedUndirected, false),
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
        if head.starts_with('[') && head.len() == text.len() {
            return self.declare(head, line);
        }
        Err(unsupported(format!(
            "unsupported component statement: {text}"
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
        packages: Vec::new(),
        package_keys: BTreeMap::new(),
        package: None,
        package_origin: None,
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
                    format!("unknown component {alias}; declare it or use [{alias}]"),
                )
            }),
        };
        let (a, b) = (resolve(link.from)?, resolve(link.to)?);
        let (from, to) = if link.reverse { (b, a) } else { (a, b) };
        links.push(ComponentLink {
            from,
            to,
            kind: link.kind,
            label: link.label,
            reversed_arrow: link.reverse,
            span: link.line.span,
            context: link.line.context,
        });
    }
    if let Some(open) = build.note {
        return Err(open.unclosed());
    }
    if let Some(origin) = build.package_origin.take() {
        return Err(origin.error(DiagnosticCode::Syntax, "unclosed package"));
    }
    if !build.packages.is_empty() && direction == Some(GraphDirection::LeftToRight) {
        return Err(unsupported(
            "left to right direction is unsupported with packages",
        ));
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::Component(ComponentDiagram {
            nodes: build.nodes,
            links,
            direction: direction.unwrap_or_default(),
            notes: build.notes,
            packages: build.packages,
        }),
    })
}
/// Model invariants for public or adapter-built models: every link names existing nodes.
pub(crate) fn validate(diagram: &ComponentDiagram) -> Result<(), Diagnostic> {
    for link in &diagram.links {
        if link.from >= diagram.nodes.len() || link.to >= diagram.nodes.len() {
            let mut error = Diagnostic::new(
                DiagnosticCode::UnknownIdentifier,
                "component link endpoint does not name a component",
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
    fn component_model_indexes_are_validated() {
        let span = crate::SourceDocument::new("unit", "x").span(0, 1);
        let node = ComponentNode {
            alias: "A".into(),
            label: "A".into(),
            stereotype: None,
            kind: ComponentNodeKind::Component,
            package: None,
            span: span.clone(),
            context: Vec::new(),
        };
        let link = |from, to| ComponentLink {
            from,
            to,
            kind: ComponentLinkKind::Directed,
            label: String::new(),
            reversed_arrow: false,
            span: span.clone(),
            context: vec![crate::DiagnosticContext {
                message: "included".into(),
                span: None,
            }],
        };
        let diagram = ComponentDiagram {
            nodes: vec![node],
            links: vec![link(0, 0), link(3, 0)],
            direction: Default::default(),
            notes: Vec::new(),
            packages: Vec::new(),
        };
        let err = validate(&diagram).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
        assert_eq!(err.context.len(), 1);
        assert!(
            validate(&ComponentDiagram {
                nodes: Vec::new(),
                links: vec![link(0, 1)],
                direction: Default::default(),
                notes: Vec::new(),
                packages: Vec::new(),
            })
            .is_err()
        );
    }
}
