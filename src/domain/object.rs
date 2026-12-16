//! Object-instance semantics: named objects with literal fields and structural links.
use crate::{DiagnosticContext, GraphNote, SourceSpan};
#[derive(Debug)]
pub struct ObjectDiagram {
    pub nodes: Vec<ObjectNode>,
    pub links: Vec<ObjectLink>,
    /// Rank direction from `left to right direction`; defaults to `TopToBottom`.
    pub direction: crate::GraphDirection,
    /// Notes on named nodes in source order; empty when the block has none.
    pub notes: Vec<GraphNote>,
}
#[derive(Debug)]
pub struct ObjectNode {
    pub alias: String,
    pub label: String,
    /// Single `<<name>>` caption text without the guillemets; `None` when absent.
    pub stereotype: Option<String>,
    /// Plain field lines in source order; never evaluated.
    pub fields: Vec<ObjectField>,
    /// Whether this node is an ordinary object or a `map` with key/value entries.
    pub kind: ObjectNodeKind,
    /// Map rows in source order; empty for ordinary objects.
    pub entries: Vec<MapEntry>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}

/// Declaration kind of an object-diagram node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectNodeKind {
    /// `object Name` with literal field lines.
    #[default]
    Object,
    /// `map Name` with `key => value` rows shown as a two-column table.
    Map,
}

/// One `key => value` row of a map. Text is literal and never evaluated; a blank body line
/// is kept as an entry with empty key and value.
#[derive(Debug)]
pub struct MapEntry {
    pub key: String,
    pub value: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub struct ObjectField {
    pub text: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectLinkKind {
    /// Solid line without decorations.
    Association,
    /// Solid line with an arrowhead at `to`.
    Directed,
    /// Dashed line with an arrowhead at `to`.
    Dependency,
    /// Dashed line without decorations.
    DashedAssociation,
    /// Hollow diamond at the owner `from`.
    Aggregation,
    /// Filled diamond at the owner `from`.
    Composition,
}
#[derive(Debug)]
pub struct ObjectLink {
    /// Endpoints after normalizing reversed arrows and diamond ownership.
    pub from: usize,
    pub to: usize,
    pub kind: ObjectLinkKind,
    pub label: String,
    pub from_cardinality: Option<String>,
    pub to_cardinality: Option<String>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
    /// Written as a reversed arrow, so `to` is the written left-hand name. Layout ranks the
    /// written left-hand name first; semantic direction stays `from -> to`. Crate-private hint:
    /// it is not part of the public model.
    pub(crate) reversed_arrow: bool,
}
