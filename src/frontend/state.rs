//! Flat state diagrams: simple states, descriptions, `[*]` pseudostates and transitions.
use super::{
    blocks::{Block, SourceLine},
    graph_notes::{self, OpenNote, Started},
    syntax::{self, ModelBudget},
};
use crate::{
    CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, GraphDirection, GraphNote, StateArrow,
    StateComposite, StateDescription, StateDiagram, StateNode, StateNodeKind, StateTransition,
};
use std::collections::{BTreeMap, BTreeSet};
const ARROWS: [&str; 2] = ["-->", "->"];
/// Maximum nesting of composite states; deeper braces are `ResourceLimit`.
const MAX_COMPOSITE_DEPTH: usize = 16;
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
    /// `[*]` initial (`true`) and final (`false`) nodes per scope: `None` is block level.
    pseudos: BTreeMap<(Option<usize>, bool), usize>,
    budget: ModelBudget,
    notes: Vec<GraphNote>,
    /// Block note whose literal body continues until `end note`.
    note: Option<OpenNote>,
    composites: Vec<StateComposite>,
    composite_aliases: BTreeSet<String>,
    /// Open composites, outermost first, with the error reported if the block ends before
    /// their `}`.
    open: Vec<(usize, Diagnostic)>,
    /// Next [`StateNode::declaration`] sequence number to hand out.
    next_declaration: usize,
}
impl Builder {
    /// The innermost composite whose braces are open, if any.
    fn current(&self) -> Option<usize> {
        self.open.last().map(|(index, _)| *index)
    }
    /// True when `outer` is a proper ancestor of `inner`. Walks parents iteratively.
    fn encloses(&self, outer: usize, mut inner: usize) -> bool {
        while let Some(parent) = self.composites[inner].parent {
            if parent == outer {
                return true;
            }
            inner = parent;
        }
        false
    }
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
            composite: self.current(),
            declaration: None,
            span: line.span.clone(),
            context: line.context.clone(),
        });
        Ok(self.nodes.len() - 1)
    }
    /// Records that a reference to an existing node occurs inside the open composite. A
    /// state declared at block level stays outside: probed (`state A / state L {
    /// A --> B }`), the jar keeps A outside the cluster and only first-mentions B
    /// inside it. A state inside a nested composite may be referenced by an enclosing body.
    fn adopt(&mut self, id: usize) -> Result<(), Diagnostic> {
        let Some(open) = self.current() else {
            return Ok(());
        };
        if !matches!(self.nodes[id].kind, StateNodeKind::Simple { .. }) {
            return Err(unsupported(
                "pseudostates inside a composite state are not implemented",
            ));
        }
        match self.nodes[id].composite {
            None => Ok(()),
            Some(other) if other == open || self.encloses(open, other) => Ok(()),
            Some(_) => Err(unsupported(
                "a state cannot be shared between composite states",
            )),
        }
    }
    /// Marks `id` explicit with the next declaration sequence number, unless it
    /// already has one: the jar's first pass follows declaration-statement
    /// order, so the first explicit statement wins.
    fn mark_explicit(&mut self, id: usize) {
        if self.nodes[id].declaration.is_none() {
            self.nodes[id].declaration = Some(self.next_declaration);
            self.next_declaration += 1;
        }
    }
    fn state(&mut self, alias: &str, line: &SourceLine) -> Result<usize, Diagnostic> {
        if self.composite_aliases.contains(alias) {
            return Err(unsupported(
                "transitions to composite states are not implemented; use one of its states",
            ));
        }
        if let Some((id, _)) = self.aliases.get(alias) {
            let id = *id;
            self.adopt(id)?;
            return Ok(id);
        }
        let kind = StateNodeKind::Simple {
            label: alias.into(),
            descriptions: Vec::new(),
        };
        let id = self.insert(Some(alias.into()), kind, line)?;
        self.aliases.insert(alias.into(), (id, false));
        Ok(id)
    }
    /// The `[*]` node of the current scope; each composite has its own initial and final.
    fn pseudo(&mut self, initial: bool, line: &SourceLine) -> Result<usize, Diagnostic> {
        let scope = self.current();
        if let Some(id) = self.pseudos.get(&(scope, initial)) {
            return Ok(*id);
        }
        let kind = if initial {
            StateNodeKind::Initial
        } else {
            StateNodeKind::Final
        };
        let id = self.insert(None, kind, line)?;
        self.pseudos.insert((scope, initial), id);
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
    /// Opens `state Id {` (the head is the text before the brace). The body holds simple
    /// states, transitions, nested composites and the scope's own `[*]` nodes.
    fn open_composite(&mut self, head: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        if self.open.len() >= MAX_COMPOSITE_DEPTH {
            return Err(Diagnostic::new(
                DiagnosticCode::ResourceLimit,
                format!("state composites nest deeper than {MAX_COMPOSITE_DEPTH} levels"),
            ));
        }
        let (head, stereotype) = syntax::stereotype(head.trim())?;
        if stereotype.is_some() {
            return Err(unsupported(
                "stereotypes on composite states are not implemented",
            ));
        }
        for token in syntax::tokens(head)?.iter().filter(|t| !t.quoted) {
            let v = token.value.as_str();
            if v.contains(['{', '}', ':']) || v.starts_with(['#', '<']) {
                return Err(unsupported(
                    "composite states take only an identifier or a display name",
                ));
            }
        }
        let (alias, label) = syntax::display_declaration(head)?;
        if self.aliases.contains_key(&alias) || self.composite_aliases.contains(&alias) {
            return Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate state {alias}"),
            ));
        }
        self.budget.charge()?;
        let index = self.composites.len();
        self.composites.push(StateComposite {
            alias: alias.clone(),
            label,
            parent: self.current(),
            span: line.span.clone(),
            context: line.context.clone(),
        });
        self.composite_aliases.insert(alias.clone());
        let unclosed = line.error(
            DiagnosticCode::Syntax,
            format!("state composite {alias} is not closed; add }}"),
        );
        self.open.push((index, unclosed));
        Ok(())
    }
    fn declare(&mut self, rest: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        let rest = rest.trim();
        if let Some(head) = rest.strip_suffix('{') {
            return self.open_composite(head, line);
        }
        let (rest, stereotype) = syntax::stereotype(rest)?;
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
        if self.composite_aliases.contains(&alias) {
            return Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate state {alias}"),
            ));
        }
        if let Some((id, _)) = self.aliases.get(&alias).copied() {
            self.adopt(id)?;
        }
        if let Some(kind) = pseudo {
            if self.current().is_some() {
                return Err(unsupported(
                    "pseudostates inside a composite state are not implemented",
                ));
            }
            if label != alias {
                return Err(unsupported(
                    "pseudostates take an identifier alias only; use state Id <<kind>>",
                ));
            }
            return self.declare_pseudo(alias, kind, line);
        }
        match self.aliases.get(&alias).copied() {
            Some((_, true)) => Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate state {alias}"),
            )),
            Some((id, false)) => {
                if let StateNodeKind::Simple { label: old, .. } = &mut self.nodes[id].kind {
                    *old = label;
                }
                self.mark_explicit(id);
                self.aliases.insert(alias, (id, true));
                Ok(())
            }
            None => {
                let kind = StateNodeKind::Simple {
                    label,
                    descriptions: Vec::new(),
                };
                let id = self.insert(Some(alias.clone()), kind, line)?;
                self.mark_explicit(id);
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
                self.mark_explicit(id);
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
                self.mark_explicit(id);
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
        if text == "}" {
            return match self.open.pop() {
                Some(_) => Ok(()),
                None => Err(Diagnostic::new(
                    DiagnosticCode::Syntax,
                    "} without an open state composite",
                )),
            };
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
        if let Some((left, arrow, right)) = syntax::scoped_relation(head, &ARROWS)? {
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
                arrow: if arrow == "-->" {
                    StateArrow::Standard
                } else {
                    StateArrow::Direct
                },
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
            // A description makes a transition-only node explicit, in
            // declaration-statement order (probed: p-order2/p-order5).
            self.mark_explicit(id);
            return match &mut self.nodes[id].kind {
                StateNodeKind::Simple { descriptions, .. } => {
                    descriptions.push(StateDescription {
                        text: label.into(),
                        span: line.span.clone(),
                        context: line.context.clone(),
                    });
                    Ok(())
                }
                _ => Err(unsupported(
                    "descriptions on pseudostates are not supported",
                )),
            };
        }
        Err(unsupported(format!("unsupported state statement: {text}")))
    }
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut build = Builder {
        nodes: Vec::new(),
        transitions: Vec::new(),
        aliases: BTreeMap::new(),
        pseudos: BTreeMap::new(),
        budget: ModelBudget::new(remaining),
        notes: Vec::new(),
        note: None,
        composites: Vec::new(),
        composite_aliases: BTreeSet::new(),
        open: Vec::new(),
        next_declaration: 0,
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
    if let Some((_, unclosed)) = build.open.pop() {
        return Err(unclosed);
    }
    let direction = direction.unwrap_or_default();
    if !build.composites.is_empty() && direction != GraphDirection::TopToBottom {
        return Err(unsupported(
            "left to right direction with composite states is not implemented",
        ));
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::State(StateDiagram {
            nodes: build.nodes,
            transitions: build.transitions,
            direction,
            notes: build.notes,
            composites: build.composites,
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
    // Each scope (block level or one composite) has at most one initial and one final node.
    let mut scoped = BTreeSet::new();
    for node in &diagram.nodes {
        if let Some(index) = node.composite
            && index >= diagram.composites.len()
        {
            return Err(at(
                DiagnosticCode::UnknownIdentifier,
                "state composite index does not name a composite state",
                &node.span,
                &node.context,
            ));
        }
        let initial = match node.kind {
            StateNodeKind::Initial => true,
            StateNodeKind::Final => false,
            StateNodeKind::Simple { .. } => continue,
            _ if node.composite.is_some() => {
                return Err(at(
                    DiagnosticCode::UnsupportedFeature,
                    "choice, fork, join and end states inside a composite state are not implemented",
                    &node.span,
                    &node.context,
                ));
            }
            _ => continue,
        };
        if !scoped.insert((node.composite, initial)) {
            return Err(at(
                DiagnosticCode::Syntax,
                "a state block or composite state has at most one initial and one final pseudostate",
                &node.span,
                &node.context,
            ));
        }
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
            composite: None,
            declaration: None,
            span: span(),
            context: Vec::new(),
        }
    }
    fn transition(from: usize, to: usize) -> StateTransition {
        StateTransition {
            from,
            to,
            arrow: StateArrow::Standard,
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
            composites: Vec::new(),
        };
        let err = validate(&diagram).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::UnknownIdentifier);
        assert_eq!(err.context.len(), 1);
        let reversed = StateDiagram {
            nodes: vec![simple(), node(StateNodeKind::Final)],
            transitions: vec![transition(1, 0)],
            direction: Default::default(),
            notes: Vec::new(),
            composites: Vec::new(),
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
            composites: Vec::new(),
        };
        assert!(validate(&doubled).is_err());
        let direct = StateDiagram {
            nodes: vec![node(StateNodeKind::Initial), node(StateNodeKind::Final)],
            transitions: vec![transition(0, 1)],
            direction: Default::default(),
            notes: Vec::new(),
            composites: Vec::new(),
        };
        assert_eq!(
            validate(&direct).unwrap_err().code,
            DiagnosticCode::UnsupportedFeature
        );
    }
    #[test]
    fn second_initial_in_composite_is_syntax() {
        let scoped = |initial: bool, composite: Option<usize>| {
            let mut n = node(if initial {
                StateNodeKind::Initial
            } else {
                StateNodeKind::Final
            });
            n.composite = composite;
            n
        };
        let composite = |parent| StateComposite {
            alias: "X".into(),
            label: "X".into(),
            span: span(),
            context: Vec::new(),
            parent,
        };
        let diagram = |nodes, composites| StateDiagram {
            nodes,
            transitions: Vec::new(),
            direction: Default::default(),
            notes: Vec::new(),
            composites,
        };
        // One initial per scope is valid: block level plus each composite.
        let ok = diagram(
            vec![
                scoped(true, None),
                scoped(true, Some(0)),
                scoped(false, Some(0)),
            ],
            vec![composite(None)],
        );
        assert!(validate(&ok).is_ok());
        let twice = diagram(
            vec![scoped(true, Some(0)), scoped(true, Some(0))],
            vec![composite(None)],
        );
        assert_eq!(validate(&twice).unwrap_err().code, DiagnosticCode::Syntax);
        let nested_final = diagram(
            vec![scoped(false, Some(1)), scoped(false, Some(1))],
            vec![composite(None), composite(Some(0))],
        );
        assert_eq!(
            validate(&nested_final).unwrap_err().code,
            DiagnosticCode::Syntax
        );
    }
}
