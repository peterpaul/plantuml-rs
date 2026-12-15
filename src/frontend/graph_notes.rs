//! Notes on named nodes of the graph families (class, object, state, component, use case).
//!
//! `note <side> of <Target> : text` and the block form closed by `end note` both resolve the
//! target through the family's alias lookup. Block bodies are literal text owned by the family
//! parser, which feeds them to [`OpenNote::push`] until `end note`.
use super::{blocks::SourceLine, syntax};
use crate::{Diagnostic, DiagnosticCode, GraphNote, GraphNoteSide};

/// A block note whose body is still being read.
pub(crate) struct OpenNote {
    side: GraphNoteSide,
    target: usize,
    lines: Vec<String>,
    origin: SourceLine,
}

/// Outcome of a note header: a complete inline note, or a block that continues until `end note`.
pub(crate) enum Started {
    Inline(GraphNote),
    Block(OpenNote),
}

impl OpenNote {
    pub(crate) fn push(&mut self, text: &str) {
        self.lines.push(text.into());
    }

    /// Error for a block that reaches the end of the diagram before `end note`.
    pub(crate) fn unclosed(self) -> Diagnostic {
        self.origin.error(
            DiagnosticCode::Syntax,
            "unclosed note block; expected end note",
        )
    }

    /// Closes the block; an empty body is a syntax error at the header line.
    pub(crate) fn finish(self) -> Result<GraphNote, Diagnostic> {
        let text = self.lines.join("\n");
        if text.trim().is_empty() {
            return Err(self
                .origin
                .error(DiagnosticCode::Syntax, "note text must not be empty"));
        }
        Ok(GraphNote {
            target: self.target,
            side: self.side,
            text,
            span: self.origin.span,
            context: self.origin.context,
        })
    }
}

/// Splits `note left|right|top|bottom of Target[ : text]`; other lines are not graph notes.
fn header(text: &str) -> Option<(GraphNoteSide, &str, Option<&str>)> {
    let rest = text.strip_prefix("note ")?;
    let sides = [
        ("left of ", GraphNoteSide::Left),
        ("right of ", GraphNoteSide::Right),
        ("top of ", GraphNoteSide::Top),
        ("bottom of ", GraphNoteSide::Bottom),
    ];
    let (side, rest) = sides
        .iter()
        .find_map(|(keyword, side)| rest.strip_prefix(keyword).map(|rest| (*side, rest)))?;
    Some(match rest.split_once(':') {
        Some((target, body)) => (side, target.trim(), Some(body.trim())),
        None => (side, rest.trim(), None),
    })
}

/// Starts a note from a header line. `lookup` resolves an alias to a node index; an unknown
/// target is `UnknownIdentifier`. Charges one model unit per note before it is stored.
pub(crate) fn start(
    text: &str,
    line: &SourceLine,
    lookup: impl Fn(&str) -> Option<usize>,
    budget: &mut syntax::ModelBudget,
) -> Result<Option<Started>, Diagnostic> {
    let Some((side, target, body)) = header(text) else {
        return Ok(None);
    };
    // Bracket, parenthesized and pseudostate endpoints are not named nodes.
    if target.starts_with(['[', '(']) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "notes attach to named nodes, not bracket or parenthesized endpoints",
        ));
    }
    let tokens = syntax::tokens(target)?;
    let [token] = tokens.as_slice() else {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "expected one note target",
        ));
    };
    let Some(target) = lookup(&token.value) else {
        return Err(Diagnostic::new(
            DiagnosticCode::UnknownIdentifier,
            format!("unknown note target {}", token.value),
        ));
    };
    budget.charge()?;
    match body {
        Some("") => Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "note text must not be empty",
        )),
        Some(body) => Ok(Some(Started::Inline(GraphNote {
            target,
            side,
            text: body.into(),
            span: line.span.clone(),
            context: line.context.clone(),
        }))),
        None => Ok(Some(Started::Block(OpenNote {
            side,
            target,
            lines: Vec::new(),
            origin: line.clone(),
        }))),
    }
}
