//! C4-PlantUML macro subset parsed natively into the C4 model.
//!
//! An allowlisted library include declares the C4 vocabulary; the library is never read or
//! executed. Each statement is one physical line: a macro call with positional or `$keyword`
//! arguments and an optional trailing `{`, a closing `}`, `title`, or the include itself.
//! Anything else is an explicit diagnostic.
use super::{
    blocks::{Block, SourceLine},
    presentation::{decode, decode_with},
    syntax::ModelBudget,
};
use crate::{
    C4Boundary, C4BoundaryKind, C4Diagram, C4Direction, C4Element, C4ElementKind, C4Endpoint,
    C4Relation, C4Shape, CompiledDiagram, Diagnostic, DiagnosticCode, Diagram,
};
use std::collections::BTreeMap;

fn unsupported(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::UnsupportedFeature, message)
}
fn syntax_error(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::Syntax, message)
}

/// A recognized C4-PlantUML library file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum C4Library {
    Core,
    Context,
    Container,
    Component,
    Deployment,
    Dynamic,
    Sequence,
}
const LIBRARIES: [(&str, C4Library); 7] = [
    ("C4", C4Library::Core),
    ("C4_Context", C4Library::Context),
    ("C4_Container", C4Library::Container),
    ("C4_Component", C4Library::Component),
    ("C4_Deployment", C4Library::Deployment),
    ("C4_Dynamic", C4Library::Dynamic),
    ("C4_Sequence", C4Library::Sequence),
];
const RAW_URL: &str = "https://raw.githubusercontent.com/plantuml-stdlib/C4-PlantUML/";
impl C4Library {
    fn file(self) -> &'static str {
        LIBRARIES
            .iter()
            .find(|(_, l)| *l == self)
            .map_or("C4", |(f, _)| f)
    }
    /// Supported vocabulary level: each library includes the previous one.
    fn level(self) -> Option<u8> {
        match self {
            Self::Context => Some(1),
            Self::Container => Some(2),
            Self::Component => Some(3),
            _ => None,
        }
    }
    /// The library named by an include target: `<C4/Name>` or `<C4/Name.puml>`, or the
    /// raw GitHub URL of `Name.puml` at a tag or branch made of `[A-Za-z0-9._-]`.
    pub(crate) fn from_target(target: &str) -> Option<Self> {
        let name = if let Some(rest) = target.strip_prefix("<C4/") {
            let name = rest.strip_suffix('>')?;
            name.strip_suffix(".puml").unwrap_or(name)
        } else {
            let (reference, file) = target.strip_prefix(RAW_URL)?.split_once('/')?;
            let valid = !reference.is_empty()
                && !reference.chars().all(|c| c == '.')
                && reference
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
            if !valid {
                return None;
            }
            file.strip_suffix(".puml")?
        };
        LIBRARIES.iter().find(|(f, _)| *f == name).map(|(_, l)| *l)
    }
}
/// The target of an `!include` or `!includeurl` directive line.
pub(crate) fn include_target(text: &str) -> Option<&str> {
    let rest = text
        .strip_prefix("!includeurl")
        .or_else(|| text.strip_prefix("!include"))?;
    rest.starts_with(char::is_whitespace)
        .then(|| rest.trim().trim_matches('"'))
}
/// An allowlisted C4 library include line.
pub(crate) fn include_library(text: &str) -> Option<C4Library> {
    include_target(text).and_then(C4Library::from_target)
}
/// `Name(` at the start of a statement, with an identifier name directly before the parenthesis.
fn call_name(text: &str) -> Option<(&str, &str)> {
    let first = text.chars().next()?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    text[end..]
        .strip_prefix('(')
        .map(|rest| (&text[..end], rest))
}
/// Whether a statement has the shape of a macro call; used to keep call arguments literal
/// during family selection.
pub(crate) fn is_call(text: &str) -> bool {
    call_name(text).is_some()
}

struct Arg {
    name: Option<String>,
    value: String,
}
struct Call<'a> {
    name: &'a str,
    args: Vec<Arg>,
    /// A trailing `{` opens a boundary body.
    open: bool,
}
/// A quoted argument after its opening quote. The closing quote is the first unescaped `"`; the
/// raw text is then decoded once by the shared presentation decoder, with `\"` also allowed.
fn quoted(rest: &str) -> Result<(String, &str), Diagnostic> {
    let mut chars = rest.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Ok((decode_with(&rest[..i], true), &rest[i + 1..])),
            // The escaped character never closes the string; unknown escapes stay literal.
            '\\' => {
                chars.next();
            }
            _ => {}
        }
    }
    Err(syntax_error("unterminated quoted string"))
}
/// An unquoted argument up to the next `,` or `)`, decoded once.
fn bare(rest: &str) -> Result<(String, &str), Diagnostic> {
    let end = rest
        .find([',', ')'])
        .ok_or_else(|| syntax_error("missing ) after macro arguments"))?;
    let raw = rest[..end].trim();
    if raw.starts_with(['$', '%']) {
        return Err(unsupported(format!(
            "variables and builtin functions ({raw}) are not supported in C4 arguments"
        )));
    }
    if raw.contains('"') {
        return Err(syntax_error(format!("unexpected quote in argument {raw}")));
    }
    Ok((decode(raw), &rest[end..]))
}
fn parse_call(text: &str) -> Result<Call<'_>, Diagnostic> {
    let (name, mut rest) = call_name(text).expect("caller checked the call shape");
    let mut args = Vec::new();
    rest = rest.trim_start();
    if let Some(after) = rest.strip_prefix(')') {
        rest = after;
    } else {
        loop {
            rest = rest.trim_start();
            let mut keyword = None;
            if let Some(after) = rest.strip_prefix('$') {
                let len = after
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(after.len());
                if let Some(value) = after[len..].trim_start().strip_prefix('=')
                    && len > 0
                {
                    keyword = Some(after[..len].to_owned());
                    rest = value.trim_start();
                }
            }
            let (value, after) = match rest.strip_prefix('"') {
                Some(after) => quoted(after)?,
                None => bare(rest)?,
            };
            args.push(Arg {
                name: keyword,
                value,
            });
            rest = after.trim_start();
            match rest.chars().next() {
                Some(',') => rest = &rest[1..],
                Some(')') => {
                    rest = &rest[1..];
                    break;
                }
                None => return Err(syntax_error("missing ) after macro arguments")),
                Some(other) => {
                    return Err(syntax_error(format!(
                        "expected , or ) in {name} arguments, found {other:?}"
                    )));
                }
            }
        }
    }
    let open = match rest.trim() {
        "" => false,
        "{" => true,
        tail => {
            return Err(syntax_error(format!(
                "unexpected text after {name}(...): {tail}"
            )));
        }
    };
    Ok(Call { name, args, open })
}

/// Parameter names in C4-PlantUML v2.13.0 order. The first `supported` are implemented;
/// the rest must be absent or empty.
struct Signature {
    params: &'static [&'static str],
    supported: usize,
    required: usize,
}
const PERSON: Signature = Signature {
    params: &["alias", "label", "descr", "sprite", "tags", "link", "type"],
    supported: 3,
    required: 2,
};
const SYSTEM: Signature = Signature {
    params: &[
        "alias",
        "label",
        "descr",
        "sprite",
        "tags",
        "link",
        "type",
        "baseShape",
    ],
    supported: 3,
    required: 2,
};
const TECHNICAL: Signature = Signature {
    params: &[
        "alias",
        "label",
        "techn",
        "descr",
        "sprite",
        "tags",
        "link",
        "baseShape",
    ],
    supported: 4,
    required: 2,
};
const BOUNDARY: Signature = Signature {
    params: &["alias", "label", "tags", "link", "descr"],
    supported: 2,
    required: 2,
};
const GENERIC_BOUNDARY: Signature = Signature {
    params: &["alias", "label", "type", "tags", "link", "descr"],
    supported: 3,
    required: 2,
};
const RELATION: Signature = Signature {
    params: &[
        "from", "to", "label", "techn", "descr", "sprite", "tags", "link",
    ],
    supported: 5,
    required: 3,
};
const NONE: Signature = Signature {
    params: &[],
    supported: 0,
    required: 0,
};
impl Signature {
    /// Bind arguments to the supported parameters, `""` for absent ones.
    fn bind(&self, call: Call<'_>) -> Result<Vec<String>, Diagnostic> {
        let name = call.name;
        if self.params.is_empty() && !call.args.is_empty() {
            return Err(unsupported(format!("{name} arguments are not supported")));
        }
        let mut values: Vec<Option<String>> = vec![None; self.params.len()];
        let mut keywords = false;
        for (index, arg) in call.args.into_iter().enumerate() {
            let slot = match &arg.name {
                None if keywords => {
                    return Err(syntax_error(format!(
                        "positional argument after a keyword argument in {name}"
                    )));
                }
                None if index >= self.params.len() => {
                    return Err(syntax_error(format!(
                        "{name} takes at most {} arguments",
                        self.params.len()
                    )));
                }
                None => index,
                Some(keyword) => {
                    keywords = true;
                    self.params
                        .iter()
                        .position(|p| p == keyword)
                        .ok_or_else(|| {
                            unsupported(format!("argument ${keyword} of {name} is not supported"))
                        })?
                }
            };
            if values[slot].is_some() {
                return Err(syntax_error(format!(
                    "argument ${} of {name} is given twice",
                    self.params[slot]
                )));
            }
            values[slot] = Some(arg.value);
        }
        for (param, value) in self.params.iter().zip(&values).skip(self.supported) {
            if value.as_ref().is_some_and(|v| !v.is_empty()) {
                return Err(unsupported(format!(
                    "argument ${param} of {name} is not supported"
                )));
            }
        }
        for (param, value) in self.params.iter().zip(&values).take(self.required) {
            if value.is_none() {
                return Err(syntax_error(format!("{name} requires ${param}")));
            }
        }
        values.truncate(self.supported);
        Ok(values.into_iter().map(Option::unwrap_or_default).collect())
    }
}

enum Macro {
    Element(C4ElementKind, C4Shape, bool),
    Boundary(Option<C4BoundaryKind>),
    Relation {
        back: bool,
        bidirectional: bool,
        hint: Option<C4Direction>,
    },
    Legend,
    /// `HIDE_STEREOTYPE()`: hides the «…» element stereotype captions.
    HideStereotype,
    /// Accepted with no effect: the default layout.
    Default,
}
/// The supported macro and the library level that defines it.
fn lookup(name: &str) -> Option<(Macro, u8)> {
    use C4ElementKind::*;
    match name {
        "SHOW_LEGEND" | "LAYOUT_WITH_LEGEND" => return Some((Macro::Legend, 1)),
        "HIDE_STEREOTYPE" => return Some((Macro::HideStereotype, 1)),
        "LAYOUT_TOP_DOWN" => return Some((Macro::Default, 1)),
        "Enterprise_Boundary" => {
            return Some((Macro::Boundary(Some(C4BoundaryKind::Enterprise)), 1));
        }
        "System_Boundary" => return Some((Macro::Boundary(Some(C4BoundaryKind::System)), 1)),
        "Container_Boundary" => {
            return Some((Macro::Boundary(Some(C4BoundaryKind::Container)), 2));
        }
        "Boundary" => return Some((Macro::Boundary(None), 1)),
        _ => {}
    }
    if let Some(relation) = relation_macro(name) {
        return Some((relation, 1));
    }
    let (base, external) = match name.strip_suffix("_Ext") {
        Some(base) => (base, true),
        None => (name, false),
    };
    let (kind, rest, level) = [
        ("Person", Person, 1),
        ("System", System, 1),
        ("Container", Container, 2),
        ("Component", Component, 3),
    ]
    .into_iter()
    .find_map(|(prefix, kind, level)| base.strip_prefix(prefix).map(|r| (kind, r, level)))?;
    let shape = match rest {
        "" => C4Shape::Box,
        "Db" if kind != Person => C4Shape::Database,
        "Queue" if kind != Person => C4Shape::Queue,
        _ => return None,
    };
    Some((Macro::Element(kind, shape, external), level))
}
fn relation_macro(name: &str) -> Option<Macro> {
    let (rest, bidirectional) = match name.strip_prefix("BiRel") {
        Some(rest) => (rest, true),
        None => (name.strip_prefix("Rel")?, false),
    };
    let (back, hint) = match rest {
        "" => (false, None),
        "_Back" if !bidirectional => (true, None),
        "_Neighbor" => (false, Some(C4Direction::Neighbor)),
        "_Back_Neighbor" if !bidirectional => (true, Some(C4Direction::Neighbor)),
        "_U" | "_Up" => (false, Some(C4Direction::Up)),
        "_D" | "_Down" => (false, Some(C4Direction::Down)),
        "_L" | "_Left" => (false, Some(C4Direction::Left)),
        "_R" | "_Right" => (false, Some(C4Direction::Right)),
        _ => return None,
    };
    Some(Macro::Relation {
        back,
        bidirectional,
        hint,
    })
}

struct PendingRelation {
    from: String,
    to: String,
    back: bool,
    bidirectional: bool,
    label: String,
    technology: Option<String>,
    description: Option<String>,
    hint: Option<C4Direction>,
    line: SourceLine,
}
struct Builder {
    elements: Vec<C4Element>,
    boundaries: Vec<C4Boundary>,
    relations: Vec<PendingRelation>,
    aliases: BTreeMap<String, C4Endpoint>,
    /// Open boundaries, innermost last.
    open: Vec<usize>,
    level: Option<u8>,
    legend: bool,
    hide_stereotype: bool,
    budget: ModelBudget,
}
fn optional(value: String) -> Option<String> {
    (!value.is_empty()).then_some(value)
}
fn valid_alias(alias: &str) -> Result<(), Diagnostic> {
    if !alias.is_empty() && alias.chars().all(|c| c.is_alphanumeric() || c == '_') {
        Ok(())
    } else {
        Err(syntax_error(format!("invalid C4 alias {alias:?}")))
    }
}
impl Builder {
    fn declare(&mut self, alias: &str, endpoint: C4Endpoint) -> Result<(), Diagnostic> {
        valid_alias(alias)?;
        if self.aliases.contains_key(alias) {
            return Err(Diagnostic::new(
                DiagnosticCode::DuplicateAlias,
                format!("duplicate C4 alias {alias}"),
            ));
        }
        self.budget.charge()?;
        self.aliases.insert(alias.to_owned(), endpoint);
        Ok(())
    }
    fn include(&mut self, library: C4Library) -> Result<(), Diagnostic> {
        let level = library.level().ok_or_else(|| {
            unsupported(format!(
                "C4 library {} is not supported; use C4_Context, C4_Container or C4_Component",
                library.file()
            ))
        })?;
        self.level = self.level.max(Some(level));
        Ok(())
    }
    fn call(&mut self, text: &str, line: &SourceLine) -> Result<(), Diagnostic> {
        let (name, _) = call_name(text).expect("caller checked the call shape");
        let (kind, level) =
            lookup(name).ok_or_else(|| unsupported(format!("C4 macro {name} is not supported")))?;
        match self.level {
            None => {
                return Err(syntax_error(format!(
                    "C4 macro {name} is used before the C4 library include"
                )));
            }
            Some(current) if current < level => {
                let file = [
                    C4Library::Context,
                    C4Library::Container,
                    C4Library::Component,
                ][usize::from(level) - 1]
                    .file();
                return Err(syntax_error(format!(
                    "C4 macro {name} requires !include <C4/{file}>"
                )));
            }
            Some(_) => {}
        }
        let call = parse_call(text)?;
        if call.open && !matches!(kind, Macro::Boundary(_)) {
            return Err(unsupported(format!(
                "{name} cannot contain nested elements; use a boundary macro"
            )));
        }
        let open = call.open;
        match kind {
            Macro::Legend => {
                NONE.bind(call)?;
                self.legend = true;
                self.hide_stereotype = true;
            }
            Macro::HideStereotype => {
                NONE.bind(call)?;
                self.hide_stereotype = true;
            }
            Macro::Default => {
                NONE.bind(call)?;
            }
            Macro::Element(kind, shape, external) => {
                let signature = match kind {
                    C4ElementKind::Person => &PERSON,
                    C4ElementKind::System => &SYSTEM,
                    _ => &TECHNICAL,
                };
                let mut values = signature.bind(call)?.into_iter();
                let alias = values.next().unwrap_or_default();
                let label = values.next().unwrap_or_default();
                let (technology, description) = if signature.supported == 4 {
                    (values.next().and_then(optional), values.next())
                } else {
                    (None, values.next())
                };
                self.declare(&alias, C4Endpoint::Element(self.elements.len()))?;
                self.elements.push(C4Element {
                    alias,
                    kind,
                    shape,
                    external,
                    label,
                    technology,
                    description: description.and_then(optional),
                    boundary: self.open.last().copied(),
                    span: line.span.clone(),
                    context: line.context.clone(),
                });
            }
            Macro::Boundary(kind) => {
                let signature = if kind.is_some() {
                    &BOUNDARY
                } else {
                    &GENERIC_BOUNDARY
                };
                let mut values = signature.bind(call)?.into_iter();
                let alias = values.next().unwrap_or_default();
                let label = values.next().unwrap_or_default();
                let kind = kind
                    .unwrap_or_else(|| C4BoundaryKind::Generic(values.next().unwrap_or_default()));
                let index = self.boundaries.len();
                self.declare(&alias, C4Endpoint::Boundary(index))?;
                let entity_id = self.elements.len() + self.boundaries.len() + 1;
                self.boundaries.push(C4Boundary {
                    alias,
                    kind,
                    label,
                    parent: self.open.last().copied(),
                    entity_id,
                    span: line.span.clone(),
                    context: line.context.clone(),
                });
                if open {
                    self.open.push(index);
                }
            }
            Macro::Relation {
                back,
                bidirectional,
                hint,
            } => {
                if call
                    .args
                    .iter()
                    .any(|arg| arg.name.as_deref() == Some("descr"))
                {
                    return Err(unsupported(format!(
                        "argument $descr of {name} is not supported; use the fifth positional argument"
                    )));
                }
                let mut values = RELATION.bind(call)?.into_iter();
                let mut next = || values.next().unwrap_or_default();
                let (from, to, label, technology, description) =
                    (next(), next(), next(), next(), next());
                valid_alias(&from)?;
                valid_alias(&to)?;
                // Charged while buffering, before aliases resolve.
                self.budget.charge()?;
                self.relations.push(PendingRelation {
                    from,
                    to,
                    back,
                    bidirectional,
                    label,
                    technology: optional(technology),
                    description: optional(description),
                    hint,
                    line: line.clone(),
                });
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
        if text.starts_with('!') {
            let library = include_library(text)
                .ok_or_else(|| unsupported(format!("unsupported directive: {text}")))?;
            return self.include(library);
        }
        if text == "}" {
            return self
                .open
                .pop()
                .map(drop)
                .ok_or_else(|| syntax_error("unbalanced } without an open boundary"));
        }
        if text.starts_with('{') {
            return Err(syntax_error("unbalanced { without a boundary macro"));
        }
        if let Some(label) = text.strip_prefix("title ") {
            if title.is_some() {
                return Err(syntax_error("duplicate title"));
            }
            *title = Some(label.trim().into());
            return Ok(());
        }
        if is_call(text) {
            return self.call(text, line);
        }
        Err(unsupported(format!(
            "unsupported statement in C4 diagram: {text}"
        )))
    }
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut build = Builder {
        elements: Vec::new(),
        boundaries: Vec::new(),
        relations: Vec::new(),
        aliases: BTreeMap::new(),
        open: Vec::new(),
        level: None,
        legend: false,
        hide_stereotype: false,
        budget: ModelBudget::new(remaining),
    };
    let mut title = None;
    for line in &block.lines {
        build
            .statement(line.text.trim(), line, &mut title)
            .map_err(|e| line.error(e.code, e.message))?;
    }
    if let Some(&index) = build.open.last() {
        let boundary = &build.boundaries[index];
        let mut error = syntax_error(format!("boundary {} is not closed with }}", boundary.alias))
            .at(boundary.span.clone());
        error.context = boundary.context.clone();
        return Err(error);
    }
    // Relations may name aliases declared after them.
    let mut relations = Vec::with_capacity(build.relations.len());
    for pending in build.relations {
        let resolve = |alias: &str| {
            build.aliases.get(alias).copied().ok_or_else(|| {
                pending.line.error(
                    DiagnosticCode::UnknownIdentifier,
                    format!("unknown C4 alias {alias}"),
                )
            })
        };
        let (a, b) = (resolve(&pending.from)?, resolve(&pending.to)?);
        let (from, to) = if pending.back { (b, a) } else { (a, b) };
        relations.push(C4Relation {
            from,
            to,
            back: pending.back,
            bidirectional: pending.bidirectional,
            label: pending.label,
            technology: pending.technology,
            description: pending.description,
            hint: pending.hint,
            span: pending.line.span,
            context: pending.line.context,
        });
    }
    Ok(CompiledDiagram {
        presentation: crate::Presentation::default(),
        name: block.name,
        title,
        model: Diagram::C4(C4Diagram {
            elements: build.elements,
            boundaries: build.boundaries,
            relations,
            legend: build.legend,
            hide_stereotype: build.hide_stereotype,
        }),
    })
}
fn item_error(
    code: DiagnosticCode,
    message: &str,
    span: &crate::SourceSpan,
    context: &[crate::DiagnosticContext],
) -> Diagnostic {
    let mut error = Diagnostic::new(code, message).at(span.clone());
    error.context = context.to_vec();
    error
}
/// Model invariants for public or adapter-built models.
pub(crate) fn validate(diagram: &C4Diagram) -> Result<(), Diagnostic> {
    let unknown = DiagnosticCode::UnknownIdentifier;
    for (index, b) in diagram.boundaries.iter().enumerate() {
        if b.parent.is_some_and(|parent| parent >= index) {
            return Err(item_error(
                unknown,
                "C4 boundary parent does not name an earlier boundary",
                &b.span,
                &b.context,
            ));
        }
    }
    for e in &diagram.elements {
        if e.boundary.is_some_and(|b| b >= diagram.boundaries.len()) {
            return Err(item_error(
                unknown,
                "C4 element boundary does not name a boundary",
                &e.span,
                &e.context,
            ));
        }
    }
    for r in &diagram.relations {
        for end in [r.from, r.to] {
            let exists = match end {
                C4Endpoint::Element(i) => i < diagram.elements.len(),
                C4Endpoint::Boundary(i) => i < diagram.boundaries.len(),
            };
            if !exists {
                return Err(item_error(
                    unknown,
                    "C4 relation endpoint does not name an element or boundary",
                    &r.span,
                    &r.context,
                ));
            }
        }
        if r.from == r.to && matches!(r.from, C4Endpoint::Boundary(_)) {
            return Err(item_error(
                DiagnosticCode::UnsupportedFeature,
                "a C4 relation from a boundary to itself is not supported",
                &r.span,
                &r.context,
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
    fn context() -> Vec<crate::DiagnosticContext> {
        vec![crate::DiagnosticContext {
            message: "included".into(),
            span: None,
        }]
    }
    fn element(boundary: Option<usize>) -> C4Element {
        C4Element {
            alias: "e".into(),
            kind: C4ElementKind::System,
            shape: C4Shape::Box,
            external: false,
            label: "E".into(),
            technology: None,
            description: None,
            boundary,
            span: span(),
            context: context(),
        }
    }
    fn boundary(parent: Option<usize>) -> C4Boundary {
        C4Boundary {
            alias: "b".into(),
            kind: C4BoundaryKind::System,
            label: "B".into(),
            parent,
            entity_id: 1,
            span: span(),
            context: context(),
        }
    }
    fn relation(from: C4Endpoint, to: C4Endpoint) -> C4Relation {
        C4Relation {
            from,
            to,
            back: false,
            bidirectional: false,
            label: String::new(),
            technology: None,
            description: None,
            hint: None,
            span: span(),
            context: context(),
        }
    }
    fn diagram(
        elements: Vec<C4Element>,
        boundaries: Vec<C4Boundary>,
        relations: Vec<C4Relation>,
    ) -> C4Diagram {
        C4Diagram {
            elements,
            boundaries,
            relations,
            legend: false,
            hide_stereotype: false,
        }
    }
    #[test]
    fn c4_model_indexes_are_validated() {
        use C4Endpoint::*;
        let valid = diagram(
            vec![element(Some(1))],
            vec![boundary(None), boundary(Some(0))],
            vec![
                relation(Element(0), Boundary(1)),
                relation(Boundary(0), Boundary(1)),
                relation(Boundary(1), Boundary(0)),
                relation(Element(0), Element(0)),
            ],
        );
        assert!(validate(&valid).is_ok());
        let cases = [
            diagram(vec![element(Some(1))], vec![boundary(None)], Vec::new()),
            diagram(Vec::new(), vec![boundary(Some(0))], Vec::new()),
            diagram(
                Vec::new(),
                vec![boundary(Some(1)), boundary(None)],
                Vec::new(),
            ),
            diagram(
                vec![element(None)],
                Vec::new(),
                vec![relation(Element(0), Element(1))],
            ),
            diagram(
                vec![element(None)],
                Vec::new(),
                vec![relation(Boundary(0), Element(0))],
            ),
        ];
        for model in cases {
            let error = validate(&model).unwrap_err();
            assert_eq!(error.code, DiagnosticCode::UnknownIdentifier, "{error}");
            assert_eq!(error.context.len(), 1);
            assert!(error.span.is_some());
        }
        let model = diagram(
            Vec::new(),
            vec![boundary(None)],
            vec![relation(Boundary(0), Boundary(0))],
        );
        let error = validate(&model).unwrap_err();
        assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
        assert_eq!(error.context.len(), 1);
    }
    #[test]
    fn library_targets_follow_the_allowlist() {
        assert_eq!(
            C4Library::from_target("<C4/C4_Container.puml>"),
            Some(C4Library::Container)
        );
        assert_eq!(C4Library::from_target("<C4/C4>"), Some(C4Library::Core));
        assert_eq!(C4Library::from_target("<C4/C4_Container.puml.puml>"), None);
        assert_eq!(include_target("!include_many <C4/C4>"), None);
        assert_eq!(include_target("!includeurl\t\"x\""), Some("x"));
    }
}
