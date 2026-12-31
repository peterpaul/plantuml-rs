//! Flat component semantics: named components and their links.
use crate::{DiagnosticContext, GraphNote, SourceSpan};
#[derive(Debug)]
pub struct ComponentDiagram {
    pub nodes: Vec<ComponentNode>,
    pub links: Vec<ComponentLink>,
    /// Rank direction from `left to right direction`; defaults to `TopToBottom`.
    pub direction: crate::GraphDirection,
    /// Notes on named nodes in source order; empty when the block has none.
    pub notes: Vec<GraphNote>,
    /// Packages from `package Name {` blocks in source order; empty when none.
    ///
    /// New in the component-packages slice; struct literals must set this field.
    pub packages: Vec<ComponentPackage>,
}

/// A package frame that contains components and interfaces (`package Name { ... }`).
///
/// Packages are flat: a package cannot nest in another.
#[derive(Debug)]
pub struct ComponentPackage {
    pub alias: String,
    pub label: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub struct ComponentNode {
    /// Symbol key: the explicit alias, or the decoded label of an unaliased bracket component.
    pub alias: String,
    pub label: String,
    /// Single `<<name>>` caption text without the guillemets; `None` when absent.
    pub stereotype: Option<String>,
    /// Declaration form: a box component or a lollipop interface. Added in slice 21; exhaustive
    /// matches on this field and struct literals of `ComponentNode` must name it.
    pub kind: ComponentNodeKind,
    /// Enclosing package in `ComponentDiagram::packages`; `None` outside packages.
    ///
    /// New in the component-packages slice; struct literals must set this field.
    pub package: Option<usize>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}

/// Kind of a component-diagram node.
///
/// `Interface` is a lollipop declared by `interface Id` or `() Id`; it is drawn as a circle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ComponentNodeKind {
    #[default]
    Component,
    Interface,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ComponentLinkKind {
    /// Solid line with an arrowhead at `to`.
    Directed,
    /// Dashed line with an arrowhead at `to`.
    Dependency,
    Undirected,
    DashedUndirected,
}
#[derive(Debug)]
pub struct ComponentLink {
    /// Endpoints after normalizing reversed arrows; the arrowhead, if any, is at `to`.
    pub from: usize,
    pub to: usize,
    pub kind: ComponentLinkKind,
    pub label: String,
    /// The arrow was written in a reversed form (`<--`, `<..`), so `to` is the written
    /// left-hand name. Semantic direction stays `from -> to`; the dot-engine backend
    /// ranks the written left-hand name first. Added for PlantUML-compatible rank
    /// order: exhaustive struct literals must set it.
    pub reversed_arrow: bool,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
