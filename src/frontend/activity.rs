use super::{
    blocks::{Block, SourceLine},
    syntax::ModelBudget,
};
use crate::{
    Activity, ActivityEdge, ActivityNode, ActivityNodeKind as Kind, CompiledDiagram, Diagnostic,
    DiagnosticCode, Diagram,
};
type Frontier = Vec<(usize, String)>;
enum Frame {
    If {
        /// Decision whose next branch (else or elseif) is still open.
        decision: usize,
        /// Exits of branches already closed (then branch and earlier elseif branches).
        exits: Frontier,
        has_else: bool,
        origin: SourceLine,
    },
    While {
        decision: usize,
        origin: SourceLine,
    },
    Repeat {
        /// Merge node where the loop body starts; the back edge returns here.
        entry: usize,
        origin: SourceLine,
    },
}
impl Frame {
    fn origin(&self) -> &SourceLine {
        match self {
            Self::If { origin, .. } | Self::While { origin, .. } | Self::Repeat { origin, .. } => {
                origin
            }
        }
    }
}
struct Builder {
    nodes: Vec<ActivityNode>,
    edges: Vec<ActivityEdge>,
    budget: ModelBudget,
}
impl Builder {
    fn node(&mut self, kind: Kind, line: &SourceLine) -> Result<usize, Diagnostic> {
        self.budget
            .charge()
            .map_err(|e| line.error(e.code, e.message))?;
        let id = self.nodes.len();
        self.nodes.push(ActivityNode {
            kind,
            span: line.span.clone(),
            context: line.context.clone(),
        });
        Ok(id)
    }
    fn edge(
        &mut self,
        from: usize,
        to: usize,
        label: String,
        back_edge: bool,
        line: &SourceLine,
    ) -> Result<(), Diagnostic> {
        self.budget
            .charge()
            .map_err(|e| line.error(e.code, e.message))?;
        self.edges.push(ActivityEdge {
            from,
            to,
            label,
            back_edge,
        });
        Ok(())
    }
    fn connect(
        &mut self,
        frontier: Frontier,
        to: usize,
        line: &SourceLine,
    ) -> Result<(), Diagnostic> {
        for (from, label) in frontier {
            self.edge(from, to, label, false, line)?;
        }
        Ok(())
    }
    fn action(
        &mut self,
        label: String,
        frontier: &mut Frontier,
        line: &SourceLine,
    ) -> Result<(), Diagnostic> {
        if label.trim().is_empty() {
            return Err(line.error(DiagnosticCode::Syntax, "activity action must not be empty"));
        }
        if frontier.is_empty() {
            return Err(line.error(DiagnosticCode::Syntax, "unreachable activity action"));
        }
        let id = self.node(Kind::Action(label), line)?;
        self.connect(std::mem::take(frontier), id, line)?;
        frontier.push((id, String::new()));
        Ok(())
    }
}
fn condition<'a>(text: &'a str, prefix: &str, separator: &str) -> Option<(&'a str, &'a str)> {
    let rest = text.strip_prefix(prefix)?.strip_suffix(')')?;
    let (label, branch) = rest.rsplit_once(separator)?;
    (!label.trim().is_empty()).then_some((label.trim(), branch.trim()))
}
/// `if (c) then` with an optional `(branch label)`; `prefix` is `if (` or `elseif (`.
fn if_condition<'a>(text: &'a str, prefix: &str) -> Option<(&'a str, &'a str)> {
    let rest = text.strip_prefix(prefix)?;
    let (label, branch) = if let Some(label) = rest.strip_suffix(") then") {
        (label, "")
    } else {
        let (label, branch) = rest.strip_suffix(')')?.rsplit_once(") then (")?;
        (label, branch.trim())
    };
    (!label.trim().is_empty()).then_some((label.trim(), branch))
}
fn branch_label(text: &str, keyword: &str) -> Option<String> {
    if text == keyword {
        Some(String::new())
    } else {
        text.strip_prefix(&format!("{keyword} ("))?
            .strip_suffix(')')
            .map(str::to_owned)
    }
}
pub(crate) fn parse(block: Block, remaining: usize) -> Result<CompiledDiagram, Diagnostic> {
    let mut build = Builder {
        nodes: Vec::new(),
        edges: Vec::new(),
        budget: ModelBudget::new(remaining),
    };
    let mut frontier = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut action: Option<(String, SourceLine)> = None;
    let mut title = None;
    for line in block.lines {
        let text = line.text.trim();
        if let Some((label, origin)) = &mut action {
            let piece = text.strip_suffix(';').unwrap_or(text);
            label.push('\n');
            label.push_str(piece);
            if text.ends_with(';') {
                build.action(std::mem::take(label), &mut frontier, origin)?;
                action = None;
            }
            continue;
        }
        if let Some(label) = text.strip_prefix("title ") {
            if title.is_some() {
                return Err(line.error(DiagnosticCode::Syntax, "duplicate title"));
            }
            title = Some(label.into());
            continue;
        }
        if text == "start" {
            if !build.nodes.is_empty() {
                return Err(line.error(
                    DiagnosticCode::Syntax,
                    "activity start must occur exactly once at the beginning",
                ));
            }
            let id = build.node(Kind::Start, &line)?;
            frontier.push((id, String::new()));
            continue;
        }
        // Legacy `(*)` endpoints; action text starting with `:` stays literal.
        if !text.starts_with(':')
            && (text.starts_with("(*") || text.contains(">(*") || text.contains("> (*"))
        {
            return Err(line.error(
                DiagnosticCode::UnsupportedFeature,
                "legacy activity (*) syntax is not supported; use start/stop activity syntax",
            ));
        }
        if build.nodes.is_empty() {
            return Err(line.error(
                DiagnosticCode::Syntax,
                "this activity subset requires explicit start",
            ));
        }
        if let Some(label) = text.strip_prefix(':') {
            if let Some(label) = label.strip_suffix(';') {
                build.action(label.into(), &mut frontier, &line)?;
            } else {
                if frontier.is_empty() {
                    return Err(line.error(DiagnosticCode::Syntax, "unreachable activity action"));
                }
                action = Some((label.into(), line));
            }
            continue;
        }
        if text == "stop" || text == "kill" || text == "end" {
            if frontier.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "unreachable stop"));
            }
            let id = build.node(Kind::Stop, &line)?;
            build.connect(std::mem::take(&mut frontier), id, &line)?;
            continue;
        }
        if text == "detach" {
            if frontier.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "unreachable detach"));
            }
            frontier.clear();
            continue;
        }
        if let Some((label, branch)) = if_condition(text, "if (") {
            if frontier.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "unreachable decision"));
            }
            if stack.len() >= 128 {
                return Err(line.error(
                    DiagnosticCode::ResourceLimit,
                    "activity nesting limit 128 exceeded",
                ));
            }
            let id = build.node(Kind::Decision(label.into()), &line)?;
            build.connect(std::mem::take(&mut frontier), id, &line)?;
            frontier.push((id, branch.into()));
            stack.push(Frame::If {
                decision: id,
                exits: Vec::new(),
                has_else: false,
                origin: line,
            });
            continue;
        }
        if text == "elseif" || text.starts_with("elseif ") || text.starts_with("elseif(") {
            let Some(Frame::If {
                decision,
                exits,
                has_else,
                ..
            }) = stack.last_mut()
            else {
                return Err(line.error(DiagnosticCode::Syntax, "elseif requires an open if"));
            };
            if *has_else {
                return Err(line.error(DiagnosticCode::Syntax, "elseif after else"));
            }
            let Some((label, branch)) = if_condition(text, "elseif (") else {
                return Err(line.error(
                    DiagnosticCode::Syntax,
                    "elseif must have the form elseif (condition) then [(label)]",
                ));
            };
            if frontier.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "unreachable decision"));
            }
            exits.extend(std::mem::take(&mut frontier));
            let id = build.node(Kind::Decision(label.into()), &line)?;
            build.connect(vec![(*decision, String::new())], id, &line)?;
            *decision = id;
            frontier.push((id, branch.into()));
            continue;
        }
        if let Some(branch) = branch_label(text, "else") {
            let Some(Frame::If {
                decision,
                exits,
                has_else,
                ..
            }) = stack.last_mut()
            else {
                return Err(line.error(DiagnosticCode::Syntax, "else requires an open if"));
            };
            if *has_else {
                return Err(line.error(DiagnosticCode::Syntax, "duplicate else"));
            }
            *has_else = true;
            exits.extend(std::mem::take(&mut frontier));
            frontier.push((*decision, branch));
            continue;
        }
        if text == "endif" {
            let Some(Frame::If {
                decision,
                exits: closed,
                has_else,
                ..
            }) = stack.pop()
            else {
                return Err(line.error(DiagnosticCode::Syntax, "endif requires an open if"));
            };
            let mut exits = std::mem::take(&mut frontier);
            exits.extend(closed);
            if !has_else {
                exits.push((decision, String::new()));
            }
            if !exits.is_empty() {
                let id = build.node(Kind::Merge, &line)?;
                build.connect(exits, id, &line)?;
                frontier.push((id, String::new()));
            }
            continue;
        }
        if let Some((label, branch)) = condition(text, "while (", ") is (") {
            if frontier.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "unreachable loop"));
            }
            if stack.len() >= 128 {
                return Err(line.error(
                    DiagnosticCode::ResourceLimit,
                    "activity nesting limit 128 exceeded",
                ));
            }
            let id = build.node(Kind::Decision(label.into()), &line)?;
            build.connect(std::mem::take(&mut frontier), id, &line)?;
            frontier.push((id, branch.into()));
            stack.push(Frame::While {
                decision: id,
                origin: line,
            });
            continue;
        }
        if text == "repeat" {
            if frontier.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "unreachable repeat"));
            }
            if stack.len() >= 128 {
                return Err(line.error(
                    DiagnosticCode::ResourceLimit,
                    "activity nesting limit 128 exceeded",
                ));
            }
            let entry = build.node(Kind::Merge, &line)?;
            build.connect(std::mem::take(&mut frontier), entry, &line)?;
            frontier.push((entry, String::new()));
            stack.push(Frame::Repeat {
                entry,
                origin: line,
            });
            continue;
        }
        if let Some(rest) = text.strip_prefix("repeat while (") {
            let Some(Frame::Repeat { entry, .. }) = stack.last() else {
                return Err(line.error(
                    DiagnosticCode::Syntax,
                    "repeat while requires an open repeat",
                ));
            };
            let entry = *entry;
            if frontier.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "unreachable repeat while"));
            }
            let (label, branch) = if let Some(parts) = condition(text, "repeat while (", ") is (") {
                parts
            } else if rest.contains(") not (") {
                return Err(line.error(
                    DiagnosticCode::UnsupportedFeature,
                    "repeat while (c) not (label) is not supported; use repeat while (c) is (label)",
                ));
            } else {
                let label = rest.strip_suffix(')').ok_or_else(|| {
                    line.error(
                        DiagnosticCode::Syntax,
                        "repeat while must have the form repeat while (condition) [is (label)]",
                    )
                })?;
                (label.trim(), "")
            };
            if label.is_empty() {
                return Err(line.error(DiagnosticCode::Syntax, "repeat while condition is empty"));
            }
            let id = build.node(Kind::Decision(label.into()), &line)?;
            build.connect(std::mem::take(&mut frontier), id, &line)?;
            build.edge(id, entry, branch.into(), true, &line)?;
            stack.pop();
            frontier.push((id, String::new()));
            continue;
        }
        if let Some(branch) = branch_label(text, "endwhile") {
            let Some(Frame::While { decision, .. }) = stack.pop() else {
                return Err(line.error(DiagnosticCode::Syntax, "endwhile requires an open while"));
            };
            for (from, label) in std::mem::take(&mut frontier) {
                build.edge(from, decision, label, true, &line)?;
            }
            frontier.push((decision, branch));
            continue;
        }
        return Err(line.error(
            DiagnosticCode::UnsupportedFeature,
            format!("unsupported activity statement: {text}"),
        ));
    }
    if let Some((_, origin)) = action {
        return Err(origin.error(DiagnosticCode::Syntax, "unterminated :action;"));
    }
    if let Some(frame) = stack.last() {
        return Err(frame
            .origin()
            .error(DiagnosticCode::Syntax, "unclosed activity control block"));
    }
    Ok(CompiledDiagram {
        name: block.name,
        title,
        presentation: crate::Presentation::default(),
        model: Diagram::Activity(Activity {
            nodes: build.nodes,
            edges: build.edges,
            open_exits: frontier.into_iter().map(|(id, _)| id).collect(),
        }),
    })
}
fn error(node: &ActivityNode, message: &str) -> Diagnostic {
    let mut e = Diagnostic::new(DiagnosticCode::Syntax, message).at(node.span.clone());
    e.context = node.context.clone();
    e
}
pub(crate) fn validate(activity: &Activity) -> Result<(), Diagnostic> {
    let Some(first) = activity.nodes.first() else {
        return Err(Diagnostic::new(DiagnosticCode::Syntax, "empty activity"));
    };
    if !matches!(first.kind, Kind::Start) {
        return Err(error(first, "activity requires start"));
    }
    if let Some(id) = activity.open_exits.first() {
        return Err(error(&activity.nodes[*id], "activity path requires stop"));
    }
    let mut adj = vec![Vec::new(); activity.nodes.len()];
    for e in &activity.edges {
        adj[e.from].push(e.to);
        if matches!(activity.nodes[e.from].kind, Kind::Stop) {
            return Err(error(
                &activity.nodes[e.from],
                "stop cannot have outgoing edges",
            ));
        }
    }
    let mut seen = vec![false; activity.nodes.len()];
    seen[0] = true;
    let mut stack = vec![0];
    while let Some(id) = stack.pop() {
        for &next in &adj[id] {
            if !seen[next] {
                seen[next] = true;
                stack.push(next);
            }
        }
    }
    if let Some(id) = seen.iter().position(|v| !*v) {
        return Err(error(&activity.nodes[id], "unreachable activity node"));
    }
    if !activity.nodes.iter().any(|n| matches!(n.kind, Kind::Stop)) {
        return Err(error(first, "activity requires a terminal stop"));
    }
    Ok(())
}
