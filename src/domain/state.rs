//! Flat state-machine semantics: simple states, initial/final pseudostates and transitions.
use crate::{DiagnosticContext, GraphNote, SourceSpan};
#[derive(Debug)]
pub struct StateDiagram {
    pub nodes: Vec<StateNode>,
    pub transitions: Vec<StateTransition>,
    /// Rank direction from `left to right direction`; defaults to `TopToBottom`.
    pub direction: crate::GraphDirection,
    /// Notes on named nodes in source order; empty when the block has none.
    pub notes: Vec<GraphNote>,
    /// One-level composite states in source order; empty when the block has none.
    pub composites: Vec<StateComposite>,
}
/// A `state Id { ... }` container. Its children are the simple states whose
/// [`StateNode::composite`] names it; the composite itself is not a transition endpoint.
#[derive(Debug)]
pub struct StateComposite {
    /// Source alias.
    pub alias: String,
    /// Display label; equals the alias when none was declared.
    pub label: String,
    /// Index of the enclosing composite, or `None` at block level. Composites nest to at
    /// most 16 levels; a parent always has a smaller index.
    pub parent: Option<usize>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub struct StateNode {
    /// Source alias of a simple state; pseudostates have none.
    pub alias: Option<String>,
    pub kind: StateNodeKind,
    /// Index into [`StateDiagram::composites`] of the enclosing composite; `None` at block level.
    /// Only simple states belong to a composite in this version.
    pub composite: Option<usize>,
    /// Sequence number of the explicit declaration (`state ...`, a `<<choice>>` /
    /// `<<fork>>` / `<<join>>` / `<<end>>` declaration, or an `Id : description`)
    /// that made this node explicit, in declaration-statement order. `None` when
    /// the node was only ever mentioned by a transition — `[*]` pseudostates are
    /// always `None`. The dot-engine emitter uses it for the jar's two-pass node
    /// order (explicit declarations first, then implicit nodes in first-mention
    /// order); the orthogonal layout ignores it, so it does not affect
    /// default-mode output.
    pub declaration: Option<usize>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub enum StateNodeKind {
    Simple {
        label: String,
        descriptions: Vec<StateDescription>,
    },
    /// The block's `[*]` used as a transition source.
    Initial,
    /// The block's `[*]` used as a transition target.
    Final,
    /// `state Id <<choice>>`: a decision diamond with no label.
    Choice,
    /// `state Id <<fork>>`: a horizontal bar that splits one transition into several.
    Fork,
    /// `state Id <<join>>`: a horizontal bar that merges several transitions into one.
    Join,
    /// `state Id <<end>>`: a named end point drawn with the final ring. Has no outgoing transitions.
    End,
}
#[derive(Debug)]
pub struct StateDescription {
    pub text: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub struct StateTransition {
    pub from: usize,
    pub to: usize,
    /// The written arrow token. Both forms draw identically (a solid line with a
    /// filled head); they differ only in the dot-engine `minlen` rank hint.
    pub arrow: StateArrow,
    /// Plain text; guards and actions are not interpreted.
    pub label: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
/// The arrow written on a state transition. Added before 1.0 for the dot-engine
/// state backend; exhaustive matches must handle both variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StateArrow {
    /// `-->`, the standard transition; dot-engine emits `minlen=1`.
    #[default]
    Standard,
    /// `->`, a direct transition; dot-engine emits `minlen=0`.
    Direct,
}
