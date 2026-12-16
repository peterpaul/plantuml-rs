use crate::{Diagnostic, DiagnosticCode};
#[derive(Debug)]
pub(crate) struct Token {
    pub value: String,
    pub quoted: bool,
}
pub(crate) fn tokens(input: &str) -> Result<Vec<Token>, Diagnostic> {
    let mut chars = input.chars().peekable();
    let mut tokens = Vec::new();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if c == '"' {
            let mut value = String::new();
            let mut closed = false;
            while let Some(c) = chars.next() {
                if c == '"' {
                    closed = true;
                    break;
                }
                if c == '\\' {
                    let next = chars.next().ok_or_else(|| {
                        Diagnostic::new(DiagnosticCode::Syntax, "unfinished escape")
                    })?;
                    match next {
                        '"' | '\\' => value.push(next),
                        'n' => value.push('\n'),
                        _ => {
                            return Err(Diagnostic::new(
                                DiagnosticCode::UnsupportedFeature,
                                "unsupported string escape",
                            ));
                        }
                    }
                } else {
                    value.push(c);
                }
            }
            if !closed {
                return Err(Diagnostic::new(
                    DiagnosticCode::Syntax,
                    "unterminated quoted string",
                ));
            }
            tokens.push(Token {
                value,
                quoted: true,
            });
        } else {
            let mut value = String::from(c);
            while chars.peek().is_some_and(|c| !c.is_whitespace()) {
                value.push(chars.next().expect("peeked"));
            }
            tokens.push(Token {
                value,
                quoted: false,
            });
        }
    }
    Ok(tokens)
}
pub(crate) fn split_label(input: &str) -> (&str, &str) {
    let mut quote = false;
    let mut escape = false;
    for (i, c) in input.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if c == '\\' {
            escape = true;
            continue;
        }
        if c == '"' {
            quote = !quote;
        }
        if c == ':' && !quote {
            return (&input[..i], input[i + 1..].trim());
        }
    }
    (input, "")
}
pub(crate) fn declaration(input: &str) -> Result<(String, String), Diagnostic> {
    let t = tokens(input)?;
    match t.as_slice() {
        [name] if name.quoted => Ok((name.value.clone(), name.value.clone())),
        [name] if identifier(&name.value) => Ok((name.value.clone(), name.value.clone())),
        [name, as_token, alias] if as_token.value == "as" && identifier(&alias.value) => {
            Ok((alias.value.clone(), name.value.clone()))
        }
        _ => Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "unsupported declaration; expected name or \"display name\" as alias",
        )),
    }
}
/// Strict state/component declaration: `Id` or `"Display name" as Id`.
/// Reversed or doubly quoted forms change meaning upstream, so they are rejected.
pub(crate) fn display_declaration(input: &str) -> Result<(String, String), Diagnostic> {
    let t = tokens(input)?;
    match t.as_slice() {
        [name] if !name.quoted && identifier(&name.value) => {
            Ok((name.value.clone(), name.value.clone()))
        }
        [name, as_token, alias]
            if name.quoted
                && !as_token.quoted
                && as_token.value == "as"
                && !alias.quoted
                && identifier(&alias.value) =>
        {
            Ok((alias.value.clone(), name.value.clone()))
        }
        _ => Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "unsupported declaration; expected Id or \"Display name\" as Id",
        )),
    }
}
/// Splits one trailing `<<name>>` caption off a declaration. Returns the declaration without
/// it and the bare name. Only a trailing caption is recognized; a second caption is
/// `UnsupportedFeature` (one stereotype per declaration).
pub(crate) fn stereotype(input: &str) -> Result<(&str, Option<String>), Diagnostic> {
    let trimmed = input.trim_end();
    let Some(start) = trimmed.strip_suffix(">>").and_then(|_| trimmed.rfind("<<")) else {
        return Ok((input, None));
    };
    let head = trimmed[..start].trim_end();
    let name = trimmed[start + 2..trimmed.len() - 2].trim();
    if head.contains("<<") {
        return Err(Diagnostic::new(
            DiagnosticCode::UnsupportedFeature,
            "only one stereotype per declaration is supported",
        ));
    }
    if name.is_empty() || name.contains(['<', '>', '"', '{', '}']) {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "stereotype name must be non-empty and must not contain <, >, quotes or braces",
        ));
    }
    Ok((head, Some(name.into())))
}
pub(crate) fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || "_.$".contains(c))
}
/// Locate an arrow outside quoted identifiers, allowing arrows without spaces.
pub(crate) fn relation<'a>(input: &'a str, arrows: &[&str]) -> Option<(&'a str, &'a str, &'a str)> {
    let mut quote = false;
    let mut escaped = false;
    for (i, c) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' {
            escaped = true;
            continue;
        }
        if c == '"' {
            quote = !quote;
        }
        if !quote {
            for arrow in arrows {
                // Alphabetic decorations must not consume the end of an identifier (Foo--Bar).
                if arrow.starts_with('o')
                    && input[..i]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric() || "_.$".contains(c))
                {
                    continue;
                }
                if arrow_at(input, i, arrow) {
                    return Some((
                        input[..i].trim(),
                        &input[i..i + arrow.len()],
                        input[i + arrow.len()..].trim(),
                    ));
                }
            }
        }
    }
    None
}

/// Visit byte offsets outside quoted strings and `[...]` bracket scopes until `stop` accepts one.
/// Quotes inside brackets and brackets inside quotes are literal text.
fn scan_top_level(
    input: &str,
    stop: impl FnMut(usize) -> bool,
) -> Result<Option<usize>, Diagnostic> {
    scan_scoped(input, ('[', ']'), stop)
}
/// Like [`scan_top_level`] with a caller-chosen literal scope such as `(`...`)`.
fn scan_scoped(
    input: &str,
    (open, close): (char, char),
    mut stop: impl FnMut(usize) -> bool,
) -> Result<Option<usize>, Diagnostic> {
    let mut quote = false;
    let mut bracket = false;
    let mut escaped = false;
    for (i, c) in input.char_indices() {
        if quote {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quote = false;
            }
            continue;
        }
        if bracket {
            bracket = c != close;
            continue;
        }
        match c {
            '"' => quote = true,
            _ if c == open => bracket = true,
            _ if stop(i) => return Ok(Some(i)),
            _ => {}
        }
    }
    if quote {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "unterminated quoted string",
        ));
    }
    if bracket {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            format!("unterminated {open}...{close} expression"),
        ));
    }
    Ok(None)
}
/// Split `head : label` at the first colon outside quote and bracket scopes.
/// Scopes in the head must be closed; label text after the colon is literal.
pub(crate) fn split_label_scoped(input: &str) -> Result<(&str, &str), Diagnostic> {
    Ok(
        match scan_top_level(input, |i| input[i..].starts_with(':'))? {
            Some(i) => (&input[..i], input[i + 1..].trim()),
            None => (input, ""),
        },
    )
}
/// Locate the first listed operator outside quote and bracket scopes, allowing compact arrows.
pub(crate) fn scoped_relation<'a>(
    input: &'a str,
    arrows: &[&str],
) -> Result<Option<(&'a str, &'a str, &'a str)>, Diagnostic> {
    let mut found = None;
    scan_top_level(input, |i| {
        found = arrows.iter().find(|a| arrow_at(input, i, a)).copied();
        found.is_some()
    })
    .map(|index| {
        index.zip(found).map(|(i, arrow)| {
            (
                input[..i].trim(),
                &input[i..i + arrow.len()],
                input[i + arrow.len()..].trim(),
            )
        })
    })
}
/// [`split_label_scoped`] with parenthesized use-case names as the literal scope.
pub(crate) fn split_label_parens(input: &str) -> Result<(&str, &str), Diagnostic> {
    Ok(
        match scan_scoped(input, ('(', ')'), |i| input[i..].starts_with(':'))? {
            Some(i) => (&input[..i], input[i + 1..].trim()),
            None => (input, ""),
        },
    )
}
/// [`scoped_relation`] with parenthesized use-case names as the literal scope.
pub(crate) fn paren_relation<'a>(
    input: &'a str,
    arrows: &[&str],
) -> Result<Option<(&'a str, &'a str, &'a str)>, Diagnostic> {
    let mut found = None;
    scan_scoped(input, ('(', ')'), |i| {
        found = arrows.iter().find(|a| arrow_at(input, i, a)).copied();
        found.is_some()
    })
    .map(|index| {
        index.zip(found).map(|(i, arrow)| {
            (
                input[..i].trim(),
                &input[i..i + arrow.len()],
                input[i + arrow.len()..].trim(),
            )
        })
    })
}
/// The double-dash form that a single-dash link operator stands for. `A -> B` is the same
/// relation as `A --> B`; the same-rank placement hint PlantUML gives the single dash is not
/// applied, so the two render identically.
pub(crate) fn double_dash(arrow: &str) -> &str {
    match arrow {
        "->" => "-->",
        "<-" => "<--",
        "-" => "--",
        "<|-" => "<|--",
        "-|>" => "--|>",
        "*-" => "*--",
        "-*" => "--*",
        "o-" => "o--",
        "-o" => "--o",
        other => other,
    }
}
/// Whether `arrow` starts at byte `i`. A bare `-` is not taken when it opens a direction hint
/// such as `-up->` or `-left-`, so those keep their explicit diagnostics. `Foo-Bar` is a link.
fn arrow_at(input: &str, i: usize, arrow: &str) -> bool {
    if !input[i..].starts_with(arrow) {
        return false;
    }
    if arrow != "-" {
        return true;
    }
    let word = input[i + 1..]
        .split(char::is_whitespace)
        .next()
        .unwrap_or("");
    !(word.starts_with(|c: char| c.is_alphanumeric() || c == '_') && word.contains(['-', '<', '>']))
}
/// Component link operators, longest first at each position.
pub(crate) const COMPONENT_ARROWS: [&str; 9] =
    ["<--", "<..", "-->", "..>", "--", "..", "->", "<-", "-"];
pub(crate) fn component_relation(input: &str) -> Result<Option<(&str, &str, &str)>, Diagnostic> {
    scoped_relation(input, &COMPONENT_ARROWS)
}

/// A cumulative model budget, charged before each element is inserted.
pub(crate) struct ModelBudget {
    remaining: usize,
}
impl ModelBudget {
    pub(crate) fn new(remaining: usize) -> Self {
        Self { remaining }
    }
    pub(crate) fn charge(&mut self) -> Result<(), Diagnostic> {
        self.remaining = self.remaining.checked_sub(1).ok_or_else(|| {
            Diagnostic::new(
                DiagnosticCode::ResourceLimit,
                "model element limit exceeded",
            )
        })?;
        Ok(())
    }
}
/// Consumes a rank-direction statement for a graph family. Returns `Ok(false)` for any other
/// line. `left to right direction` and `top to bottom direction` set `slot` once per block;
/// a second direction statement is `Syntax`. The reversed directions are `UnsupportedFeature`.
pub(crate) fn direction_statement(
    slot: &mut Option<crate::GraphDirection>,
    text: &str,
) -> Result<bool, Diagnostic> {
    let direction = match text {
        "left to right direction" => crate::GraphDirection::LeftToRight,
        "top to bottom direction" => crate::GraphDirection::TopToBottom,
        "right to left direction" | "bottom to top direction" => {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                format!("unsupported direction {text:?}; use left to right or top to bottom"),
            ));
        }
        _ => return Ok(false),
    };
    if slot.is_some() {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "a diagram takes at most one direction statement",
        ));
    }
    *slot = Some(direction);
    Ok(true)
}
