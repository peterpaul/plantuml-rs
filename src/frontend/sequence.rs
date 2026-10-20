use super::{blocks::Block, syntax};
use crate::{
    CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, Participant, Sequence, SequenceEvent,
    SequenceEventKind as Event,
};
use std::collections::BTreeMap;
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut budget = syntax::ModelBudget::new(remaining);
    let mut participants = Vec::new();
    let mut aliases = BTreeMap::new();
    let mut events = Vec::new();
    let mut title = None;
    for line in block.lines {
        let text = line.text.trim();
        let parsed = (|| -> Result<(), Diagnostic> {
            if let Some(label) = text.strip_prefix("title ") {
                if title.is_some() {
                    return Err(Diagnostic::new(DiagnosticCode::Syntax, "duplicate title"));
                }
                title = Some(label.to_owned());
                return Ok(());
            }
            for (prefix, actor) in [("participant ", false), ("actor ", true)] {
                if let Some(rest) = text.strip_prefix(prefix) {
                    let (alias, label) = syntax::declaration(rest)?;
                    if aliases.contains_key(&alias) {
                        return Err(Diagnostic::new(
                            DiagnosticCode::DuplicateAlias,
                            format!("duplicate participant {alias}"),
                        ));
                    }
                    let id = participants.len();
                    aliases.insert(alias.clone(), id);
                    budget.charge()?;
                    participants.push(Participant {
                        alias,
                        label,
                        actor,
                    });
                    return Ok(());
                }
            }
            let mut ensure = |name: &str| -> Result<usize, Diagnostic> {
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
                });
                Ok(id)
            };
            let kind = if let Some(name) = text.strip_prefix("activate ") {
                Event::Activate(ensure(name)?)
            } else if let Some(name) = text.strip_prefix("deactivate ") {
                Event::Deactivate(ensure(name)?)
            } else if let Some(rest) = text.strip_prefix("note over ") {
                let (name, label) = syntax::split_label(rest);
                Event::Note {
                    over: ensure(name)?,
                    label: label.into(),
                }
            } else if text == "end" {
                Event::FragmentEnd
            } else if text == "else" || text.starts_with("else ") {
                Event::Else(text[4..].trim().into())
            } else if let Some((kind, label)) = text
                .split_once(' ')
                .filter(|(k, _)| matches!(*k, "alt" | "loop"))
            {
                Event::FragmentStart {
                    kind: kind.into(),
                    label: label.into(),
                }
            } else {
                let (head, label) = syntax::split_label(text);
                let (from, arrow, to) = syntax::relation(head, &["-->", "<--", "->", "<-"])
                    .ok_or_else(|| {
                        Diagnostic::new(
                            DiagnosticCode::UnsupportedFeature,
                            format!("unsupported sequence statement: {text}"),
                        )
                    })?;
                let a = ensure(from)?;
                let b = ensure(to)?;
                let (from, to) = if arrow.starts_with('<') {
                    (b, a)
                } else {
                    (a, b)
                };
                Event::Message {
                    from,
                    to,
                    dashed: arrow.len() == 3,
                    label: label.into(),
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
    if participants.is_empty() {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "sequence requires participants or messages",
        ));
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::Sequence(Sequence {
            participants,
            events,
        }),
    })
}
pub(crate) fn validate(s: &Sequence) -> Result<(), Diagnostic> {
    let mut fragments: Vec<(&str, &SequenceEvent)> = Vec::new();
    let mut active = vec![0usize; s.participants.len()];
    for event in &s.events {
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
                if fragments.last().is_none_or(|(kind, _)| *kind != "alt") {
                    Some((DiagnosticCode::Syntax, "else requires alt fragment"))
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
