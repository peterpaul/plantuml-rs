//! Family selection belongs to source semantics, independently of input/output adapters.
use super::{
    blocks::{Block, BlockKind, SourceLine},
    classes, component, mindmap, sequence, state, syntax,
};
use crate::{CompiledDiagram, Diagnostic, DiagnosticCode, Diagram};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Class,
    Sequence,
    Activity,
    State,
    Component,
    Object,
}
impl Family {
    fn name(self) -> &'static str {
        match self {
            Self::Class => "class",
            Self::Sequence => "sequence",
            Self::Activity => "activity",
            Self::State => "state",
            Self::Component => "component",
            Self::Object => "object",
        }
    }
}
/// Pseudostate and history endpoints select states, never components.
fn state_endpoint(text: &str) -> bool {
    text == "[*]" || text.ends_with("[H]") || text.ends_with("[H*]")
}
fn bracket_expression(text: &str) -> bool {
    text.len() >= 2 && text.starts_with('[') && text.ends_with(']')
}
/// `keyword Name...` where the keyword is followed by a declaration, not by an arrow.
fn declares(text: &str, keyword: &str) -> bool {
    text.strip_prefix(keyword)
        .and_then(|rest| rest.strip_prefix(char::is_whitespace))
        .and_then(|rest| rest.trim_start().chars().next())
        .is_some_and(|c| c.is_alphanumeric() || "_\"[".contains(c))
}
/// Structural markers of one statement: its family and whether it is an `interface`
/// declaration, or for a `[*] --> [Name]` link, whether it also marks a component.
/// Labels, quoted names and bracket labels are not rescanned, so family-looking text inside
/// them never selects a family.
fn markers(text: &str) -> (Option<Family>, bool) {
    if text.starts_with("class ") {
        return (Some(Family::Class), false);
    }
    if text.starts_with("interface ") {
        return (None, true);
    }
    if text == "start"
        || text == "stop"
        || text.starts_with(':')
        || text.starts_with("if (")
        || text.starts_with("while (")
    {
        return (Some(Family::Activity), false);
    }
    if text.starts_with("participant ") || text.starts_with("actor ") {
        return (Some(Family::Sequence), false);
    }
    if declares(text, "state") {
        return (Some(Family::State), false);
    }
    if declares(text, "object") {
        return (Some(Family::Object), false);
    }
    if declares(text, "component") {
        return (Some(Family::Component), false);
    }
    // Every remaining marker is a bracket endpoint or bracket declaration. Titles,
    // fragment headers and notes carry literal text, never endpoints.
    let keyword = text.split_whitespace().next().unwrap_or("");
    if !text.contains('[')
        || matches!(
            keyword,
            "title"
                | "alt"
                | "else"
                | "loop"
                | "group"
                | "opt"
                | "par"
                | "ref"
                | "break"
                | "critical"
                | "note"
                | "end"
        )
    {
        return (None, false);
    }
    let Ok((head, _)) = syntax::split_label_scoped(text) else {
        return (None, false);
    };
    let ends = syntax::scoped_relation(head, &["-->", "->", "<--", "<-", "..>", "<..", "--", ".."])
        .ok()
        .flatten();
    if let Some((left, _, right)) = ends {
        let state = state_endpoint(left) || state_endpoint(right);
        let component = [left, right]
            .iter()
            .any(|e| bracket_expression(e) && !state_endpoint(e));
        return match (state, component) {
            // Both in one statement conflict at that statement.
            (true, true) => (Some(Family::State), true),
            (true, false) => (Some(Family::State), false),
            (false, true) => (Some(Family::Component), false),
            (false, false) => (None, false),
        };
    } else if let Some(inner) = head.strip_prefix('[').and_then(|r| r.split_once(']')) {
        // A bracket declaration `[Name]` or `[Name] as Alias`.
        if !state_endpoint(&head[..inner.0.len() + 2]) {
            return (Some(Family::Component), false);
        }
    }
    (None, false)
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    if block.kind == BlockKind::MindMap {
        return mindmap::parse(block, remaining);
    }
    // First marker statement of each family, in source order.
    let mut first: Vec<(Family, usize)> = Vec::new();
    let mut interface: Option<usize> = None;
    let mut literal = super::presentation::LiteralScope::default();
    for (index, line) in block.lines.iter().enumerate() {
        let text = line.text.trim();
        if literal.consume(text) {
            continue;
        }
        let (family, extra) = markers(text);
        let mut found = Vec::with_capacity(2);
        match (family, extra) {
            (None, true) => {
                interface.get_or_insert(index);
            }
            (Some(Family::State), true) => found.extend([Family::State, Family::Component]),
            (Some(family), _) => found.push(family),
            (None, false) => {}
        }
        for family in found {
            if !first.iter().any(|(f, _)| *f == family) {
                first.push((family, index));
            }
        }
    }
    // Interfaces are class markers unless a component block rejects them explicitly.
    if let Some(index) = interface
        && !first.iter().any(|(f, _)| *f == Family::Component)
    {
        match first.iter().position(|(f, _)| *f == Family::Class) {
            Some(at) if first[at].1 < index => {}
            Some(at) => {
                first.remove(at);
            }
            None => {}
        }
        if !first.iter().any(|(f, _)| *f == Family::Class) {
            let at = first
                .iter()
                .position(|(_, i)| *i > index)
                .unwrap_or(first.len());
            first.insert(at, (Family::Class, index));
        }
    }
    if let [(a, _), (b, index), ..] = first.as_slice() {
        let line: &SourceLine = &block.lines[*index];
        return Err(line.error(
            DiagnosticCode::AmbiguousFamily,
            format!("mixed {} and {} declarations", a.name(), b.name()),
        ));
    }
    match first.first().map(|(f, _)| *f) {
        Some(Family::Activity) => super::activity::parse(block, remaining),
        Some(Family::Class) => classes::parse(block, remaining),
        Some(Family::State) => state::parse(block, remaining),
        Some(Family::Component) => component::parse(block, remaining),
        Some(Family::Object) => super::object::parse(block, remaining),
        Some(Family::Sequence) | None => sequence::parse(block, remaining),
    }
}
pub(crate) fn validate(diagram: &Diagram) -> Result<(), Diagnostic> {
    match diagram {
        Diagram::Sequence(s) => sequence::validate(s),
        Diagram::Class(_) => Ok(()),
        Diagram::MindMap(t) => mindmap::validate(t),
        Diagram::Activity(a) => super::activity::validate(a),
        Diagram::State(s) => state::validate(s),
        Diagram::Component(c) => component::validate(c),
        Diagram::Object(o) => super::object::validate(o),
    }
}
