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
                if input[i..].starts_with(arrow) {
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
