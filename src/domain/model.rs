pub use super::c4::*;
pub use super::component::*;
pub use super::object::*;
pub use super::state::*;
pub use super::usecase::*;
use crate::{DiagnosticContext, SourceSpan};
#[derive(Debug)]
pub struct CompiledDiagram {
    pub presentation: crate::Presentation,
    pub name: Option<String>,
    pub title: Option<String>,
    pub model: Diagram,
}
/// The semantic model of one diagram, by family.
///
/// New families are added as new variants before 1.0. The enum is not `#[non_exhaustive]`,
/// so code that matches it exhaustively must add an arm (or a wildcard) for each new variant,
/// such as [`Diagram::C4`].
#[derive(Debug)]
pub enum Diagram {
    Sequence(Sequence),
    Class(ClassDiagram),
    MindMap(MindMap),
    Activity(Activity),
    State(StateDiagram),
    Component(ComponentDiagram),
    Object(ObjectDiagram),
    UseCase(UseCaseDiagram),
    /// C4 context, container and component diagrams selected by a C4-PlantUML library
    /// include. Added before 1.0; exhaustive matches on [`Diagram`] need a new arm.
    C4(C4Diagram),
}
/// Sequence participant glyph. `Plain` is a box; `Actor` a stick figure; the others are boxes
/// with a glyph inside the header. Added before 1.0; exhaustive matches on [`ParticipantKind`]
/// need an arm per variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticipantKind {
    Plain,
    Actor,
    Database,
    Entity,
    Control,
    Boundary,
    Queue,
    Collections,
}
#[derive(Debug)]
pub struct Participant {
    pub alias: String,
    pub label: String,
    /// Kept for compatibility; always `kind == ParticipantKind::Actor`.
    pub actor: bool,
    /// Header glyph kind; `actor` is derived from it.
    pub kind: ParticipantKind,
}
#[derive(Debug)]
pub struct Sequence {
    pub participants: Vec<Participant>,
    pub events: Vec<SequenceEvent>,
    /// `box ... end box` groups in declaration order; their participants are contiguous.
    pub groups: Vec<ParticipantGroup>,
}
/// A `box "Title" ... end box` around participants `first..=last`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantGroup {
    pub title: String,
    pub first: usize,
    pub last: usize,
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
        number: Option<u64>,
        /// `&` prefix: drawn on the row of the preceding message.
        parallel: bool,
    },
    Activate(usize),
    Deactivate(usize),
    Note {
        over: usize,
        label: String,
    },
    /// `note left of A` / `note right of A`: a box beside one lifeline.
    SideNote {
        over: usize,
        right: bool,
        label: String,
    },
    /// `note over A, B`: a box spanning the lifelines of two participants.
    SpanNote {
        first: usize,
        last: usize,
        label: String,
    },
    /// `== text ==`: a full-width divider with a label band.
    Divider(String),
    /// `...` or `...text...`: a vertical gap with optional centered text.
    Delay(String),
    /// `|||`: a fixed vertical space between rows, with no text.
    Spacer,
    /// `ref over A[, B] : text`: a box spanning the named participants.
    Ref {
        first: usize,
        last: usize,
        label: String,
    },
    FragmentStart {
        kind: String,
        label: String,
    },
    Else(String),
    FragmentEnd,
    /// `create X`: the participant's header is drawn at this event and its lifeline starts there.
    Create(usize),
    /// `destroy X`: the participant's lifeline ends at this event with an X mark.
    Destroy(usize),
}
/// Rank direction of a graph diagram. Added before 1.0; exhaustive matches must handle every variant.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GraphDirection {
    /// Ranks run along y; the default.
    #[default]
    TopToBottom,
    /// Ranks run along x (`left to right direction`).
    LeftToRight,
}

#[derive(Debug)]
pub struct ClassDiagram {
    pub nodes: Vec<ClassNode>,
    pub relations: Vec<ClassRelation>,
    /// Rank direction from `left to right direction`; defaults to `TopToBottom`.
    pub direction: GraphDirection,
    /// Notes on named nodes in source order; empty when the block has none.
    pub notes: Vec<GraphNote>,
    /// Packages and namespaces in source order. A package's `parent` is an index lower than
    /// its own, so the packages form a tree. Empty when the block declares none.
    ///
    /// New in the class-packages slice; struct literals must set this field.
    pub packages: Vec<ClassPackage>,
}
#[derive(Debug)]
pub struct ClassNode {
    pub alias: String,
    pub label: String,
    pub interface: bool,
    /// Single `<<name>>` caption text without the guillemets; `None` when absent.
    pub stereotype: Option<String>,
    pub members: Vec<String>,
    /// Declaration keyword family; `Class` for plain classes, interfaces and implicit nodes.
    pub kind: ClassKind,
    /// Innermost enclosing package in `ClassDiagram::packages`; `None` outside packages.
    ///
    /// New in the class-packages slice; struct literals must set this field.
    pub package: Option<usize>,
}
/// A `package` or `namespace` frame grouping classes and nested packages.
#[derive(Debug)]
pub struct ClassPackage {
    pub alias: String,
    pub label: String,
    /// Enclosing package; always an index lower than this package's own index.
    pub parent: Option<usize>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
/// Kind of a class-diagram node, chosen by its declaration keyword.
///
/// New in the class-kinds slice; exhaustive matches must handle every variant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClassKind {
    #[default]
    Class,
    /// `abstract class`: the name is drawn italic.
    AbstractClass,
    /// `enum`: members are literal lines; no special glyph.
    Enum,
    /// `annotation`: carries the stereotype caption `«annotation»`.
    Annotation,
}
/// Visibility of a class member, written as a leading `+`, `-`, `#` or `~`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Visibility {
    Public,
    Private,
    Protected,
    Package,
}

/// Splits a leading visibility sign from a member line. The rest is trimmed at the start. A
/// member without a sign is returned unchanged, so plain text stays literal.
pub(crate) fn split_visibility(member: &str) -> (Option<Visibility>, &str) {
    let visibility = match member.as_bytes().first() {
        Some(b'+') => Visibility::Public,
        Some(b'-') => Visibility::Private,
        Some(b'#') => Visibility::Protected,
        Some(b'~') => Visibility::Package,
        _ => return (None, member),
    };
    (Some(visibility), member[1..].trim_start())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationKind {
    Association,
    Dependency,
    Inheritance,
    Realization,
    Undirected,
    Aggregation,
    Composition,
    /// `A .. B`: undirected with a dashed stroke.
    DashedUndirected,
}
#[derive(Debug)]
pub struct ClassRelation {
    pub from_cardinality: Option<String>,
    pub to_cardinality: Option<String>,
    pub from: usize,
    pub to: usize,
    pub kind: RelationKind,
    pub label: String,
    /// The arrow was written in a reversed form (`<--`, `<|--`, `<|..`, `--*`, `--o`), so `to`
    /// is the written left-hand name. Semantic direction stays `from -> to`; layout ranks the
    /// written left-hand name first. Added for PlantUML-compatible rank order: exhaustive
    /// struct literals must set it.
    pub reversed_arrow: bool,
}

#[derive(Debug)]
pub struct MindMap {
    pub nodes: Vec<TreeNode>,
}
/// Side of the root a mind-map node is placed on.
///
/// `Root` is the depth-0 node; `Right` and `Left` are assigned from the `+`/`-`
/// marker of a depth-1 node and inherited by its descendants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeSide {
    Root,
    Right,
    Left,
}

/// Visual style of a mind-map node.
///
/// `Boxed` is the default rectangle. `Unboxed` (`_` marker) draws text without a
/// rectangle. `Filled` (`[#color]`) replaces the family fill with a validated color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeNodeStyle {
    Boxed,
    Unboxed,
    Filled(String),
}

#[derive(Debug)]
pub struct TreeNode {
    pub label: String,
    pub parent: Option<usize>,
    pub side: TreeSide,
    /// Node style; `TreeNodeStyle::Boxed` for every node without `_` or `[#color]`.
    pub style: TreeNodeStyle,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
impl Diagram {
    pub(crate) fn element_count(&self) -> usize {
        match self {
            Self::Sequence(s) => s.participants.len() + s.events.len(),
            Self::Class(c) => {
                c.nodes.len()
                    + c.relations.len()
                    + c.nodes.iter().map(|n| n.members.len()).sum::<usize>()
            }
            Self::MindMap(t) => t.nodes.len(),
            Self::Activity(a) => a.nodes.len() + a.edges.len(),
            Self::State(s) => {
                s.nodes.len()
                    + s.transitions.len()
                    + s.nodes
                        .iter()
                        .map(|n| match &n.kind {
                            StateNodeKind::Simple { descriptions, .. } => descriptions.len(),
                            _ => 0,
                        })
                        .sum::<usize>()
            }
            Self::Component(c) => c.nodes.len() + c.links.len(),
            Self::UseCase(u) => u.nodes.len() + u.links.len(),
            Self::C4(c) => c.elements.len() + c.boundaries.len() + c.relations.len(),
            Self::Object(o) => {
                o.nodes.len()
                    + o.links.len()
                    + o.nodes.iter().map(|n| n.fields.len()).sum::<usize>()
            }
        }
    }
}
#[derive(Debug)]
pub struct Activity {
    pub nodes: Vec<ActivityNode>,
    pub edges: Vec<ActivityEdge>,
    /// Swimlane names in declaration order; empty when the diagram has no lanes.
    pub lanes: Vec<String>,
    pub(crate) open_exits: Vec<usize>,
}
#[derive(Debug)]
pub struct ActivityNode {
    pub kind: ActivityNodeKind,
    /// Index into `Activity::lanes`; `None` for notes and when the diagram has no lanes.
    pub lane: Option<usize>,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
#[derive(Debug)]
pub enum ActivityNodeKind {
    Start,
    Action(String),
    Decision(String),
    Merge,
    /// Bar that starts parallel branches; one outgoing edge per branch.
    Fork,
    /// Bar that ends parallel branches; one incoming edge per branch.
    Join,
    Stop,
    /// Note attached to the action or decision `attached_to`; outside control flow.
    Note {
        side: NoteSide,
        text: String,
        attached_to: usize,
    },
}
/// Side of the attached node on which an activity note is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteSide {
    Left,
    Right,
}
#[derive(Debug)]
pub struct ActivityEdge {
    pub from: usize,
    pub to: usize,
    pub label: String,
    pub back_edge: bool,
}

/// Side of a graph-family node that a note is attached to. Placement is a gap row, so the side
/// only chooses which end of the dashed connector ranks first. Added with graph notes; exhaustive
/// matches need an arm per variant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphNoteSide {
    Left,
    Right,
    Top,
    Bottom,
}
/// Note attached to a named node of the class, object, state, component or use-case family.
/// `target` indexes the family's node list; the text is literal and never evaluated.
#[derive(Debug)]
pub struct GraphNote {
    pub target: usize,
    pub side: GraphNoteSide,
    pub text: String,
    pub span: SourceSpan,
    pub context: Vec<DiagnosticContext>,
}
