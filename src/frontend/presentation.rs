use super::blocks::Block;
use crate::{
    CompiledDiagram, Diagnostic, DiagnosticCode, Diagram, Presentation, SequenceEventKind as Event,
};
/// Literal scopes are shared by family selection and directive extraction.
#[derive(Default)]
pub(crate) struct LiteralScope {
    class_body: bool,
    note: bool,
    action: bool,
}
impl LiteralScope {
    pub(crate) fn consume(&mut self, text: &str) -> bool {
        if self.class_body {
            if text == "}" {
                self.class_body = false;
            }
            return true;
        }
        if self.note {
            if text == "end note" {
                self.note = false;
            }
            return true;
        }
        if self.action {
            if text.ends_with(';') {
                self.action = false;
            }
            return true;
        }
        // Same keyword-plus-any-whitespace rule as the class, object and map parsers.
        let keyword = |kw: &str| {
            text.strip_prefix(kw)
                .is_some_and(|rest| rest.starts_with(char::is_whitespace))
        };
        if (text.starts_with("class ")
            || text.starts_with("interface ")
            || keyword("object")
            || keyword("map"))
            && text.ends_with('{')
        {
            self.class_body = true;
        }
        if (text.starts_with("note over ")
            || text.starts_with("note left of ")
            || text.starts_with("note right of ")
            || text.starts_with("note top of ")
            || text.starts_with("note bottom of "))
            && super::syntax::split_label(text).1.is_empty()
            && super::syntax::split_label(text).0.len() == text.len()
        {
            self.note = true;
        }
        if text.starts_with(':') && !text.ends_with(';') {
            self.action = true;
        }
        false
    }
}
pub(crate) fn extract(
    mut block: Block,
    base: &Presentation,
) -> Result<(Block, Presentation), Diagnostic> {
    let mut presentation = base.clone();
    let mut lines = Vec::with_capacity(block.lines.len());
    let mut literal = LiteralScope::default();
    for line in block.lines {
        let text = line.text.trim();
        if literal.consume(text) {
            lines.push(line);
            continue;
        }
        if let Some(rest) = text.strip_prefix("skinparam ") {
            let (key, value) = rest.split_once(char::is_whitespace).ok_or_else(|| {
                line.error(DiagnosticCode::Syntax, "skinparam requires key and value")
            })?;
            let value = value.trim();
            match key.to_ascii_lowercase().as_str() {
                "defaultfontsize" => {
                    presentation.font_size = value
                        .parse()
                        .map_err(|_| line.error(DiagnosticCode::Syntax, "invalid font size"))?
                }
                "defaultfontcolor" => presentation.text_color = value.into(),
                "backgroundcolor" => presentation.background_color = value.into(),
                // One line color also draws node outlines (D5); see docs/compatibility.md.
                "arrowcolor" => presentation.line_color = value.into(),
                "nodebackgroundcolor" => presentation.node_fill = value.into(),
                "notebackgroundcolor" => presentation.note_fill = value.into(),
                "sequencelifelinebackgroundcolor" => presentation.activation_fill = value.into(),
                "sequencereferencebackgroundcolor" => presentation.frame_fill = value.into(),
                _ => {
                    return Err(line.error(
                        DiagnosticCode::UnsupportedFeature,
                        format!("unsupported skinparam {key}"),
                    ));
                }
            }
            presentation
                .validate()
                .map_err(|error| line.error(error.code, error.message))?;
        } else {
            lines.push(line);
        }
    }
    block.lines = lines;
    Ok((block, presentation))
}
pub(crate) fn decode(text: &str) -> String {
    decode_with(text, false)
}
/// Decodes `\n` and `\\` in one pass; with `quotes`, `\"` also becomes `"`. Other backslash
/// pairs stay literal, and decoded text is never decoded again.
pub(crate) fn decode_with(text: &str, quotes: bool) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n') => result.push('\n'),
                Some('\\') => result.push('\\'),
                Some('"') if quotes => result.push('"'),
                Some(other) => {
                    result.push('\\');
                    result.push(other);
                }
                None => result.push('\\'),
            }
        } else {
            result.push(ch);
        }
    }
    result
}
pub(crate) fn decode_labels(d: &mut CompiledDiagram) {
    if let Some(title) = &mut d.title {
        *title = decode(title);
    }
    match &mut d.model {
        Diagram::Sequence(s) => {
            for g in &mut s.groups {
                g.title = decode(&g.title);
            }
            for e in &mut s.events {
                match &mut e.kind {
                    Event::Message { label, .. }
                    | Event::Note { label, .. }
                    | Event::SideNote { label, .. }
                    | Event::SpanNote { label, .. }
                    | Event::Divider(label)
                    | Event::Delay(label)
                    | Event::Ref { label, .. }
                    | Event::FragmentStart { label, .. }
                    | Event::Else(label) => *label = decode(label),
                    _ => {}
                }
            }
        }
        Diagram::Class(c) => {
            for n in &mut c.nodes {
                for member in &mut n.members {
                    *member = decode(member);
                }
            }
            for e in &mut c.relations {
                e.label = decode(&e.label);
            }
        }
        Diagram::Activity(a) => {
            for n in &mut a.nodes {
                if let crate::ActivityNodeKind::Action(label)
                | crate::ActivityNodeKind::Decision(label) = &mut n.kind
                {
                    *label = decode(label);
                }
            }
            for e in &mut a.edges {
                e.label = decode(&e.label);
            }
        }
        Diagram::MindMap(t) => {
            for n in &mut t.nodes {
                n.label = decode(&n.label);
            }
        }
        Diagram::State(s) => {
            for n in &mut s.nodes {
                if let crate::StateNodeKind::Simple { descriptions, .. } = &mut n.kind {
                    for d in descriptions {
                        d.text = decode(&d.text);
                    }
                }
            }
            for t in &mut s.transitions {
                t.label = decode(&t.label);
            }
        }
        // Parenthesized names decode once while parsing; quoted names use string escapes.
        Diagram::UseCase(u) => {
            for l in &mut u.links {
                l.label = decode(&l.label);
            }
        }
        Diagram::Object(o) => {
            for n in &mut o.nodes {
                for f in &mut n.fields {
                    f.text = decode(&f.text);
                }
            }
            for l in &mut o.links {
                l.label = decode(&l.label);
            }
        }
        // Quoted arguments use string escapes and bare arguments decode once while parsing.
        Diagram::C4(_) => {}
        // Bracket labels decode once while parsing; quoted names use string escapes.
        Diagram::Component(c) => {
            for l in &mut c.links {
                l.label = decode(&l.label);
            }
        }
    }
}
