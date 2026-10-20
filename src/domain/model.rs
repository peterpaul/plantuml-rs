use crate::{DiagnosticContext, SourceSpan};
#[derive(Debug)]
pub struct CompiledDiagram {
    pub name: Option<String>,
    pub title: Option<String>,
    pub model: Diagram,
}
#[derive(Debug)]
pub enum Diagram {
    Sequence(Sequence),
    Class(ClassDiagram),
}
#[derive(Debug)]
pub struct Participant {
    pub alias: String,
    pub label: String,
    pub actor: bool,
}
#[derive(Debug)]
pub struct Sequence {
    pub participants: Vec<Participant>,
    pub events: Vec<SequenceEvent>,
}
#[derive(Debug)]
pub struct SequenceEvent {
    pub kind: SequenceEventKind,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub enum SequenceEventKind {
    Message {
        from: usize,
        to: usize,
        dashed: bool,
        label: String,
    },
    Activate(usize),
    Deactivate(usize),
    Note {
        over: usize,
        label: String,
    },
    FragmentStart {
        kind: String,
        label: String,
    },
    Else(String),
    FragmentEnd,
}
#[derive(Debug)]
pub struct ClassDiagram {
    pub nodes: Vec<ClassNode>,
    pub relations: Vec<ClassRelation>,
}
#[derive(Debug)]
pub struct ClassNode {
    pub alias: String,
    pub label: String,
    pub interface: bool,
    pub members: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationKind {
    Association,
    Dependency,
    Inheritance,
    Realization,
}
#[derive(Debug)]
pub struct ClassRelation {
    pub from: usize,
    pub to: usize,
    pub kind: RelationKind,
    pub label: String,
}
