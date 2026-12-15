//! Flat state diagrams: simple states, descriptions, `[*]` pseudostates and transitions.
use super::{
    blocks::{Block, SourceLine},
    graph_notes::{self, OpenNote, Started},
    syntax::{self, ModelBudget},
};
use crate::{
    CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, GraphNote, StateDescription,
    StateDiagram, StateNode, StateNodeKind, StateTransition,
};
use std::collections::BTreeMap;
const ARROWS: [&str; 2] = ["-->", "->"];
fn unsupported(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::UnsupportedFeature, message)
}
enum Endpoint<'a> {
    Pseudo,
    State(&'a str),
}
fn endpoint(text: &str) -> Result<Endpoint<'_>, Diagnostic> {
    if text == "[*]" {
        Ok(Endpoint::Pseudo)
    } else if text.ends_with("[H]") || text.ends_with("[H*]") {
        Err(unsupported("history pseudostates are not implemented"))
    } else if syntax::identifier(text) {
        Ok(Endpoint::State(text))
    } else {
        Err(unsupported(format!(
            "unsupported state transition endpoint or arrow near {text:?}; use Id --> Id"
        )))
    }
}
struct Builder {
    nodes: Vec<StateNode>,
    transitions: Vec<StateTransition>,
    /// Alias to node index and whether an explicit declaration has been seen.
    aliases: BTreeMap<String, (usize, bool)>,
    initial: Option<usize>,
    terminal: Option<usize>,
    budget: ModelBudget,
    notes: Vec<GraphNote>,
    /// Block note whose literal body continues until `end note`.
    note: Option<OpenNote>,
}
impl Builder {
    fn insert(
        &mut self,
        alias: Option<String>,
        kind: StateNodeKind,
        line: &SourceLine,
    ) -> Result<usize, Diagnostic> {
        self.budget.charge()?;
        self.nodes.push(StateNode {
            alias,
            kind,
            span: line.span.clone(),
            context: line.context.clone(),
        });
        Ok(self.nodes.len() - 1)
    }
    fn state(&mut self, alias: &str, line: &SourceLine) -> Result<usize, Diagnostic> {
        if let Some((id, _)) = self.aliases.get(alias) {
            return Ok(*id);
        }
        let kind = StateNodeKind::Simple {
            label: alias.into(),
            descriptions: Vec::new(),
        };
        let id = self.insert(Some(alias.into()), kind, line)?;
        self.aliases.insert(alias.into(), (id, false));
        Ok(id)
    }
    fn pseudo(&mut self, initial: bool, line: &SourceLine) -> Result<usize, Diagnostic> {
        if let Some(id) = if initial { self.initial } else { self.terminal } {
            return Ok(id);
        }
        let kind = if initial {
            StateNodeKind::Initial
        } else {
            StateNodeKind::Final
        };
        let id = self.insert(None, kind, line)?;
        *if initial {
            &mut self.initial
        } else {
            &mut self.terminal
        } = Some(id);
        Ok(id)
    }
    fn endpoint(
        &mut self,
        end: Endpoint<'_>,
        source: bool,
        line: &SourceLine,
    ) -> Result<usize, Diagnostic> {
        match end {
            Endpoint::Pseudo => self.pseudo(source, line),
            Endpoint::State(alias) => self.state(alias, line),
        }
    }
    fn declare(&mut self, rest: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        let (rest, stereotype) = syntax::stereotype(rest.trim())?;
        let pseudo = match stereotype.as_deref() {
            None => None,
            Some("choice") => Some(StateNodeKind::Choice),
            Some("fork") => Some(StateNodeKind::Fork),
            Some("join") => Some(StateNodeKind::Join),
            Some("end") => Some(StateNodeKind::End),
            Some(other) => {
                return Err(unsupported(format!(
                    "state stereotype <<{other}>> is not implemented; choice, fork, join and end are supported"
                )));
            }
        };
        for token in syntax::tokens(rest)?.iter().filter(|t| !t.quoted) {
            let v = token.value.as_str();
            if v.contains(['{', '}']) {
                return Err(unsupported(
                    "composite states and regions are not implemented",
                ));
            }
            if v.starts_with("<<") {
                return Err(unsupported(
                    "state stereotypes such as choice, fork, join, entry and exit are not implemented",
                ));
            }
            if v.starts_with('#') {
                return Err(unsupported("per-state colors are not implemented"));
            }
            if v.contains(':') {
                return Err(unsupported(
                    "inline state descriptions are not implemented; use Id : description",
                ));
            }
        }
        let (alias, label) = syntax::display_declaration(rest)?;
        if let Some(kind) = pseudo {
            if label != alias {
                return Err(unsupported(
                    "pseudostates take an identifier alias only; use state Id <<kind>>",
                ));
            }
            return self.declare_pseudo(alias, kind, line);
        }
        match self.aliases.get_mut(&alias) {
            Some((_, true)) => Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate state {alias}"),
            )),
            Some((id, explicit)) => {
                *explicit = true;
                if let StateNodeKind::Simple { label: old, .. } = &mut self.nodes[*id].kind {
                    *old = label;
                }
                Ok(())
            }
            None => {
                let kind = StateNodeKind::Simple {
                    label,
                    descriptions: Vec::new(),
                };
                let id = self.insert(Some(alias.clone()), kind, line)?;
                self.aliases.insert(alias, (id, true));
                Ok(())
            }
        }
    }
    /// Declares a `<<choice>>`, `<<fork>>`, `<<join>>` or `<<end>>` state. An implicit simple
    /// state that transitions already reference is converted in place, so no node is added.
    fn declare_pseudo(
        &mut self,
        alias: String,
        kind: StateNodeKind,
        line: &SourceLine,
    ) -> Result<(), Diagnostic> {
        match self.aliases.get(&alias).copied() {
            None => {
                let id = self.insert(Some(alias.clone()), kind, line)?;
                self.aliases.insert(alias, (id, true));
            }
            Some((id, false)) => {
                let StateNodeKind::Simple { descriptions, .. } = &self.nodes[id].kind else {
                    return Err(Diagnostic::new(
                        DiagnosticCode::DuplicateAlias,
                        format!("duplicate state {alias}"),
                    ));
                };
                if !descriptions.is_empty() {
                    return Err(unsupported(
                        "descriptions on pseudostates are not supported",
                    ));
                }
                self.nodes[id].kind = kind;
                self.aliases.insert(alias, (id, true));
            }
            Some((_, true)) => {
                return Err(Diagnostic::new(
                    DiagnosticCode::DuplicateAlias,
                    format!("duplicate state {alias}"),
                ));
            }
        }
        Ok(())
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
            |alias| self.aliases.get(alias).map(|(id, _)| *id),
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
        if let Some(rest) = text.strip_prefix("state")
            && rest.starts_with(char::is_whitespace)
        {
            return self.declare(rest, line);
        }
        let (head, label) = syntax::split_label_scoped(text)?;
        if let Some((left, _, right)) = syntax::scoped_relation(head, &ARROWS)? {
            let (from, to) = (endpoint(left)?, endpoint(right)?);
            if matches!((&from, &to), (Endpoint::Pseudo, Endpoint::Pseudo)) {
                return Err(unsupported(
                    "a transition from [*] directly to [*] is not supported",
                ));
            }
            let from = self.endpoint(from, true, line)?;
            let to = self.endpoint(to, false, line)?;
            self.budget.charge()?;
            self.transitions.push(StateTransition {
                from,
                to,
                label: label.into(),
                span: line.span.clone(),
                context: line.context.clone(),
            });
            return Ok(());
        }
        if head.len() < text.len() {
            let alias = head.trim();
            if alias.starts_with('[') {
                return Err(Diagnostic::new(
                    DiagnosticCode::Syntax,
                    "descriptions require a simple-state identifier",
                ));
            }
            if !syntax::identifier(alias) {
                return Err(unsupported(format!("unsupported state statement: {text}")));
            }
            let id = self.state(alias, line)?;
            self.budget.charge()?;
            let StateNodeKind::Simple { descriptions, .. } = &mut self.nodes[id].kind else {
                return Err(unsupported(
                    "descriptions on pseudostates are not supported",
                ));
            };
            descriptions.push(StateDescription {
                text: label.into(),
                span: line.span.clone(),
                context: line.context.clone(),
            });
            return Ok(());
        }
        Err(unsupported(format!("unsupported state statement: {text}")))
    }
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut build = Builder {
        nodes: Vec::new(),
        transitions: Vec::new(),
        aliases: BTreeMap::new(),
        initial: None,
        terminal: None,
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
    if let Some(open) = build.note {
        return Err(open.unclosed());
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::State(StateDiagram {
            nodes: build.nodes,
            transitions: build.transitions,
            direction: direction.unwrap_or_default(),
            notes: build.notes,
        }),
    })
}
/// Model invariants for public or adapter-built models: valid indexes and pseudostate roles.
pub(crate) fn validate(diagram: &StateDiagram) -> Result<(), Diagnostic> {
    let at = |code, message: &str, span: &crate::SourceSpan, context: &[_]| {
        let mut error = Diagnostic::new(code, message).at(span.clone());
        error.context = context.to_vec();
        error
    };
    let pseudo = |initial: bool| {
        diagram
            .nodes
            .iter()
            .filter(|n| {
                matches!(
                    (&n.kind, initial),
                    (StateNodeKind::Initial, true) | (StateNodeKind::Final, false)
                )
            })
            .nth(1)
    };
    if let Some(node) = pseudo(true).or_else(|| pseudo(false)) {
        return Err(at(
            DiagnosticCode::Syntax,
            "a state block has at most one initial and one final pseudostate",
            &node.span,
            &node.context,
        ));
    }
    for t in &diagram.transitions {
        let (Some(from), Some(to)) = (diagram.nodes.get(t.from), diagram.nodes.get(t.to)) else {
            return Err(at(
                DiagnosticCode::UnknownIdentifier,
                "state transition endpoint does not name a state",
                &t.span,
                &t.context,
            ));
        };
        if matches!(from.kind, StateNodeKind::Final | StateNodeKind::End)
            || matches!(to.kind, StateNodeKind::Initial)
        {
            return Err(at(
                DiagnosticCode::Syntax,
                "initial pseudostates only start, and final and end pseudostates only end, transitions",
                &t.span,
                &t.context,
            ));
        }
        if matches!(from.kind, StateNodeKind::Initial) && matches!(to.kind, StateNodeKind::Final) {
            return Err(at(
                DiagnosticCode::UnsupportedFeature,
                "a transition from [*] directly to [*] is not supported",
                &t.span,
                &t.context,
            ));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn span() -> crate::SourceSpan {
        crate::SourceDocument::new("unit", "x").span(0, 1)
    }
    fn node(kind: StateNodeKind) -> StateNode {
        StateNode {
            alias: None,
            kind,
            span: span(),
            context: Vec::new(),
        }
    }
    fn transition(from: usize, to: usize) -> StateTransition {
        StateTransition {
            from,
            to,
            label: String::new(),
            span: span(),
            context: vec![crate::DiagnosticContext {
                message: "included".into(),
                span: None,
            }],
        }
    }
    fn simple() -> StateNode {
        node(StateNodeKind::Simple {
            label: "A".into(),
            descriptions: Vec::new(),
        })
    }
    #[test]
    fn state_model_indexes_are_validated() {
        let diagram = StateDiagram {
            nodes: vec![simple()],
            transitions: vec![transition(0, 0), transition(0, 7)],
            direction: Default::default(),
            notes: Vec::new(),
        };
        let err = validate(&diagram).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
        assert_eq!(err.context.len(), 1);
        let reversed = StateDiagram {
            nodes: vec![simple(), node(StateNodeKind::Final)],
            transitions: vec![transition(1, 0)],
            direction: Default::default(),
            notes: Vec::new(),
        };
        assert_eq!(
            validate(&reversed).unwrap_err().code,
            DiagnosticCode::Syntax
        );
        let doubled = StateDiagram {
            nodes: vec![node(StateNodeKind::Initial), node(StateNodeKind::Initial)],
            transitions: Vec::new(),
            direction: Default::default(),
            notes: Vec::new(),
        };
        assert!(validate(&doubled).is_err());
        let direct = StateDiagram {
            nodes: vec![node(StateNodeKind::Initial), node(StateNodeKind::Final)],
            transitions: vec![transition(0, 1)],
            direction: Default::default(),
            notes: Vec::new(),
        };
        assert_eq!(
            validate(&direct).unwrap_err().code,
            DiagnosticCode::UnsupportedFeature
        );
    }
}
