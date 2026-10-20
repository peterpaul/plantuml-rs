//! Flat state-machine semantics: simple states, initial/final pseudostates and transitions.
use crate::{DiagnosticContext, SourceSpan};
#[derive(Debug)]
pub struct StateDiagram {
    pub nodes: Vec<StateNode>,
    pub transitions: Vec<StateTransition>,
}
#[derive(Debug)]
pub struct StateNode {
    /// Source alias of a simple state; pseudostates have none.
    pub alias: Option<String>,
    pub kind: StateNodeKind,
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
    /// Plain text; guards and actions are not interpreted.
    pub label: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
