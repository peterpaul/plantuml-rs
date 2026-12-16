//! Flat use-case semantics: actors, use cases and their links.
use crate::{DiagnosticContext, GraphNote, SourceSpan};
#[derive(Debug)]
pub struct UseCaseDiagram {
    pub nodes: Vec<UseCaseNode>,
    pub links: Vec<UseCaseLink>,
    /// Rank direction from `left to right direction`; defaults to `TopToBottom`.
    pub direction: crate::GraphDirection,
    /// Notes on named nodes in source order; empty when the block has none.
    pub notes: Vec<GraphNote>,
    /// System boundaries from `rectangle Name {` blocks in source order; empty when none.
    ///
    /// New in the use-case-boundaries slice; struct literals must set this field.
    pub boundaries: Vec<UseCaseBoundary>,
}

/// A system boundary frame that contains use cases (`rectangle Name { ... }`).
///
/// Boundaries are flat: a boundary cannot nest in another, and actors are never members.
#[derive(Debug)]
pub struct UseCaseBoundary {
    pub alias: String,
    pub label: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub struct UseCaseNode {
    /// Symbol key: the explicit alias, or the decoded name of an unaliased `(Name)`.
    pub alias: String,
    pub label: String,
    pub kind: UseCaseNodeKind,
    /// Enclosing boundary in `UseCaseDiagram::boundaries`; `None` outside boundaries.
    ///
    /// New in the use-case-boundaries slice; struct literals must set this field.
    pub boundary: Option<usize>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseCaseNodeKind {
    Actor,
    UseCase,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseCaseLinkKind {
    /// Solid line without decorations.
    Association,
    /// Solid line with an arrowhead at `to`.
    Directed,
    /// Dashed line with an arrowhead at `to`.
    Dependency,
    /// Dashed line without decorations, such as `A .. B`.
    DashedUndirected,
    /// Child at `from`, parent at `to` with a hollow head; both endpoints share one kind.
    Generalization,
}
#[derive(Debug)]
pub struct UseCaseLink {
    pub from: usize,
    pub to: usize,
    pub kind: UseCaseLinkKind,
    /// Plain text; `include`/`extend` carry no inferred behavior.
    pub label: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
    /// Written as a reversed arrow, so `to` is the written left-hand name. Layout ranks the
    /// written left-hand name first; semantic direction stays `from -> to`. Crate-private hint:
    /// it is not part of the public model.
    pub(crate) reversed_arrow: bool,
}
