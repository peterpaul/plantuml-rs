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
    UseCase,
    C4,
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
            Self::UseCase => "use case",
            Self::C4 => "C4",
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
/// `(Name)` with a nonempty name; `()` is component lollipop notation, not a use case.
fn paren_expression(text: &str) -> bool {
    text.len() >= 2
        && text.starts_with('(')
        && text.ends_with(')')
        && !text[1..text.len() - 1].trim().is_empty()
        && !legacy_endpoint(text)
}
/// Legacy activity endpoints such as `(*)` and `(*top)` are not use cases.
fn legacy_endpoint(text: &str) -> bool {
    text.trim_start().starts_with("(*")
}
/// What one statement contributes to family selection.
enum Marker {
    None,
    One(Family),
    /// One statement with two families, such as `[*] --> [Name]`.
    Two(Family, Family),
    /// `interface`: a class marker unless the block is a component block.
    Interface,
    /// `actor`: a use-case actor when the block has a use-case marker, else a sequence actor.
    Actor,
    /// `:Name:` (no trailing `;`): a use-case actor when the block has a use-case marker,
    /// else the activity meaning it always had.
    ColonActor,
}
/// `keyword Name...` where the keyword is followed by a declaration, not by an arrow.
fn declares(text: &str, keyword: &str) -> bool {
    text.strip_prefix(keyword)
        .and_then(|rest| rest.strip_prefix(char::is_whitespace))
        .and_then(|rest| rest.trim_start().chars().next())
        .is_some_and(|c| c.is_alphanumeric() || "_\"[".contains(c))
}
/// Structural markers of one statement. Labels, quoted names, bracket and parenthesized
/// names are not rescanned, so family-looking text inside them never selects a family.
fn markers(text: &str) -> Marker {
    if text.starts_with("class ") {
        return Marker::One(Family::Class);
    }
    if text.starts_with("interface ") {
        return Marker::Interface;
    }
    // Class-kind declarations; `enum -> B` and other arrow statements stay messages.
    if text.starts_with("abstract class ") || declares(text, "enum") || declares(text, "annotation")
    {
        return Marker::One(Family::Class);
    }
    // `() Name` declares a lollipop interface, which only component blocks accept.
    if let Some(rest) = text.strip_prefix("()")
        && rest.starts_with(char::is_whitespace)
        && !rest.trim().is_empty()
    {
        return Marker::One(Family::Component);
    }
    if text.len() >= 2 && text.starts_with(':') && text.ends_with(':') && !text.contains(';') {
        return Marker::ColonActor;
    }
    if text == "start"
        || text == "stop"
        || text.starts_with(':')
        || text.starts_with("if (")
        || text.starts_with("while (")
    {
        return Marker::One(Family::Activity);
    }
    if [
        "participant ",
        "database ",
        "entity ",
        "control ",
        "boundary ",
        "queue ",
        "collections ",
    ]
    .iter()
    .any(|keyword| text.starts_with(keyword))
    {
        return Marker::One(Family::Sequence);
    }
    if text.starts_with("actor ") {
        return Marker::Actor;
    }
    for (keyword, family) in [
        ("state", Family::State),
        ("object", Family::Object),
        ("map", Family::Object),
        ("component", Family::Component),
        ("usecase", Family::UseCase),
    ] {
        if declares(text, keyword) {
            return Marker::One(family);
        }
    }
    // Every remaining marker is a bracket or parenthesized endpoint or declaration. Titles,
    // fragment headers and notes carry literal text, never endpoints. This cheap gate keeps
    // ordinary sequence messages out of the scoped scans.
    let keyword = text.split_whitespace().next().unwrap_or("");
    if !text.contains(['[', '('])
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
        return Marker::None;
    }
    let mut found = Vec::with_capacity(2);
    if text.contains('[') {
        found.extend(bracket_markers(text));
    }
    if text.contains('(')
        && let Some(family) = paren_marker(text)
    {
        found.push(family);
    }
    match found.as_slice() {
        [] => Marker::None,
        [one] => Marker::One(*one),
        [a, b, ..] => Marker::Two(*a, *b),
    }
}
const ARROWS: [&str; 10] = [
    "<|--", "--|>", "-->", "->", "<--", "<-", "..>", "<..", "--", "..",
];
fn bracket_markers(text: &str) -> Vec<Family> {
    let Ok((head, _)) = syntax::split_label_scoped(text) else {
        return Vec::new();
    };
    let ends = syntax::scoped_relation(head, &ARROWS).ok().flatten();
    if let Some((left, _, right)) = ends {
        let state = state_endpoint(left) || state_endpoint(right);
        let component = [left, right]
            .iter()
            .any(|e| bracket_expression(e) && !state_endpoint(e));
        let mut found = Vec::new();
        if state {
            found.push(Family::State);
        }
        if component {
            found.push(Family::Component);
        }
        return found;
    }
    // A bracket declaration `[Name]` or `[Name] as Alias`.
    match head.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((inner, _)) if !state_endpoint(&head[..inner.len() + 2]) => vec![Family::Component],
        _ => Vec::new(),
    }
}
/// A parenthesized use-case endpoint or `(Name)` declaration, or a legacy activity
/// `(*)` endpoint, which selects the activity family and its explicit diagnostics.
fn paren_marker(text: &str) -> Option<Family> {
    let (head, _) = syntax::split_label_parens(text).ok()?;
    let found = match syntax::paren_relation(head, &ARROWS).ok().flatten() {
        Some((left, _, right)) => {
            if legacy_endpoint(left) || legacy_endpoint(right) {
                return Some(Family::Activity);
            }
            paren_expression(left) || paren_expression(right)
        }
        None => head
            .trim_start()
            .split_once(')')
            .is_some_and(|(open, _)| paren_expression(&format!("{open})"))),
    };
    found.then_some(Family::UseCase)
}
/// Record `family` at `index` unless an earlier statement already marks it.
fn mark(first: &mut Vec<(Family, usize)>, family: Family, index: usize) {
    if let Some(at) = first.iter().position(|(f, _)| *f == family) {
        if first[at].1 <= index {
            return;
        }
        first.remove(at);
    }
    let at = first
        .iter()
        .position(|(_, i)| *i > index)
        .unwrap_or(first.len());
    first.insert(at, (family, index));
}
fn apply(
    first: &mut Vec<(Family, usize)>,
    interface: &mut Option<usize>,
    actor: &mut Option<usize>,
    colon_actor: &mut Option<usize>,
    marker: Marker,
    index: usize,
) {
    let earliest = |slot: &mut Option<usize>| *slot = Some(slot.map_or(index, |i| i.min(index)));
    match marker {
        Marker::None => {}
        Marker::One(family) => mark(first, family, index),
        Marker::Two(a, b) => {
            mark(first, a, index);
            mark(first, b, index);
        }
        Marker::Interface => earliest(interface),
        Marker::Actor => earliest(actor),
        Marker::ColonActor => earliest(colon_actor),
    }
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    if block.kind == BlockKind::MindMap {
        return mindmap::parse(block, remaining);
    }
    // First marker statement of each family, in source order.
    let mut first: Vec<(Family, usize)> = Vec::new();
    let mut interface: Option<usize> = None;
    let mut actor: Option<usize> = None;
    let mut colon_actor: Option<usize> = None;
    let mut literal = super::presentation::LiteralScope::default();
    // Markers of macro-call-shaped statements such as `Rel(a, b, "x --> (y)")`. They count
    // only without a C4 library include, where they keep their former meaning.
    let mut calls: Vec<(usize, Marker)> = Vec::new();
    for (index, line) in block.lines.iter().enumerate() {
        let text = line.text.trim();
        // Preprocessing passes through only allowlisted C4 library includes; a directive is
        // never literal text.
        if text.starts_with('!') && super::c4::include_library(text).is_some() {
            mark(&mut first, Family::C4, index);
            continue;
        }
        if literal.consume(text) {
            continue;
        }
        match markers(text) {
            Marker::None => {}
            marker if super::c4::is_call(text) => calls.push((index, marker)),
            marker => apply(
                &mut first,
                &mut interface,
                &mut actor,
                &mut colon_actor,
                marker,
                index,
            ),
        }
    }
    if !first.iter().any(|(f, _)| *f == Family::C4) {
        for (index, marker) in calls {
            apply(
                &mut first,
                &mut interface,
                &mut actor,
                &mut colon_actor,
                marker,
                index,
            );
        }
    }
    let has = |first: &[(Family, usize)], family| first.iter().any(|(f, _)| *f == family);
    // Interfaces are class markers unless a component block rejects them explicitly.
    if let Some(index) = interface
        && !has(&first, Family::Component)
    {
        mark(&mut first, Family::Class, index);
    }
    // Actors belong to use cases whenever a use-case marker exists, in either order.
    if let Some(index) = actor
        && !has(&first, Family::UseCase)
    {
        mark(&mut first, Family::Sequence, index);
    }
    // Colon actors are activity statements unless a use-case marker exists.
    if let Some(index) = colon_actor
        && !has(&first, Family::UseCase)
    {
        mark(&mut first, Family::Activity, index);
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
        Some(Family::UseCase) => super::usecase::parse(block, remaining),
        Some(Family::C4) => super::c4::parse(block, remaining),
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
        Diagram::UseCase(u) => super::usecase::validate(u),
        Diagram::C4(c) => super::c4::validate(c),
    }
}
