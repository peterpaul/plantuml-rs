//! Object-instance semantics: named objects with literal fields and structural links.
use crate::{DiagnosticContext, SourceSpan};
#[derive(Debug)]
pub struct ObjectDiagram {
    pub nodes: Vec<ObjectNode>,
    pub links: Vec<ObjectLink>,
}
#[derive(Debug)]
pub struct ObjectNode {
    pub alias: String,
    pub label: String,
    /// Single `<<name>>` caption text without the guillemets; `None` when absent.
    pub stereotype: Option<String>,
    /// Plain field lines in source order; never evaluated.
    pub fields: Vec<ObjectField>,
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
}
