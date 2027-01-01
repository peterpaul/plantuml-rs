//! C4 architecture semantics: people, systems, containers and components inside nested
//! boundaries, with relations between elements or boundaries.
//!
//! The model is produced from the documented C4-PlantUML macro subset. The macro library is
//! never read or executed; the include only selects the vocabulary.
use crate::{DiagnosticContext, SourceSpan};

/// A C4 context, container or component diagram.
///
/// Invariants checked by validation: every `boundary`/`parent` index names an existing
/// boundary, parents precede their children (so boundaries form a tree), every relation
/// endpoint exists, and no relation joins a boundary to itself.
#[derive(Debug)]
pub struct C4Diagram {
    pub elements: Vec<C4Element>,
    pub boundaries: Vec<C4Boundary>,
    pub relations: Vec<C4Relation>,
    /// Whether `SHOW_LEGEND()` or `LAYOUT_WITH_LEGEND()` requested a legend.
    pub legend: bool,
    /// Whether the «…» element stereotype captions are hidden: `HIDE_STEREOTYPE()`
    /// or a legend macro (`SHOW_LEGEND`/`LAYOUT_WITH_LEGEND`), which the jar renders
    /// as `hide stereotype`. The orthogonal backend ignores it; the dot engine gates
    /// the caption lines on it.
    pub hide_stereotype: bool,
}

/// The abstraction level of an element; it selects the C4 palette entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum C4ElementKind {
    Person,
    System,
    Container,
    Component,
}

/// The drawn shape of an element (`Db` and `Queue` macro variants).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum C4Shape {
    Box,
    Database,
    Queue,
}

/// A person, system, container or component.
#[derive(Debug)]
pub struct C4Element {
    /// Unique across elements and boundaries.
    pub alias: String,
    pub kind: C4ElementKind,
    pub shape: C4Shape,
    /// Declared with an `_Ext` macro.
    pub external: bool,
    /// Decoded once while parsing.
    pub label: String,
    /// `$techn`; `None` when absent or empty.
    pub technology: Option<String>,
    /// `$descr`; `None` when absent or empty.
    pub description: Option<String>,
    /// Innermost enclosing boundary.
    pub boundary: Option<usize>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}

/// The macro that declared a boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C4BoundaryKind {
    Enterprise,
    System,
    Container,
    /// `Boundary(alias, label, $type)`: the type caption, empty when none was given.
    Generic(String),
}

/// A dashed boundary grouping elements and nested boundaries.
#[derive(Debug)]
pub struct C4Boundary {
    /// Unique across elements and boundaries.
    pub alias: String,
    pub kind: C4BoundaryKind,
    pub label: String,
    /// Enclosing boundary; always an index lower than this boundary's own index.
    pub parent: Option<usize>,
    /// svek entity id: this boundary's position (1-based) in the source declaration
    /// order across elements and boundaries. The dot engine names a boundary's edge
    /// attachment point node `za{entity_id}`.
    pub entity_id: usize,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}

/// A relation end: an element or a boundary index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C4Endpoint {
    Element(usize),
    Boundary(usize),
}

/// A layout hint from a directional or neighbor relation macro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C4Direction {
    Up,
    Down,
    Left,
    Right,
    Neighbor,
}

/// A relation, normalized so the arrowhead is at `to`.
#[derive(Debug)]
pub struct C4Relation {
    pub from: C4Endpoint,
    /// Normalized: `Rel_Back` and `Rel_Back_Neighbor` swap their endpoints.
    pub to: C4Endpoint,
    /// Whether the relation was written `Rel_Back`/`Rel_Back_Neighbor`: the endpoints
    /// above are swapped (the arrowhead sits at the written left-hand name). The dot
    /// engine reverses the DOT edge direction for these; the orthogonal backend ignores
    /// it (it already attaches the head to `to`).
    pub back: bool,
    /// `BiRel`: arrowheads at both ends.
    pub bidirectional: bool,
    pub label: String,
    /// `$techn`; `None` when absent or empty.
    pub technology: Option<String>,
    /// Positional `descr`, the fifth argument of `Rel_*` and `BiRel_*`; `None` when absent or
    /// empty. Drawn as a line below the technology.
    pub description: Option<String>,
    /// Accepted direction hint. The dot engine reads it for edge direction and
    /// `minlen`; the orthogonal backend keeps it for diagnostics only.
    pub hint: Option<C4Direction>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
