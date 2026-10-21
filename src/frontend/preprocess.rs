use super::blocks::{Block, SourceLine, extract};
use crate::{
    Diagnostic, DiagnosticCode, DiagnosticContext, IncludeResolver, Options, SourceDocument,
};
#[derive(Default)]
struct ExpansionBudget {
    bytes: usize,
    lines: usize,
}
pub(crate) fn expand(
    documents: Vec<SourceDocument>,
    resolver: &impl IncludeResolver,
    options: &Options,
) -> Result<Vec<Block>, Diagnostic> {
    let mut budget = ExpansionBudget::default();
    let mut result = Vec::new();
    for document in documents {
        let mut lines = Vec::new();
        visit(
            &document,
            resolver,
            options,
            &mut Vec::new(),
            &mut budget,
            &mut lines,
        )?;
        result.extend(extract(lines)?);
    }
    Ok(result)
}
fn visit(
    doc: &SourceDocument,
    resolver: &impl IncludeResolver,
    options: &Options,
    stack: &mut Vec<String>,
    budget: &mut ExpansionBudget,
    lines: &mut Vec<SourceLine>,
) -> Result<(), Diagnostic> {
    if stack.contains(&doc.name) {
        return Err(Diagnostic::new(
            DiagnosticCode::IncludeCycle,
            format!("include cycle at {}", doc.name),
        ));
    }
    if stack.len() > options.limits.include_depth.min(256) {
        return Err(Diagnostic::new(
            DiagnosticCode::ResourceLimit,
            "include depth exceeded",
        ));
    }
    budget.bytes = budget.bytes.saturating_add(doc.text.len());
    if budget.bytes > options.limits.source_bytes {
        return Err(Diagnostic::new(
            DiagnosticCode::ResourceLimit,
            "cumulative source byte limit exceeded",
        ));
    }
    stack.push(doc.name.clone());
    let mut offset = 0;
    let mut in_comment = false;
    for raw in doc.text.split_inclusive('\n') {
        let content = raw.trim_end_matches(['\r', '\n']);
        let span = doc.span(offset, offset + content.len());
        offset += raw.len();
        budget.lines = budget.lines.saturating_add(1);
        if budget.lines > options.limits.source_lines {
            return Err(Diagnostic::new(
                DiagnosticCode::ResourceLimit,
                "cumulative source line limit exceeded",
            )
            .at(span));
        }
        if !in_comment && content.trim_start().starts_with('\'') {
            continue;
        }
        let mut clean = String::new();
        let mut rest = content;
        // Comments cannot begin inside quoted strings. Preserve spacing and byte positions.
        let mut quoted = false;
        let mut escaped = false;
        while !rest.is_empty() {
            if in_comment {
                if let Some(end) = rest.find("'/") {
                    clean.push_str(&" ".repeat(end + 2));
                    rest = &rest[end + 2..];
                    in_comment = false;
                } else {
                    clean.push_str(&" ".repeat(rest.len()));
                    break;
                }
            } else if !quoted && rest.starts_with("/'") {
                in_comment = true;
                clean.push_str("  ");
                rest = &rest[2..];
            } else {
                let ch = rest.chars().next().expect("nonempty");
                if escaped {
                    escaped = false;
                } else if quoted && ch == '\\' {
                    escaped = true;
                } else if ch == '"' {
                    quoted = !quoted;
                }
                clean.push(ch);
                rest = &rest[ch.len_utf8()..];
            }
        }
        let trimmed = clean.trim();
        if trimmed.is_empty() {
            lines.push(SourceLine {
                text: clean,
                span,
                context: Vec::new(),
            });
            continue;
        }
        if trimmed.starts_with('\'') {
            continue;
        }
        if super::c4::include_library(trimmed).is_some() {
            // An allowlisted C4 library include declares the C4 vocabulary. Nothing is read:
            // the line reaches the block, with its provenance, for family selection.
            lines.push(SourceLine {
                text: clean,
                span,
                context: Vec::new(),
            });
        } else if let Some(target) = trimmed.strip_prefix("!include ") {
            let target = target.trim().trim_matches('"');
            let include_span = span.clone();
            let first_line = lines.len();
            let result = resolver
                .resolve(doc, target)
                .and_then(|child| visit(&child, resolver, options, stack, budget, lines));
            if let Err(mut error) = result {
                error.context.push(DiagnosticContext {
                    message: format!("included {target}"),
                    span: Some(include_span),
                });
                stack.pop();
                return Err(error);
            }
            for line in &mut lines[first_line..] {
                line.context.push(DiagnosticContext {
                    message: format!("included {target}"),
                    span: Some(span.clone()),
                });
            }
        } else if trimmed.starts_with('!') {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                format!("unsupported preprocessor directive: {trimmed}"),
            )
            .at(span));
        } else {
            lines.push(SourceLine {
                text: clean,
                span,
                context: Vec::new(),
            });
        }
    }
    stack.pop();
    if in_comment {
        return Err(
            Diagnostic::new(DiagnosticCode::Syntax, "unterminated block comment")
                .at(doc.span(doc.text.len(), doc.text.len())),
        );
    }
    Ok(())
}
