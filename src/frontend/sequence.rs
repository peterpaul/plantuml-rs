use super::{blocks::Block, syntax};
use crate::{
    CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, Participant, ParticipantKind, Sequence,
    SequenceEvent, SequenceEventKind as Event,
};
use std::collections::BTreeMap;

/// Message arrows, longest first so that `-->>` and `->>` win over `-->` and `->`.
/// `->>`/`-->>` take the standard arrowhead (same semantics as `->`/`-->`; see compatibility).
const ARROWS: &[&str] = &["-->>", "-->", "<--", "->>", "->", "<-"];

/// Participant declaration keywords and the glyph each one draws.
const PARTICIPANT_KEYWORDS: &[(&str, ParticipantKind)] = &[
    ("participant ", ParticipantKind::Plain),
    ("actor ", ParticipantKind::Actor),
    ("database ", ParticipantKind::Database),
    ("entity ", ParticipantKind::Entity),
    ("control ", ParticipantKind::Control),
    ("boundary ", ParticipantKind::Boundary),
    ("queue ", ParticipantKind::Queue),
    ("collections ", ParticipantKind::Collections),
];

/// Keywords that open an interaction fragment with a label (`opt <label>`).
const FRAGMENTS: &[&str] = &["alt", "opt", "loop", "break", "critical", "par", "group"];

/// Fragments that accept `else [label]` branches; `opt`, `loop` and `break` do not.
const ELSE_FRAGMENTS: &[&str] = &["alt", "par", "critical", "group"];

/// A fragment keyword is a statement only when it is not directly followed by an arrow, so a
/// participant named like a keyword keeps its message meaning (`loop -> B: x`). Arrows inside
/// the label (`alt [cache] --> [db]`) are label text and do not affect the keyword.
fn fragment_start(text: &str) -> Option<(&str, &str)> {
    let (kind, label) = text.split_once(' ')?;
    let rest = label.trim_start();
    if !FRAGMENTS.contains(&kind) || ARROWS.iter().any(|arrow| rest.starts_with(arrow)) {
        return None;
    }
    Some((kind, label))
}

/// `return [label]` is a statement keyword only when it carries no arrow, so a participant
/// named `return` keeps its message meaning (`return -> B: x`).
fn return_label(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("return")?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    if syntax::relation(text, ARROWS).is_some() {
        return None;
    }
    Some(rest.trim())
}

/// `box [title]` opens a participant group. A participant named `box` (`box -> B: x`) is a
/// message, so an arrow keeps the statement a message.
fn box_title(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("box")?;
    if !rest.is_empty() && !rest.starts_with(char::is_whitespace) {
        return None;
    }
    if syntax::relation(text, ARROWS).is_some() {
        return None;
    }
    Some(rest.trim())
}

/// Parses the title of a `box` header: an optional quoted or bare title. Colors and anything
/// else after the title are unsupported.
fn box_header_title(rest: &str) -> Result<String, Diagnostic> {
    let color = || {
        Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "box colors are unsupported",
        )
    };
    if let Some(quoted) = rest.strip_prefix('"') {
        let close = quoted.find('"').ok_or_else(|| {
            Diagnostic::new(DiagnosticCode::Syntax, "box title requires closing quote")
        })?;
        if !quoted[close + 1..].trim().is_empty() {
            return Err(color());
        }
        return Ok(quoted[..close].to_owned());
    }
    if rest.contains('#') {
        return Err(color());
    }
    Ok(rest.to_owned())
}

/// Consumes the next autonumber value, if numbering is active.
fn take_number(numbering: &mut Option<(u64, u64)>) -> Result<Option<u64>, Diagnostic> {
    let Some((value, step)) = *numbering else {
        return Ok(None);
    };
    let next = value
        .checked_add(step)
        .ok_or_else(|| Diagnostic::new(DiagnosticCode::ResourceLimit, "autonumber overflow"))?;
    *numbering = Some((next, step));
    Ok(Some(value))
}

/// Where a note is attached: one lifeline, the side of one lifeline, or the span of two.
#[derive(Clone, Copy)]
enum NoteTarget {
    Over(usize),
    Side { over: usize, right: bool },
    Span { first: usize, last: usize },
}

fn note_kind(target: NoteTarget, label: String) -> Event {
    match target {
        NoteTarget::Over(over) => Event::Note { over, label },
        NoteTarget::Side { over, right } => Event::SideNote { over, right, label },
        NoteTarget::Span { first, last } => Event::SpanNote { first, last, label },
    }
}

/// `note left of X` / `note right of X` prefix; returns (right, remainder).
fn side_note(text: &str) -> Option<(bool, &str)> {
    text.strip_prefix("note left of ")
        .map(|rest| (false, rest))
        .or_else(|| text.strip_prefix("note right of ").map(|rest| (true, rest)))
}

/// Resolves a participant that must already be declared (notes never create participants).
fn known_participant(aliases: &BTreeMap<String, usize>, name: &str) -> Result<usize, Diagnostic> {
    let tokens = syntax::tokens(name)?;
    if tokens.len() != 1 || (!tokens[0].quoted && !syntax::identifier(&tokens[0].value)) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "unsupported note participant",
        ));
    }
    aliases.get(&tokens[0].value).copied().ok_or_else(|| {
        Diagnostic::new(
            DiagnosticCode::UnknownIdentifier,
            format!("unknown note participant {}", tokens[0].value),
        )
    })
}

/// Resolves a participant, declaring it on first use.
fn ensure_participant(
    aliases: &mut BTreeMap<String, usize>,
    participants: &mut Vec<Participant>,
    budget: &mut syntax::ModelBudget,
    name: &str,
) -> Result<usize, Diagnostic> {
    let t = syntax::tokens(name)?;
    if t.len() != 1 || (!t[0].quoted && !syntax::identifier(&t[0].value)) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "unsupported participant identifier or arrow",
        ));
    }
    let name = &t[0].value;
    if let Some(id) = aliases.get(name) {
        return Ok(*id);
    }
    let id = participants.len();
    aliases.insert(name.clone(), id);
    budget.charge()?;
    participants.push(Participant {
        alias: name.clone(),
        label: name.clone(),
        actor: false,
        kind: ParticipantKind::Plain,
    });
    Ok(id)
}

/// Splits a trailing ` order N` clause from a participant declaration. An `order` inside a
/// quoted label, or a clause that is not a plain number, stays part of the declaration.
fn split_order(rest: &str) -> Result<(&str, Option<u64>), Diagnostic> {
    const CLAUSE: &str = " order ";
    let Some(index) = rest.rfind(CLAUSE) else {
        return Ok((rest, None));
    };
    let head = &rest[..index];
    let value = rest[index + CLAUSE.len()..].trim();
    if value.is_empty()
        || !value.bytes().all(|b| b.is_ascii_digit())
        || head.matches('"').count() % 2 == 1
    {
        return Ok((rest, None));
    }
    let order = value.parse::<u64>().map_err(|_| {
        Diagnostic::new(
            DiagnosticCode::Syntax,
            "participant order must be an unsigned integer",
        )
    })?;
    Ok((head, Some(order)))
}

/// Redirects one participant index in an event to its display position.
fn remap_event(kind: &mut Event, position: &[usize]) {
    match kind {
        Event::Message { from, to, .. } => {
            *from = position[*from];
            *to = position[*to];
        }
        Event::Create(id) | Event::Destroy(id) | Event::Activate(id) | Event::Deactivate(id) => {
            *id = position[*id];
        }
        Event::Note { over, .. } | Event::SideNote { over, .. } => *over = position[*over],
        Event::SpanNote { first, last, .. } | Event::Ref { first, last, .. } => {
            *first = position[*first];
            *last = position[*last];
        }
        _ => {}
    }
}

/// Reorders participants by `order`, then by declaration. Participants without an `order` count
/// as 0, so they come first. Every participant index in events and groups is remapped to its
/// display position. A box must stay contiguous after reordering.
/// Participants, events and groups after ordering.
type Ordered = (
    Vec<Participant>,
    Vec<SequenceEvent>,
    Vec<crate::ParticipantGroup>,
);

fn apply_order(
    participants: Vec<Participant>,
    mut events: Vec<SequenceEvent>,
    mut groups: Vec<crate::ParticipantGroup>,
    orders: &BTreeMap<usize, u64>,
) -> Result<Ordered, Diagnostic> {
    if orders.is_empty() {
        return Ok((participants, events, groups));
    }
    let n = participants.len();
    let mut display: Vec<usize> = (0..n).collect();
    display.sort_by_key(|&id| (orders.get(&id).copied().unwrap_or(0), id));
    let mut position = vec![0; n];
    for (new, &old) in display.iter().enumerate() {
        position[old] = new;
    }
    for group in &mut groups {
        // Box members were declared as one run, so the span of positions is never empty.
        let members: Vec<usize> = (group.first..=group.last).map(|id| position[id]).collect();
        let lo = members.iter().copied().min().unwrap_or(group.first);
        let hi = members.iter().copied().max().unwrap_or(group.last);
        if hi - lo + 1 != members.len() {
            return Err(Diagnostic::new(
                DiagnosticCode::Syntax,
                "box participants must stay contiguous when ordered",
            ));
        }
        group.first = lo;
        group.last = hi;
    }
    for event in &mut events {
        remap_event(&mut event.kind, &position);
    }
    let mut slots: Vec<Option<Participant>> = participants.into_iter().map(Some).collect();
    let reordered = display
        .iter()
        .map(|&old| {
            slots[old]
                .take()
                .unwrap_or_else(|| unreachable!("each participant moves once"))
        })
        .collect();
    Ok((reordered, events, groups))
}

/// Declares a participant with an explicit kind keyword; a duplicate alias is an error.
fn declare_participant(
    aliases: &mut BTreeMap<String, usize>,
    participants: &mut Vec<Participant>,
    budget: &mut syntax::ModelBudget,
    orders: &mut BTreeMap<usize, u64>,
    rest: &str,
    kind: ParticipantKind,
) -> Result<usize, Diagnostic> {
    let (rest, order) = split_order(rest)?;
    let (alias, label) = syntax::declaration(rest)?;
    if aliases.contains_key(&alias) {
        return Err(Diagnostic::new(
            DiagnosticCode::DuplicateAlias,
            format!("duplicate participant {alias}"),
        ));
    }
    let id = participants.len();
    aliases.insert(alias.clone(), id);
    if let Some(order) = order {
        orders.insert(id, order);
    }
    budget.charge()?;
    participants.push(Participant {
        alias,
        label,
        actor: kind == ParticipantKind::Actor,
        kind,
    });
    Ok(id)
}

/// `create [kind] X` / `destroy X` operand; `create`/`destroy` followed by an arrow is a
/// participant name, so it keeps its message meaning.
fn lifecycle_operand<'a>(text: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(keyword)?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    if syntax::relation(text, ARROWS).is_some() {
        return None;
    }
    Some(rest.trim())
}

pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut budget = syntax::ModelBudget::new(remaining);
    let mut participants = Vec::new();
    let mut aliases = BTreeMap::new();
    let mut events = Vec::new();
    let mut title = None;
    let mut numbering: Option<(u64, u64)> = None;
    // Numbering suspended by `autonumber stop`, restored by `autonumber resume`.
    let mut paused: Option<(u64, u64)> = None;
    // Unanswered messages as (caller, callee), most recent last; `return` pops one.
    let mut pending: Vec<(usize, usize)> = Vec::new();
    let mut note: Option<(NoteTarget, Vec<String>, super::blocks::SourceLine)> = None;
    // `box` groups: finished groups, and the open box as (title, first participant, origin).
    let mut groups: Vec<crate::ParticipantGroup> = Vec::new();
    // Declared `order` values by participant index; see `apply_order`.
    let mut orders: BTreeMap<usize, u64> = BTreeMap::new();
    let mut open_box: Option<(String, usize, super::blocks::SourceLine)> = None;
    for line in block.lines {
        let text = line.text.trim();
        if let Some((target, label, origin)) = &mut note {
            if text == "end note" {
                budget
                    .charge()
                    .map_err(|error| line.error(error.code, error.message))?;
                events.push(SequenceEvent {
                    kind: note_kind(*target, label.join("\n")),
                    span: origin.span.clone(),
                    context: origin.context.clone(),
                });
                note = None;
            } else {
                label.push(text.to_owned());
            }
            continue;
        }
        let parsed = (|| -> Result<(), Diagnostic> {
            if text == "end box" {
                let (title, first, _) = open_box.take().ok_or_else(|| {
                    Diagnostic::new(DiagnosticCode::Syntax, "end box without box")
                })?;
                if participants.len() == first {
                    return Err(Diagnostic::new(
                        DiagnosticCode::Syntax,
                        "box requires at least one participant",
                    ));
                }
                groups.push(crate::ParticipantGroup {
                    title,
                    first,
                    last: participants.len() - 1,
                });
                return Ok(());
            }
            if open_box.is_some() {
                if box_title(text).is_some() {
                    return Err(Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        "nested box is unsupported",
                    ));
                }
                if !PARTICIPANT_KEYWORDS
                    .iter()
                    .any(|(prefix, _)| text.starts_with(prefix))
                {
                    return Err(Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        "only participant declarations are allowed inside box",
                    ));
                }
            } else if let Some(rest) = box_title(text) {
                let title = box_header_title(rest)?;
                open_box = Some((title, participants.len(), line.clone()));
                return Ok(());
            }
            // `&` makes a message share the row of the one before it. Only a message may follow
            // `&`, and only after another message.
            let (parallel, text) = match text.strip_prefix('&') {
                None => (false, text),
                Some(rest) => {
                    let rest = rest.trim();
                    let (head, _) = syntax::split_label(rest);
                    if syntax::relation(head, ARROWS).is_none() {
                        return Err(Diagnostic::new(
                            DiagnosticCode::UnsupportedFeature,
                            "parallel prefix applies to messages only",
                        ));
                    }
                    if !matches!(
                        events.last(),
                        Some(SequenceEvent {
                            kind: Event::Message { .. },
                            ..
                        })
                    ) {
                        return Err(Diagnostic::new(
                            DiagnosticCode::Syntax,
                            "parallel message needs a preceding message",
                        ));
                    }
                    (true, rest)
                }
            };
            if text == "autonumber" || text.starts_with("autonumber ") {
                let values: Vec<_> = text.split_whitespace().skip(1).collect();
                match values.as_slice() {
                    ["stop"] => {
                        if let Some(active) = numbering.take() {
                            paused = Some(active);
                        }
                        return Ok(());
                    }
                    ["resume"] => {
                        if numbering.is_none() {
                            numbering = Some(paused.take().ok_or_else(|| {
                                Diagnostic::new(
                                    DiagnosticCode::Syntax,
                                    "autonumber resume without a stopped numbering",
                                )
                            })?);
                        }
                        return Ok(());
                    }
                    ["stop", ..] | ["resume", ..] => {
                        return Err(Diagnostic::new(
                            DiagnosticCode::UnsupportedFeature,
                            "autonumber stop and resume take no arguments",
                        ));
                    }
                    _ => {}
                }
                let parse_number = |s: &str| {
                    s.parse::<u64>().map_err(|_| {
                        Diagnostic::new(
                            DiagnosticCode::Syntax,
                            "autonumber expects unsigned integers",
                        )
                    })
                };
                let (start, increment) = match values.as_slice() {
                    [] => (1, 1),
                    [start] => (parse_number(start)?, 1),
                    [start, step] => (parse_number(start)?, parse_number(step)?),
                    _ => {
                        return Err(Diagnostic::new(
                            DiagnosticCode::UnsupportedFeature,
                            "unsupported autonumber format",
                        ));
                    }
                };
                if increment == 0 {
                    return Err(Diagnostic::new(
                        DiagnosticCode::Syntax,
                        "autonumber increment must be positive",
                    ));
                }
                numbering = Some((start, increment));
                paused = None;
                return Ok(());
            }
            if let Some(label) = text.strip_prefix("title ") {
                if title.is_some() {
                    return Err(Diagnostic::new(DiagnosticCode::Syntax, "duplicate title"));
                }
                title = Some(label.to_owned());
                return Ok(());
            }
            for (prefix, kind) in PARTICIPANT_KEYWORDS {
                if let Some(rest) = text.strip_prefix(prefix) {
                    declare_participant(
                        &mut aliases,
                        &mut participants,
                        &mut budget,
                        &mut orders,
                        rest,
                        *kind,
                    )?;
                    return Ok(());
                }
            }
            let kind = if let Some(rest) = lifecycle_operand(text, "create") {
                let id = match PARTICIPANT_KEYWORDS
                    .iter()
                    .find(|(prefix, _)| rest.starts_with(prefix))
                {
                    Some((prefix, kind)) => declare_participant(
                        &mut aliases,
                        &mut participants,
                        &mut budget,
                        &mut orders,
                        &rest[prefix.len()..],
                        *kind,
                    )?,
                    None => ensure_participant(&mut aliases, &mut participants, &mut budget, rest)?,
                };
                Event::Create(id)
            } else if let Some(name) = lifecycle_operand(text, "destroy") {
                Event::Destroy(ensure_participant(
                    &mut aliases,
                    &mut participants,
                    &mut budget,
                    name,
                )?)
            } else if let Some(name) = text.strip_prefix("activate ") {
                Event::Activate(ensure_participant(
                    &mut aliases,
                    &mut participants,
                    &mut budget,
                    name,
                )?)
            } else if let Some(name) = text.strip_prefix("deactivate ") {
                Event::Deactivate(ensure_participant(
                    &mut aliases,
                    &mut participants,
                    &mut budget,
                    name,
                )?)
            } else if let Some(rest) = text.strip_prefix("note over ") {
                let (name, label) = syntax::split_label(rest);
                let target = match name.split_once(',') {
                    Some((first, last)) => {
                        let first = known_participant(&aliases, first)?;
                        let last = known_participant(&aliases, last)?;
                        if first == last {
                            return Err(Diagnostic::new(
                                DiagnosticCode::UnsupportedFeature,
                                "note over a span needs two different participants",
                            ));
                        }
                        NoteTarget::Span { first, last }
                    }
                    None => NoteTarget::Over(ensure_participant(
                        &mut aliases,
                        &mut participants,
                        &mut budget,
                        name,
                    )?),
                };
                if name.len() == rest.len() {
                    note = Some((target, Vec::new(), line.clone()));
                    return Ok(());
                }
                note_kind(target, label.into())
            } else if let Some((right, rest)) = side_note(text) {
                let (name, label) = syntax::split_label(rest);
                let target = NoteTarget::Side {
                    over: known_participant(&aliases, name)?,
                    right,
                };
                if name.len() == rest.len() {
                    note = Some((target, Vec::new(), line.clone()));
                    return Ok(());
                }
                note_kind(target, label.into())
            } else if text.starts_with("==") {
                let label = text
                    .strip_suffix("==")
                    .filter(|_| text.len() >= 4)
                    .and_then(|inner| inner.strip_prefix("=="))
                    .ok_or_else(|| {
                        Diagnostic::new(DiagnosticCode::Syntax, "divider requires closing ==")
                    })?;
                Event::Divider(label.trim().into())
            } else if text == "|||" {
                Event::Spacer
            } else if text.starts_with("...") {
                let label = if text == "..." {
                    ""
                } else {
                    text.strip_suffix("...")
                        .filter(|_| text.len() >= 6)
                        .and_then(|inner| inner.strip_prefix("..."))
                        .ok_or_else(|| {
                            Diagnostic::new(DiagnosticCode::Syntax, "delay requires closing ...")
                        })?
                };
                Event::Delay(label.trim().into())
            } else if let Some(rest) = text.strip_prefix("ref over ") {
                let (name, label) = syntax::split_label(rest);
                if name.len() == rest.len() {
                    return Err(Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        "ref block form is unsupported; use ref over A : text",
                    ));
                }
                let (first, last) = match name.split_once(',') {
                    Some((first, last)) => {
                        let first = known_participant(&aliases, first)?;
                        let last = known_participant(&aliases, last)?;
                        if first == last {
                            return Err(Diagnostic::new(
                                DiagnosticCode::UnsupportedFeature,
                                "ref over a span needs two different participants",
                            ));
                        }
                        (first, last)
                    }
                    None => {
                        let id = known_participant(&aliases, name)?;
                        (id, id)
                    }
                };
                Event::Ref {
                    first,
                    last,
                    label: label.into(),
                }
            } else if text == "end" {
                Event::FragmentEnd
            } else if text == "else" || text.starts_with("else ") {
                Event::Else(text[4..].trim().into())
            } else if let Some((kind, label)) = fragment_start(text) {
                Event::FragmentStart {
                    kind: kind.into(),
                    label: label.into(),
                }
            } else if let Some(label) = return_label(text) {
                let (caller, callee) = pending.pop().ok_or_else(|| {
                    Diagnostic::new(DiagnosticCode::Syntax, "return without pending message")
                })?;
                Event::Message {
                    number: take_number(&mut numbering)?,
                    from: callee,
                    to: caller,
                    dashed: true,
                    label: label.into(),
                    parallel: false,
                }
            } else {
                let (head, label) = syntax::split_label(text);
                let (from, arrow, to) = syntax::relation(head, ARROWS).ok_or_else(|| {
                    Diagnostic::new(
                        DiagnosticCode::UnsupportedFeature,
                        format!("unsupported sequence statement: {text}"),
                    )
                })?;
                let a = ensure_participant(&mut aliases, &mut participants, &mut budget, from)?;
                let b = ensure_participant(&mut aliases, &mut participants, &mut budget, to)?;
                let (from, to) = if arrow.starts_with('<') {
                    (b, a)
                } else {
                    (a, b)
                };
                let number = take_number(&mut numbering)?;
                pending.push((from, to));
                Event::Message {
                    number,
                    from,
                    to,
                    dashed: arrow.contains("--"),
                    label: label.into(),
                    parallel,
                }
            };
            budget.charge()?;
            events.push(SequenceEvent {
                kind,
                span: line.span.clone(),
                context: line.context.clone(),
            });
            Ok(())
        })();
        if let Err(mut err) = parsed {
            err.span = Some(line.span);
            err.context = line.context;
            return Err(err);
        }
    }
    if let Some((_, _, origin)) = note {
        return Err(origin.error(DiagnosticCode::Syntax, "unclosed note"));
    }
    if let Some((_, _, origin)) = open_box {
        return Err(origin.error(DiagnosticCode::Syntax, "unclosed box"));
    }
    if participants.is_empty() {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "sequence requires participants or messages",
        ));
    }
    let (participants, events, groups) = apply_order(participants, events, groups, &orders)?;
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::Sequence(Sequence {
            participants,
            events,
            groups,
        }),
    })
}
/// Participant lifecycle state while validating events in order.
#[derive(Default, Clone, Copy)]
struct Lifecycle {
    referenced: bool,
    created: bool,
    destroyed: bool,
}

/// Participants an event refers to (message ends, activation, note and ref targets).
fn touched(kind: &Event) -> [Option<usize>; 2] {
    match kind {
        Event::Message { from, to, .. } => [Some(*from), Some(*to)],
        Event::Activate(id) | Event::Deactivate(id) | Event::Note { over: id, .. } => {
            [Some(*id), None]
        }
        Event::SideNote { over, .. } => [Some(*over), None],
        Event::SpanNote { first, last, .. } | Event::Ref { first, last, .. } => {
            [Some(*first), Some(*last)]
        }
        _ => [None, None],
    }
}

/// Checks one event against the lifecycle; returns the violation message if any.
/// Every event that refers to a participant must come after its `create` (when it has one)
/// and must not come after its `destroy`. A participant is created at most once.
fn lifecycle_step(states: &mut [Lifecycle], kind: &Event) -> Option<&'static str> {
    match kind {
        Event::Create(id) => {
            let state = &mut states[*id];
            if state.created {
                return Some("participant is already created");
            }
            if state.referenced {
                return Some("create must precede every event that uses the participant");
            }
            state.created = true;
            state.referenced = true;
            None
        }
        Event::Destroy(id) => {
            let state = &mut states[*id];
            if state.destroyed {
                return Some("event after destroy");
            }
            state.destroyed = true;
            state.referenced = true;
            None
        }
        _ => {
            for id in touched(kind).into_iter().flatten() {
                let state = &mut states[id];
                if state.destroyed {
                    return Some("event after destroy");
                }
                state.referenced = true;
            }
            None
        }
    }
}

pub(crate) fn validate(s: &Sequence) -> Result<(), Diagnostic> {
    let mut fragments: Vec<(&str, &SequenceEvent)> = Vec::new();
    let mut active = vec![0usize; s.participants.len()];
    let mut lifecycle = vec![Lifecycle::default(); s.participants.len()];
    for event in &s.events {
        if let Some(msg) = lifecycle_step(&mut lifecycle, &event.kind) {
            let mut e = Diagnostic::new(DiagnosticCode::Syntax, msg).at(event.span.clone());
            e.context = event.context.clone();
            return Err(e);
        }
        let error = match &event.kind {
            Event::Activate(id) => {
                active[*id] += 1;
                None
            }
            Event::Deactivate(id) => {
                if active[*id] == 0 {
                    Some((
                        DiagnosticCode::InvalidActivation,
                        "deactivate without activation",
                    ))
                } else {
                    active[*id] -= 1;
                    None
                }
            }
            Event::FragmentStart { kind, .. } => {
                fragments.push((kind, event));
                None
            }
            Event::Else(_) => {
                if fragments
                    .last()
                    .is_none_or(|(kind, _)| !ELSE_FRAGMENTS.contains(kind))
                {
                    Some((
                        DiagnosticCode::Syntax,
                        "else requires alt, par, critical or group fragment",
                    ))
                } else {
                    None
                }
            }
            Event::FragmentEnd => {
                if fragments.pop().is_none() {
                    Some((DiagnosticCode::Syntax, "end without fragment"))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((code, msg)) = error {
            let mut e = Diagnostic::new(code, msg).at(event.span.clone());
            e.context = event.context.clone();
            return Err(e);
        }
    }
    if let Some((_, event)) = fragments.last() {
        let mut error = Diagnostic::new(DiagnosticCode::Syntax, "unclosed interaction fragment")
            .at(event.span.clone());
        error.context = event.context.clone();
        return Err(error);
    }
    Ok(())
}
