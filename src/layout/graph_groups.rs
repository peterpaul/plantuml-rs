//! Compound graph geometry: nested groups as fixed horizontal column bands.
//!
//! Nodes keep their global ranks. Every group owns one horizontal band across all rows;
//! sibling bands sit side by side inside their parent's band, so siblings are disjoint and
//! members are contiguous in every row. Headers and bottom padding are reserved in the gap
//! margins next to the existing label rows, and routing is the unchanged graph router:
//! group borders are not obstacles. Header levels lie above a gap's tracks, so no route
//! between a track and the lower row crosses them; tracks that turn into a top border lie
//! in that border's corridor, and local columns that would cross a header use lanes.
//!
//! Edges may also end on a group. For ranking only, such an end stands for the group's
//! earliest descendant; for geometry it attaches to the group's own border in a gap, where
//! no node can be: the top border when the other end is above the group's first row, the
//! inside of the bottom border when the other end is inside the group, and the outside of
//! the bottom border otherwise.
use super::graph_core::{
    AttachmentPolicy, CLEAR, COLUMN_GAP, CORRIDOR, DECORATION_DEPTH, GraphEdgeSpec, GraphGeometry,
    check_inputs, layout_core, valid_size,
};
use crate::{Bounds, Diagnostic, DiagnosticCode, Limits, Point};
use std::collections::BTreeMap;
/// One end of a grouped edge: a node or a group border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GraphEnd {
    Node(usize),
    Group(usize),
}
/// Edge whose ends may be nodes or groups. A group cannot be related to itself.
pub(crate) struct GroupEdgeSpec {
    pub from: GraphEnd,
    pub to: GraphEnd,
    pub label_size: Option<(f64, f64)>,
    pub from_label_size: Option<(f64, f64)>,
    pub to_label_size: Option<(f64, f64)>,
    /// See [`GraphEdgeSpec::to_ranks_first`].
    pub to_ranks_first: bool,
}
impl From<&GraphEdgeSpec> for GroupEdgeSpec {
    fn from(e: &GraphEdgeSpec) -> Self {
        Self {
            from: GraphEnd::Node(e.from),
            to: GraphEnd::Node(e.to),
            label_size: e.label_size,
            from_label_size: e.from_label_size,
            to_label_size: e.to_label_size,
            to_ranks_first: e.to_ranks_first,
        }
    }
}
/// A resolved edge end inside the graph core.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum End {
    Node(usize),
    /// Top border of a group, approached from above.
    Top(usize),
    /// Outside of a group's bottom border, approached from below.
    Bottom(usize),
    /// Inside of a group's bottom border, approached from a descendant above.
    Inner(usize),
}
/// Reserved space next to a group border for border ends: arrowhead corridors and stacked
/// endpoint labels.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Region {
    /// Above the top border, in the gap above the first row.
    Top,
    /// Below the bottom border, outside the group.
    Below,
    /// Above the bottom border, inside the group.
    Above,
}
#[derive(Clone, Copy, Default)]
struct Stack {
    used: bool,
    height: f64,
    /// Height of the route tracks at the far side of a top corridor.
    tracks: f64,
}
impl Stack {
    /// Corridor height: route tracks, then room for decorations and the stacked labels.
    fn corridor(self, minimum: f64) -> f64 {
        if !self.used {
            0.0
        } else if self.height > 0.0 {
            self.tracks + minimum.max(DECORATION_DEPTH + self.height + CLEAR)
        } else {
            self.tracks + minimum
        }
    }
}
/// One group of the containment tree.
pub(crate) struct GroupSpec {
    /// Enclosing group; it must have a smaller index than this group.
    pub parent: Option<usize>,
    /// Measured header rectangle (label and caption), reserved above the first row.
    pub header_size: (f64, f64),
    /// Minimum group width; an empty group also gets a placeholder of this size.
    pub min_size: (f64, f64),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroupGeometry {
    pub bounds: Bounds,
    pub header: Bounds,
}
/// Horizontal padding between a group border and its contents.
pub(super) const GROUP_PAD: f64 = 12.0;
/// Vertical distance between nested bottom borders that share one gap.
const BORDER_STEP: f64 = 12.0;
/// Space above and below a header inside its reserved level.
const HEADER_PAD: f64 = 6.0;
/// Lay out a graph whose nodes belong to nested groups.
///
/// `node_group` holds each node's innermost group. Edge ends may be nodes or groups.
/// Results keep the input node and group indexes. With no groups the node and edge geometry
/// equals [`layout_geometry_with_attachments`](super::graph_core::layout_geometry_with_attachments).
pub(crate) fn layout_grouped(
    sizes: &[(f64, f64)],
    node_group: &[Option<usize>],
    groups: &[GroupSpec],
    edges: &[GroupEdgeSpec],
    attachments: &[AttachmentPolicy],
    origin: Point,
    limits: &Limits,
) -> Result<(GraphGeometry, Vec<GroupGeometry>), Diagnostic> {
    for e in edges {
        for end in [e.from, e.to] {
            let known = match end {
                GraphEnd::Node(id) => id < sizes.len(),
                GraphEnd::Group(k) => k < groups.len(),
            };
            if !known {
                return Err(Diagnostic::new(
                    DiagnosticCode::UnknownIdentifier,
                    "graph edge endpoint does not name a node or group",
                ));
            }
        }
        if let (GraphEnd::Group(a), GraphEnd::Group(b)) = (e.from, e.to)
            && a == b
        {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "a group cannot be related to itself",
            ));
        }
    }
    check_inputs(sizes, &[])?;
    let labels = edges
        .iter()
        .flat_map(|e| [e.label_size, e.from_label_size, e.to_label_size])
        .flatten();
    if !labels.into_iter().all(valid_size) {
        return Err(Diagnostic::new(
            DiagnosticCode::InvalidMetrics,
            "graph label size must be finite and nonnegative",
        ));
    }
    if node_group.len() != sizes.len() || attachments.len() != sizes.len() {
        return Err(Diagnostic::new(
            DiagnosticCode::InvalidMetrics,
            "one group entry and attachment policy is required per graph node",
        ));
    }
    for (k, g) in groups.iter().enumerate() {
        if g.parent.is_some_and(|p| p >= k) {
            return Err(Diagnostic::new(
                DiagnosticCode::UnknownIdentifier,
                "group parent must name an earlier group",
            ));
        }
        if !valid_size(g.header_size) || !valid_size(g.min_size) {
            return Err(Diagnostic::new(
                DiagnosticCode::InvalidMetrics,
                "group header and minimum size must be finite and nonnegative",
            ));
        }
    }
    if node_group.iter().flatten().any(|g| *g >= groups.len()) {
        return Err(Diagnostic::new(
            DiagnosticCode::UnknownIdentifier,
            "graph node group does not name a group",
        ));
    }
    let ends: Vec<[Option<usize>; 2]> = edges
        .iter()
        .map(|e| {
            [e.from, e.to].map(|end| match end {
                GraphEnd::Group(k) => Some(k),
                GraphEnd::Node(_) => None,
            })
        })
        .collect();
    let mut plan = GroupPlan::new(node_group, groups, ends);
    let mut all_sizes = sizes.to_vec();
    all_sizes.extend(plan.placeholders.iter().map(|g| groups[*g].min_size));
    let ranked = plan.ranking_edges(all_sizes.len(), edges);
    let mut policies = attachments.to_vec();
    policies.resize(all_sizes.len(), AttachmentPolicy::Spread);
    let (mut geometry, frames) = layout_core(
        &all_sizes,
        &ranked,
        &policies,
        Some(&mut plan),
        origin,
        limits,
    )?;
    geometry.nodes.truncate(sizes.len());
    Ok((geometry, frames))
}
/// Vertical frame of one gap after placement; gap `g` lies above row `g`.
pub(super) struct GapFrame {
    pub y: f64,
    pub top_margin: f64,
    /// Distance from the gap top to the bottom of its header levels.
    pub head_base: f64,
}
/// One reserved header level of a gap: depth, header height, the arrowhead corridor above
/// the top border, and the height of deeper levels.
#[derive(Clone, Copy)]
struct Level {
    depth: usize,
    header: f64,
    corridor: f64,
    below: f64,
}
/// One reserved bottom-border level of a gap: depth, the inside corridor above the border,
/// the outside corridor below it, and the height of deeper levels.
#[derive(Clone, Copy)]
struct BorderLevel {
    depth: usize,
    above: f64,
    below: f64,
    offset: f64,
}
/// Containment state shared with the graph core placement steps. Container 0 is the
/// diagram root; container `g + 1` is group `g`. All passes are iterative: parents have
/// smaller indexes than children, so index order is top-down and reverse order bottom-up.
pub(super) struct GroupPlan<'a> {
    groups: &'a [GroupSpec],
    /// Innermost group of every node, placeholders included.
    node_group: Vec<Option<usize>>,
    /// Number of caller nodes; placeholder `i` has node index `real + i`.
    real: usize,
    /// Empty groups, in index order, that receive a placeholder node.
    placeholders: Vec<usize>,
    /// Placeholders that are edge ends keep their ranked row.
    connected: Vec<bool>,
    /// Group ends of every edge.
    edge_groups: Vec<[Option<usize>; 2]>,
    preorder: Vec<usize>,
    /// One past the pre-order index of the last descendant, per group.
    preorder_end: Vec<usize>,
    depth: Vec<usize>,
    roots: Vec<usize>,
    children: Vec<Vec<usize>>,
    /// First and last occupied row per group.
    spans: Vec<(usize, usize)>,
    /// Border-end corridors and label stacks keyed by gap, depth and region.
    stacks: BTreeMap<(usize, usize, Region), Stack>,
    /// Per gap: bottom-border levels of groups whose last row is above it, deepest first.
    ends: Vec<Vec<BorderLevel>>,
    /// Per gap: header levels of groups whose first row is below it, deepest first.
    starts: Vec<Vec<Level>>,
    /// Band x and width per group.
    bands: Vec<(f64, f64)>,
}
impl<'a> GroupPlan<'a> {
    fn new(
        node_group: &[Option<usize>],
        groups: &'a [GroupSpec],
        edge_groups: Vec<[Option<usize>; 2]>,
    ) -> Self {
        let count = groups.len();
        let mut roots = Vec::new();
        let mut children = vec![Vec::new(); count];
        let mut depth = vec![0usize; count];
        for (k, g) in groups.iter().enumerate() {
            match g.parent {
                Some(p) => {
                    children[p].push(k);
                    depth[k] = depth[p] + 1;
                }
                None => roots.push(k),
            }
        }
        let mut preorder = vec![0usize; count];
        let mut stack: Vec<usize> = roots.iter().rev().copied().collect();
        let mut next = 0;
        while let Some(g) = stack.pop() {
            preorder[g] = next;
            next += 1;
            stack.extend(children[g].iter().rev());
        }
        let mut size = vec![1usize; count];
        for k in (0..count).rev() {
            if let Some(p) = groups[k].parent {
                size[p] += size[k];
            }
        }
        let preorder_end = (0..count).map(|k| preorder[k] + size[k]).collect();
        let mut occupied = vec![false; count];
        for g in node_group.iter().flatten() {
            occupied[*g] = true;
        }
        for k in (0..count).rev() {
            if let (true, Some(p)) = (occupied[k], groups[k].parent) {
                occupied[p] = true;
            }
        }
        let placeholders: Vec<usize> = (0..count).filter(|k| !occupied[*k]).collect();
        let mut is_end = vec![false; count];
        for k in edge_groups.iter().flatten().flatten() {
            is_end[*k] = true;
        }
        let connected = placeholders.iter().map(|k| is_end[*k]).collect();
        let real = node_group.len();
        let mut all_groups = node_group.to_vec();
        all_groups.extend(placeholders.iter().map(|g| Some(*g)));
        Self {
            groups,
            node_group: all_groups,
            real,
            placeholders,
            connected,
            edge_groups,
            preorder,
            preorder_end,
            depth,
            roots,
            children,
            spans: Vec::new(),
            stacks: BTreeMap::new(),
            ends: Vec::new(),
            starts: Vec::new(),
            bands: Vec::new(),
        }
    }
    /// Ranking edges: every group end stands for the group's earliest descendant in the
    /// ranks of the node-to-node edges (placeholders included).
    fn ranking_edges(&self, total: usize, edges: &[GroupEdgeSpec]) -> Vec<GraphEdgeSpec> {
        let node = |end: GraphEnd, rep: &[usize]| match end {
            GraphEnd::Node(id) => id,
            GraphEnd::Group(k) => rep[k],
        };
        let mut rep = Vec::new();
        if self.edge_groups.iter().flatten().any(Option::is_some) {
            let direct: Vec<GraphEdgeSpec> = edges
                .iter()
                .filter_map(|e| match (e.from, e.to) {
                    (GraphEnd::Node(from), GraphEnd::Node(to)) => Some(GraphEdgeSpec {
                        from,
                        to,
                        label_size: None,
                        from_label_size: None,
                        to_label_size: None,
                        to_ranks_first: e.to_ranks_first,
                    }),
                    _ => None,
                })
                .collect();
            let mut rank = vec![0usize; total];
            for (r, row) in super::graph_rank::rank_rows(total, &direct)
                .iter()
                .enumerate()
            {
                for id in row {
                    rank[*id] = r;
                }
            }
            let mut best: Vec<Option<(usize, usize)>> = vec![None; self.groups.len()];
            for (id, g) in self.node_group.iter().enumerate() {
                if let Some(g) = g {
                    let here = (rank[id], id);
                    best[*g] = Some(best[*g].map_or(here, |b| b.min(here)));
                }
            }
            for k in (0..self.groups.len()).rev() {
                if let (Some(p), Some(b)) = (self.groups[k].parent, best[k]) {
                    best[p] = Some(best[p].map_or(b, |a| a.min(b)));
                }
            }
            rep = best
                .into_iter()
                .map(|b| b.expect("every group has a member or placeholder").1)
                .collect();
        }
        edges
            .iter()
            .map(|e| GraphEdgeSpec {
                from: node(e.from, &rep),
                to: node(e.to, &rep),
                label_size: e.label_size,
                from_label_size: e.from_label_size,
                to_label_size: e.to_label_size,
                to_ranks_first: e.to_ranks_first,
            })
            .collect()
    }
    /// Whether group `k` is group `c` or one of its ancestors.
    fn encloses(&self, k: usize, c: usize) -> bool {
        self.preorder[k] <= self.preorder[c] && self.preorder[c] < self.preorder_end[k]
    }
    /// First and last row of a group; valid after [`Self::order_rows`].
    pub(super) fn span(&self, k: usize) -> (usize, usize) {
        self.spans[k]
    }
    /// Band x and width of a group before the left-lane shift; valid after [`Self::place`].
    pub(super) fn band(&self, k: usize) -> (f64, f64) {
        self.bands[k]
    }
    /// Resolved ends of an edge with at least one group end. `nodes` are the ranking ends,
    /// which equal the real ends for node ends.
    pub(super) fn resolve(
        &self,
        edge: usize,
        nodes: (usize, usize),
        row_of: &[usize],
    ) -> Option<[End; 2]> {
        let [from, to] = *self.edge_groups.get(edge)?;
        if from.is_none() && to.is_none() {
            return None;
        }
        let raw = [
            from.map_or(GraphEnd::Node(nodes.0), GraphEnd::Group),
            to.map_or(GraphEnd::Node(nodes.1), GraphEnd::Group),
        ];
        let resolve = |own: GraphEnd, other: GraphEnd| match own {
            GraphEnd::Node(id) => End::Node(id),
            GraphEnd::Group(k) => {
                let (inner, other_last) = match other {
                    GraphEnd::Node(m) => (
                        self.node_group[m].is_some_and(|c| self.encloses(k, c)),
                        row_of[m],
                    ),
                    GraphEnd::Group(c) => (c != k && self.encloses(k, c), self.spans[c].1),
                };
                if inner {
                    End::Inner(k)
                } else if other_last < self.spans[k].0 {
                    End::Top(k)
                } else {
                    End::Bottom(k)
                }
            }
        };
        Some([resolve(raw[0], raw[1]), resolve(raw[1], raw[0])])
    }
    /// Reserve a border end's corridor and, with a label height, a label row next to the
    /// border. Returns the label's distance from the border. Valid after `order_rows`.
    pub(super) fn reserve_end(&mut self, k: usize, region: Region, label: Option<f64>) -> f64 {
        let (lo, hi) = self.spans[k];
        let gap = if region == Region::Top { lo } else { hi + 1 };
        let stack = self.stacks.entry((gap, self.depth[k], region)).or_default();
        stack.used = true;
        let offset = DECORATION_DEPTH + stack.height;
        if let Some(h) = label {
            stack.height += h + CLEAR;
        }
        offset
    }
    /// Reserve a route track of `height` in the top corridor of group `k`, above the end
    /// labels and decorations. Returns the track's distance from the corridor top. Valid
    /// after `order_rows`.
    pub(super) fn reserve_track(&mut self, k: usize, height: f64) -> f64 {
        let key = (self.spans[k].0, self.depth[k], Region::Top);
        let stack = self.stacks.entry(key).or_default();
        stack.used = true;
        let offset = stack.tracks;
        stack.tracks += height;
        offset
    }
    /// Top of group `k` and the height of its top corridor; valid after `reserves`.
    fn top(&self, k: usize, frames: &[GapFrame]) -> (f64, f64) {
        let depth = self.depth[k];
        let lo = self.spans[k].0;
        let levels = &self.starts[lo];
        let level = levels[levels
            .binary_search_by(|l| depth.cmp(&l.depth))
            .expect("header level reserved")];
        let base = frames[lo].y + frames[lo].head_base;
        (base - level.below - level.header, level.corridor)
    }
    /// Y of a track reserved with [`Self::reserve_track`].
    pub(super) fn corridor_y(&self, k: usize, offset: f64, frames: &[GapFrame]) -> f64 {
        let (top, corridor) = self.top(k, frames);
        top - corridor + offset
    }
    fn stack(&self, gap: usize, depth: usize, region: Region) -> Stack {
        self.stacks
            .get(&(gap, depth, region))
            .copied()
            .unwrap_or_default()
    }
    fn container(&self, id: usize) -> usize {
        self.node_group[id].map_or(0, |g| g + 1)
    }
    fn kids(&self, container: usize) -> &[usize] {
        if container == 0 {
            &self.roots
        } else {
            &self.children[container - 1]
        }
    }
    fn spans_of(&self, rows: &[Vec<usize>]) -> Vec<Option<(usize, usize)>> {
        let merge = |span: &mut Option<(usize, usize)>, lo: usize, hi: usize| {
            *span = Some(span.map_or((lo, hi), |(a, b)| (a.min(lo), b.max(hi))));
        };
        let mut spans = vec![None; self.groups.len()];
        for (r, row) in rows.iter().enumerate() {
            for id in row {
                if let Some(g) = self.node_group[*id] {
                    merge(&mut spans[g], r, r);
                }
            }
        }
        for k in (0..self.groups.len()).rev() {
            if let (Some(p), Some((lo, hi))) = (self.groups[k].parent, spans[k]) {
                merge(&mut spans[p], lo, hi);
            }
        }
        spans
    }
    /// Place placeholders in the first row of their nearest occupied ancestor, then order
    /// every row by the pre-order index of the innermost group. The sort is stable, so the
    /// barycenter order is kept among members of one group, and the members of every group
    /// subtree are contiguous.
    pub(super) fn order_rows(&mut self, rows: &mut [Vec<usize>]) {
        let real = self.real;
        for row in rows.iter_mut() {
            row.retain(|id| *id < real || self.connected[*id - real]);
        }
        let spans = self.spans_of(rows);
        let mut anchor = vec![0usize; self.groups.len()];
        for k in 0..self.groups.len() {
            anchor[k] = match (spans[k], self.groups[k].parent) {
                (Some((lo, _)), _) => lo,
                (None, Some(p)) => anchor[p],
                (None, None) => 0,
            };
        }
        for (i, g) in self.placeholders.iter().enumerate() {
            if !self.connected[i] {
                rows[anchor[*g]].push(real + i);
            }
        }
        let key = |id: &usize| self.node_group[*id].map_or(0, |g| self.preorder[g] + 1);
        for row in rows.iter_mut() {
            row.sort_by_key(key);
        }
        self.spans = self
            .spans_of(rows)
            .into_iter()
            .map(|s| s.expect("every group has a member or placeholder"))
            .collect();
    }
    /// Per gap: the bottom-border band below the row above, and the header levels above
    /// the row below. Nested borders and headers that share a gap stack by depth, deepest
    /// nearest the row; siblings at one depth share a level. Border ends add corridors
    /// next to their border's level. Valid after every [`Self::reserve_end`].
    pub(super) fn reserves(&mut self, gap_count: usize) -> Vec<(f64, f64)> {
        let mut ends = vec![Vec::new(); gap_count];
        let mut starts = vec![Vec::new(); gap_count];
        for (k, &(lo, hi)) in self.spans.iter().enumerate() {
            let depth = self.depth[k];
            ends[hi + 1].push(BorderLevel {
                depth,
                // An inner end's arrowhead reaches up from the border, so even an
                // unlabelled end keeps it clear of a deeper level's outside labels.
                above: self
                    .stack(hi + 1, depth, Region::Above)
                    .corridor(DECORATION_DEPTH),
                below: self.stack(hi + 1, depth, Region::Below).corridor(CORRIDOR),
                offset: 0.0,
            });
            starts[lo].push(Level {
                depth,
                header: self.groups[k].header_size.1 + 2.0 * HEADER_PAD,
                corridor: self.stack(lo, depth, Region::Top).corridor(CORRIDOR),
                below: 0.0,
            });
        }
        // Stacks are keyed by depth, so every group of one level has the same corridors.
        for list in &mut ends {
            list.sort_by_key(|l| std::cmp::Reverse(l.depth));
            list.dedup_by_key(|l| l.depth);
            let mut offset = 0.0;
            for level in list.iter_mut() {
                level.offset = offset;
                offset += level.above + level.below.max(BORDER_STEP);
            }
        }
        for list in &mut starts {
            list.sort_by(|a, b| b.depth.cmp(&a.depth).then(b.header.total_cmp(&a.header)));
            list.dedup_by_key(|l| l.depth);
            let mut below = 0.0;
            for level in list.iter_mut() {
                level.below = below;
                below += level.header + level.corridor;
            }
        }
        let reserves = ends
            .iter()
            .zip(&starts)
            .map(|(e, s)| {
                let borders = e
                    .last()
                    .map_or(0.0, |l| l.offset + l.above + l.below.max(BORDER_STEP));
                let heads = s.last().map_or(0.0, |l| l.below + l.header + l.corridor);
                (borders, heads)
            })
            .collect();
        self.ends = ends;
        self.starts = starts;
        reserves
    }
    /// Horizontal placement. Returns each node's x and the root band width. A container's
    /// band holds its direct members' region (as wide as its widest row of direct members)
    /// followed by its child bands, with padding; rows of direct members are centered in
    /// the region exactly like the flat layout centers rows.
    pub(super) fn place(
        &mut self,
        rows: &[Vec<usize>],
        width: &dyn Fn(usize) -> f64,
        left: f64,
    ) -> (Vec<f64>, f64) {
        let containers = self.groups.len() + 1;
        let run_width = |run: &[usize]| {
            run.iter().map(|id| width(*id)).sum::<f64>()
                + COLUMN_GAP * run.len().saturating_sub(1) as f64
        };
        let mut direct = vec![0.0f64; containers];
        let mut has = vec![false; containers];
        for row in rows {
            for run in row.chunk_by(|a, b| self.container(*a) == self.container(*b)) {
                let c = self.container(run[0]);
                direct[c] = direct[c].max(run_width(run));
                has[c] = true;
            }
        }
        let pad = |c: usize| if c == 0 { 0.0 } else { GROUP_PAD };
        let mut content = vec![0.0f64; containers];
        let mut band = vec![0.0f64; containers];
        for c in (0..containers).rev() {
            let kids = self.kids(c);
            let parts = usize::from(has[c]) + kids.len();
            content[c] = direct[c]
                + kids.iter().map(|k| band[k + 1]).sum::<f64>()
                + COLUMN_GAP * parts.saturating_sub(1) as f64
                + 2.0 * pad(c);
            band[c] = if c == 0 {
                content[c]
            } else {
                let spec = &self.groups[c - 1];
                content[c]
                    .max(spec.min_size.0)
                    .max(spec.header_size.0 + 2.0 * GROUP_PAD)
            };
        }
        let mut origin = vec![0.0f64; containers];
        let mut region = vec![0.0f64; containers];
        origin[0] = left;
        for c in 0..containers {
            let mut cursor = origin[c] + (band[c] - content[c]) / 2.0 + pad(c);
            region[c] = cursor;
            if has[c] {
                cursor += direct[c] + COLUMN_GAP;
            }
            for k in self.kids(c) {
                origin[k + 1] = cursor;
                cursor += band[k + 1] + COLUMN_GAP;
            }
        }
        let mut xs = vec![0.0f64; self.node_group.len()];
        for row in rows {
            for run in row.chunk_by(|a, b| self.container(*a) == self.container(*b)) {
                let c = self.container(run[0]);
                let mut x = region[c] + (direct[c] - run_width(run)) / 2.0;
                for &id in run {
                    xs[id] = x;
                    x += width(id) + COLUMN_GAP;
                }
            }
        }
        self.bands = (1..containers).map(|c| (origin[c], band[c])).collect();
        (xs, band[0])
    }
    /// Group rectangles from the placed gap frames; `shift` is the left-lane offset.
    pub(super) fn geometry(&self, frames: &[GapFrame], shift: f64) -> Vec<GroupGeometry> {
        self.spans
            .iter()
            .enumerate()
            .map(|(k, &(_, hi))| {
                let depth = self.depth[k];
                let (x, width) = self.bands[k];
                let (top, _) = self.top(k, frames);
                let bottom_frame = &frames[hi + 1];
                let ends = &self.ends[hi + 1];
                let border = ends[ends
                    .binary_search_by(|l| depth.cmp(&l.depth))
                    .expect("bottom border reserved")];
                let bottom =
                    bottom_frame.y + bottom_frame.top_margin + border.offset + border.above;
                let (header_width, header_height) = self.groups[k].header_size;
                GroupGeometry {
                    bounds: Bounds {
                        x: x + shift,
                        y: top,
                        width,
                        height: bottom - top,
                    },
                    header: Bounds {
                        x: x + shift + GROUP_PAD,
                        y: top + HEADER_PAD,
                        width: header_width,
                        height: header_height,
                    },
                }
            })
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::scene::pt;
    use crate::layout::graph_core::layout_geometry_with_attachments;
    use crate::layout::graph_core::test_support::{
        Lcg, interior_hit, labels, stress_graph, touches,
    };
    use crate::layout::graph_label_clear::{BESIDE_OWNER_GAP, target_label_owner};
    use GraphEnd::{Group, Node};
    struct Case {
        sizes: Vec<(f64, f64)>,
        node_group: Vec<Option<usize>>,
        groups: Vec<GroupSpec>,
        edges: Vec<GroupEdgeSpec>,
    }
    fn group(parent: Option<usize>, header: (f64, f64)) -> GroupSpec {
        GroupSpec {
            parent,
            header_size: header,
            min_size: (160.0, 60.0),
        }
    }
    /// Nested, sibling and empty groups with cross-group, rank-skipping, self and back edges.
    fn nested(font: f64) -> Case {
        let s = font / 14.0;
        let header = |w: f64| (w * s, 18.0 * s);
        let groups = vec![
            group(None, header(90.0)),
            group(Some(0), header(60.0)),
            group(Some(0), header(140.0)),
            group(None, header(70.0)),
            group(Some(3), header(40.0)),
            group(None, header(50.0)),
            group(Some(1), header(80.0)),
        ];
        let node_group = vec![
            None,
            Some(0),
            Some(1),
            Some(1),
            Some(2),
            Some(6),
            Some(3),
            None,
            Some(2),
            Some(0),
        ];
        let sizes = (0..node_group.len())
            .map(|i| {
                (
                    (60.0 + 13.0 * i as f64) * s,
                    (30.0 + 7.0 * (i % 3) as f64) * s,
                )
            })
            .collect();
        let label = |w: f64| Some((w * s, 16.0 * s));
        let edges = [
            (0, 1),
            (1, 2),
            (2, 5),
            (0, 6),
            (6, 4),
            (3, 8),
            (8, 7),
            (9, 9),
            (5, 0),
            (0, 5),
            (2, 3),
            (7, 1),
            (4, 9),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (from, to))| GroupEdgeSpec {
            from: Node(from),
            to: Node(to),
            label_size: label(40.0 + i as f64),
            from_label_size: (i % 2 == 0).then_some((20.0 * s, 14.0 * s)),
            to_label_size: (i % 3 == 0).then_some((24.0 * s, 14.0 * s)),
            to_ranks_first: false,
        })
        .collect();
        Case {
            sizes,
            node_group,
            groups,
            edges,
        }
    }
    /// Core stress graph with a random group tree and random memberships.
    fn random(seed: u64) -> Case {
        let (sizes, edges) = stress_graph(seed, 40, 90);
        let mut rng = Lcg(seed ^ 0x5eed);
        let count = 12;
        let groups = (0..count)
            .map(|k| {
                let parent = (k > 0 && rng.next(3) > 0).then(|| rng.next(k) as usize);
                let header = (20.0 + rng.next(150) as f64, 10.0 + rng.next(30) as f64);
                group(parent, header)
            })
            .collect();
        let node_group = (0..sizes.len())
            .map(|_| {
                let g = rng.next(count + 2) as usize;
                (g < count as usize).then_some(g)
            })
            .collect();
        Case {
            sizes,
            node_group,
            groups,
            edges: edges.iter().map(GroupEdgeSpec::from).collect(),
        }
    }
    /// Groups G (with child C), H and the empty E, and edges with every kind of group end:
    /// element to group above, below and beside, group to group, member and child group to
    /// their own ancestor, parallel and opposite links, and the empty group.
    fn endpoints(font: f64) -> Case {
        let s = font / 14.0;
        let header = |w: f64| (w * s, 18.0 * s);
        let groups = vec![
            group(None, header(80.0)),    // 0 G
            group(None, header(60.0)),    // 1 H
            group(Some(0), header(50.0)), // 2 C inside G
            group(None, header(40.0)),    // 3 E, empty
        ];
        // a, x, y, z, b, h, c
        let node_group = vec![None, Some(0), Some(2), Some(0), None, Some(1), None];
        let sizes = (0..node_group.len())
            .map(|i| {
                (
                    (70.0 + 11.0 * i as f64) * s,
                    (30.0 + 6.0 * (i % 3) as f64) * s,
                )
            })
            .collect();
        let label = |w: f64| Some((w * s, 14.0 * s));
        let ends = [
            // Ranking chain: a; x, h, E; y, c; z; b.
            (Node(0), Node(1)),
            (Node(1), Node(2)),
            (Node(2), Node(3)),
            (Node(3), Node(4)),
            (Node(0), Node(5)),
            (Node(5), Node(6)),
            // Group ends.
            (Node(0), Group(0)),  // 6: above G: top border
            (Group(0), Node(4)),  // 7: below G: bottom border
            (Node(6), Group(0)),  // 8: beside G: bottom border
            (Group(0), Group(1)), // 9: groups side by side
            (Group(1), Group(0)), // 10: opposite
            (Node(0), Group(0)),  // 11: parallel to 6
            (Node(2), Group(0)),  // 12: member above the last row to its ancestor
            (Node(3), Group(0)),  // 13: member in the last row to its ancestor
            (Group(2), Group(0)), // 14: child group to its ancestor
            (Group(0), Node(1)),  // 15: ancestor to member
            (Node(0), Group(3)),  // 16: to the empty group
            (Group(3), Node(4)),  // 17: from the empty group
            (Group(1), Node(4)),  // 18: group to element below
            (Node(6), Group(1)),  // 19: element below back to the group
        ];
        let edges = ends
            .into_iter()
            .enumerate()
            .map(|(i, (from, to))| GroupEdgeSpec {
                from,
                to,
                label_size: (i % 4 != 1).then(|| label(30.0 + 3.0 * i as f64)).flatten(),
                from_label_size: (i % 2 == 0).then_some((18.0 * s, 12.0 * s)),
                to_label_size: (i % 3 == 0).then_some((22.0 * s, 12.0 * s)),
                to_ranks_first: false,
            })
            .collect();
        Case {
            sizes,
            node_group,
            groups,
            edges,
        }
    }
    /// Random grouped graph where some endpoints are replaced by random groups.
    fn random_ends(seed: u64) -> Case {
        let mut case = random(seed);
        let mut rng = Lcg(seed ^ 0xe4d5);
        let count = case.groups.len() as u64;
        for e in &mut case.edges {
            for end in [&mut e.from, &mut e.to] {
                if rng.next(4) == 0 {
                    *end = Group(rng.next(count) as usize);
                }
            }
            if let (Group(a), Group(b)) = (e.from, e.to)
                && a == b
            {
                e.to = Node(0);
            }
        }
        case
    }
    fn cases() -> Vec<Case> {
        let mut all: Vec<_> = [4.0, 14.0, 48.0, 256.0].into_iter().map(nested).collect();
        all.extend((1..=6).map(random));
        all.extend([4.0, 14.0, 48.0, 256.0].into_iter().map(endpoints));
        // Seed 76 puts an inner-end arrowhead under a nested group's outside end label.
        all.extend((1..=6).chain([76]).map(random_ends));
        all
    }
    fn run(case: &Case) -> (GraphGeometry, Vec<GroupGeometry>) {
        let policies = vec![AttachmentPolicy::Spread; case.sizes.len()];
        layout_grouped(
            &case.sizes,
            &case.node_group,
            &case.groups,
            &case.edges,
            &policies,
            pt(20.0, 20.0),
            &Limits::default(),
        )
        .expect("grouped layout")
    }
    /// Groups containing each node: its innermost group, then the ancestors.
    fn chain(case: &Case, node: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut g = case.node_group[node];
        while let Some(k) = g {
            out.push(k);
            g = case.groups[k].parent;
        }
        out
    }
    /// Whether group `k` strictly contains group `c`.
    fn group_inside(case: &Case, c: usize, k: usize) -> bool {
        let mut g = case.groups[c].parent;
        while let Some(p) = g {
            if p == k {
                return true;
            }
            g = case.groups[p].parent;
        }
        false
    }
    fn bottom(b: &Bounds) -> f64 {
        b.y + b.height
    }
    /// Route guarantees for node and group ends: orthogonal routes that end on their node or
    /// on the facing group border, with a vertical final segment that leaves room for an
    /// arrowhead and points into the border; no route enters a node envelope; labels keep
    /// 4 units from nodes, stay clear of border-end arrowheads and are pairwise disjoint.
    fn assert_routes(case: &Case, g: &GraphGeometry, groups: &[GroupGeometry]) {
        for (i, a) in g.nodes.iter().enumerate() {
            for b in &g.nodes[i + 1..] {
                let corner = pt(b.x + b.width, b.y + b.height);
                assert!(!interior_hit(a, pt(b.x, b.y), corner, 1.0), "nodes overlap");
            }
        }
        let mut heads = Vec::new();
        for (index, (e, spec)) in g.edges.iter().zip(&case.edges).enumerate() {
            let n = e.points.len();
            assert!(n >= 2, "edge {index} has no route");
            if let (Node(a), Node(b)) = (spec.from, spec.to)
                && a == b
            {
                assert_eq!(n, 5);
            }
            for (end, other, point, next) in [
                (spec.from, spec.to, e.points[0], e.points[1]),
                (spec.to, spec.from, e.points[n - 1], e.points[n - 2]),
            ] {
                let k = match end {
                    Node(id) => {
                        assert!(touches(&g.nodes[id], point), "edge {index} misses node");
                        continue;
                    }
                    Group(k) => k,
                };
                let b = groups[k].bounds;
                let inner = match other {
                    Node(m) => chain(case, m).contains(&k),
                    Group(c) => group_inside(case, c, k),
                };
                let other_bottom = match other {
                    Node(m) => bottom(&g.nodes[m]),
                    Group(c) => bottom(&groups[c].bounds),
                };
                let top = !inner && other_bottom < b.y;
                let y = if top { b.y } else { bottom(&b) };
                assert!((point.y - y).abs() < 0.01, "edge {index} misses border");
                assert!(
                    point.x > b.x && point.x < b.x + b.width,
                    "edge {index} off border"
                );
                assert!(
                    (next.x - point.x).abs() < 1e-9,
                    "edge {index} final not vertical"
                );
                assert_eq!(next.y < point.y, top || inner, "edge {index} direction");
                let length = (next.y - point.y).abs();
                assert!(length >= 9.0, "edge {index} has no arrowhead room");
                let tip = if next.y < point.y { -9.0 } else { 9.0 };
                heads.push((
                    index,
                    Bounds {
                        x: point.x - 5.0,
                        y: point.y.min(point.y + tip),
                        width: 10.0,
                        height: 9.0,
                    },
                ));
            }
            let last = n - 2;
            for (i, s) in e.points.windows(2).enumerate() {
                let orthogonal = (s[0].x - s[1].x).abs() < 1e-9 || (s[0].y - s[1].y).abs() < 1e-9;
                assert!(orthogonal, "diagonal {:?}", e.points);
                let at_node = (i == 0 && matches!(spec.from, Node(_)))
                    || (i == last && matches!(spec.to, Node(_)));
                for b in &g.nodes {
                    assert!(
                        !interior_hit(b, s[0], s[1], -0.01),
                        "edge {index} enters node"
                    );
                    if !at_node {
                        assert!(
                            !interior_hit(b, s[0], s[1], 0.01),
                            "edge {index} touches node"
                        );
                    }
                }
            }
        }
        let all: Vec<Bounds> = g.edges.iter().flat_map(labels).collect();
        for (i, l) in all.iter().enumerate() {
            let corner = pt(l.x + l.width, l.y + l.height);
            let owner = target_label_owner(&g.edges, &g.nodes, *l);
            for (k, b) in g.nodes.iter().enumerate() {
                let gap = if owner == Some(k) {
                    BESIDE_OWNER_GAP
                } else {
                    4.0
                };
                assert!(
                    !interior_hit(b, pt(l.x, l.y), corner, gap - 0.01),
                    "label near node"
                );
            }
            for h in &heads {
                assert!(
                    !interior_hit(&h.1, pt(l.x, l.y), corner, -0.01),
                    "label {l:?} on arrowhead {h:?}"
                );
            }
            for b in &all[i + 1..] {
                let c = pt(b.x + b.width, b.y + b.height);
                assert!(!interior_hit(l, pt(b.x, b.y), c, -0.01), "labels overlap");
            }
        }
    }
    fn members(case: &Case, g: usize) -> Vec<usize> {
        (0..case.sizes.len())
            .filter(|i| chain(case, *i).contains(&g))
            .collect()
    }
    fn inside(inner: &Bounds, outer: &Bounds, pad: f64) -> bool {
        inner.x - outer.x >= pad
            && inner.y - outer.y >= pad
            && outer.x + outer.width - (inner.x + inner.width) >= pad
            && outer.y + outer.height - (inner.y + inner.height) >= pad
    }
    #[test]
    fn groups_contain_members_with_padding() {
        for case in cases() {
            let (g, groups) = run(&case);
            assert_eq!(groups.len(), case.groups.len());
            assert_eq!(g.nodes.len(), case.sizes.len());
            for (node, b) in g.nodes.iter().enumerate() {
                for k in chain(&case, node) {
                    assert!(inside(b, &groups[k].bounds, 8.0), "node {node} in {k}");
                }
            }
            assert_routes(&case, &g, &groups);
        }
    }
    #[test]
    fn nested_groups_are_strictly_inside_parents() {
        for case in cases() {
            let (_, groups) = run(&case);
            for (k, spec) in case.groups.iter().enumerate() {
                if let Some(p) = spec.parent {
                    assert!(inside(&groups[k].bounds, &groups[p].bounds, 1.0));
                }
            }
        }
    }
    #[test]
    fn sibling_groups_are_disjoint() {
        for case in cases() {
            let (_, groups) = run(&case);
            for a in 0..groups.len() {
                for b in a + 1..groups.len() {
                    if case.groups[a].parent != case.groups[b].parent {
                        continue;
                    }
                    let (p, q) = (groups[a].bounds, groups[b].bounds);
                    // Disjoint column bands imply disjoint x ranges in every row.
                    assert!(p.x + p.width <= q.x || q.x + q.width <= p.x, "{a} {b}");
                    assert!(!interior_hit(
                        &p,
                        pt(q.x, q.y),
                        pt(q.x + q.width, q.y + q.height),
                        0.0
                    ));
                }
            }
        }
    }
    #[test]
    fn members_are_contiguous_per_row() {
        for case in cases() {
            let (g, _) = run(&case);
            let mut tops: Vec<f64> = g.nodes.iter().map(|b| b.y).collect();
            tops.sort_by(f64::total_cmp);
            tops.dedup();
            for top in tops {
                let mut row: Vec<usize> = (0..g.nodes.len())
                    .filter(|i| g.nodes[*i].y == top)
                    .collect();
                row.sort_by(|a, b| g.nodes[*a].x.total_cmp(&g.nodes[*b].x));
                for k in 0..case.groups.len() {
                    let hits: Vec<usize> = row
                        .iter()
                        .enumerate()
                        .filter(|(_, id)| chain(&case, **id).contains(&k))
                        .map(|(i, _)| i)
                        .collect();
                    if let (Some(first), Some(last)) = (hits.first(), hits.last()) {
                        assert_eq!(last - first + 1, hits.len(), "group {k} split");
                    }
                }
            }
        }
    }
    #[test]
    fn headers_are_inside_and_clear() {
        for case in cases() {
            let (g, groups) = run(&case);
            let edge_labels: Vec<Bounds> = g.edges.iter().flat_map(labels).collect();
            for (k, geom) in groups.iter().enumerate() {
                let h = geom.header;
                assert_eq!((h.width, h.height), case.groups[k].header_size);
                assert!(inside(&h, &geom.bounds, 0.0), "header {k} outside");
                for m in members(&case, k) {
                    assert!(h.y + h.height < g.nodes[m].y, "header {k} below member");
                }
                let corner = pt(h.x + h.width, h.y + h.height);
                for b in g.nodes.iter().chain(&edge_labels) {
                    assert!(!interior_hit(b, pt(h.x, h.y), corner, -0.01), "header {k}");
                }
                // Header text stays readable: no route segment crosses it.
                for (index, e) in g.edges.iter().enumerate() {
                    for s in e.points.windows(2) {
                        assert!(
                            !interior_hit(&h, s[0], s[1], 1.0),
                            "edge {index} crosses header {k}: {:?}",
                            e.points
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn empty_groups_get_minimum_size() {
        for case in cases() {
            let (_, groups) = run(&case);
            for (k, geom) in groups.iter().enumerate() {
                let b = geom.bounds;
                assert!(b.width >= case.groups[k].min_size.0);
                if members(&case, k).is_empty() {
                    assert!(b.height >= case.groups[k].min_size.1, "group {k}");
                }
            }
        }
        // The nested fixture has two empty groups, one of them nested.
        let case = nested(14.0);
        assert!(members(&case, 4).is_empty() && members(&case, 5).is_empty());
    }
    #[test]
    fn ungrouped_layout_is_unchanged() {
        for seed in 1..=12 {
            let (sizes, edges) = stress_graph(seed, 40, 90);
            let mut rng = Lcg(seed);
            let mixed: Vec<_> = (0..sizes.len())
                .map(|_| {
                    if rng.next(2) == 0 {
                        AttachmentPolicy::Spread
                    } else {
                        AttachmentPolicy::Cardinal
                    }
                })
                .collect();
            let spread = vec![AttachmentPolicy::Spread; sizes.len()];
            for policies in [&spread, &mixed] {
                for origin in [pt(20.0, 20.0), pt(35.0, 61.5)] {
                    let limits = Limits::default();
                    let flat =
                        layout_geometry_with_attachments(&sizes, &edges, policies, origin, &limits)
                            .unwrap();
                    let ends: Vec<_> = edges.iter().map(GroupEdgeSpec::from).collect();
                    let (grouped, groups) = layout_grouped(
                        &sizes,
                        &vec![None; sizes.len()],
                        &[],
                        &ends,
                        policies,
                        origin,
                        &limits,
                    )
                    .unwrap();
                    assert_eq!(grouped, flat, "seed {seed}");
                    assert!(groups.is_empty());
                }
            }
        }
    }
    #[test]
    fn invalid_group_trees_are_rejected() {
        let limits = Limits::default();
        let sizes = [(10.0, 10.0), (10.0, 10.0)];
        let policies = [AttachmentPolicy::Spread; 2];
        let attempt = |node_group: &[Option<usize>], groups: &[GroupSpec]| {
            layout_grouped(
                &sizes,
                node_group,
                groups,
                &[],
                &policies,
                pt(0.0, 0.0),
                &limits,
            )
            .unwrap_err()
            .code
        };
        let ok = || group(None, (10.0, 10.0));
        // Parents must be earlier groups: self, forward and out-of-range parents fail.
        for parent in [0, 1, 5] {
            let groups = [group(Some(parent), (10.0, 10.0)), ok()];
            let code = attempt(&[None, None], &groups);
            assert_eq!(code, DiagnosticCode::UnknownIdentifier, "{parent}");
        }
        let code = attempt(&[Some(2), None], &[ok(), ok()]);
        assert_eq!(code, DiagnosticCode::UnknownIdentifier);
        let code = attempt(&[None], &[ok()]);
        assert_eq!(code, DiagnosticCode::InvalidMetrics);
        for bad in [(f64::NAN, 1.0), (-1.0, 1.0), (1.0, f64::INFINITY)] {
            let header = GroupSpec {
                parent: None,
                header_size: bad,
                min_size: (1.0, 1.0),
            };
            assert_eq!(
                attempt(&[None, None], &[header]),
                DiagnosticCode::InvalidMetrics
            );
            let min = GroupSpec {
                parent: None,
                header_size: (1.0, 1.0),
                min_size: bad,
            };
            assert_eq!(
                attempt(&[None, None], &[min]),
                DiagnosticCode::InvalidMetrics
            );
        }
        let err = layout_grouped(
            &[(f64::NAN, 1.0)],
            &[None],
            &[ok()],
            &[],
            &policies[..1],
            pt(0.0, 0.0),
            &limits,
        )
        .unwrap_err();
        assert_eq!(err.code, DiagnosticCode::InvalidMetrics);
    }
    #[test]
    fn deep_group_trees_are_iterative() {
        // A small stack makes any recursion over the 10,000-level tree overflow.
        let worker = std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn(|| {
                let depth: usize = 10_000;
                let groups: Vec<_> = (0..depth)
                    .map(|k| group(k.checked_sub(1), (30.0, 12.0)))
                    .collect();
                let sizes = vec![(40.0, 20.0); 3];
                let node_group = [Some(depth - 1), Some(depth / 2), None];
                let edges = [
                    GroupEdgeSpec {
                        from: Node(0),
                        to: Group(depth - 1),
                        label_size: Some((20.0, 10.0)),
                        from_label_size: None,
                        to_label_size: None,
                        to_ranks_first: false,
                    },
                    GroupEdgeSpec {
                        from: Group(depth / 2),
                        to: Node(2),
                        label_size: None,
                        from_label_size: None,
                        to_label_size: None,
                        to_ranks_first: false,
                    },
                ];
                let policies = [AttachmentPolicy::Spread; 3];
                match layout_grouped(
                    &sizes,
                    &node_group,
                    &groups,
                    &edges,
                    &policies,
                    pt(0.0, 0.0),
                    &Limits::default(),
                ) {
                    Ok((g, groups)) => {
                        assert_eq!(groups.len(), depth);
                        assert!(g.nodes.iter().all(|b| b.x.is_finite() && b.y.is_finite()));
                    }
                    Err(e) => assert_eq!(e.code, DiagnosticCode::ResourceLimit),
                }
            })
            .unwrap();
        worker.join().expect("no stack overflow");
    }
    #[test]
    fn group_ends_attach_to_the_facing_border() {
        for font in [4.0, 14.0, 48.0, 256.0] {
            let case = endpoints(font);
            let (g, groups) = run(&case);
            assert_routes(&case, &g, &groups);
            let (big, a, b) = (groups[0].bounds, g.nodes[0], g.nodes[4]);
            let first = |e: usize| g.edges[e].points[0];
            let last = |e: usize| *g.edges[e].points.last().unwrap();
            // a is above G and b below it; a member's own-ancestor end is on the inside.
            assert!(bottom(&a) < big.y && bottom(&big) < b.y);
            assert_eq!(last(6).y, big.y);
            assert_eq!(first(7).y, bottom(&big));
            assert_eq!(last(8).y, bottom(&big));
            for e in [12, 13, 14] {
                let p = g.edges[e].points.len();
                assert_eq!(last(e).y, bottom(&big), "edge {e}");
                assert!(
                    g.edges[e].points[p - 2].y < bottom(&big),
                    "edge {e} from inside"
                );
            }
            assert_eq!(first(14).y, bottom(&groups[2].bounds));
            assert_eq!(first(15).y, bottom(&big));
            assert!(touches(&g.nodes[1], last(15)));
        }
    }
    #[test]
    fn parallel_and_opposite_group_links_differ() {
        let case = endpoints(14.0);
        let (g, _) = run(&case);
        for (i, a) in g.edges.iter().enumerate() {
            for b in &g.edges[i + 1..] {
                assert_ne!(a.points, b.points);
                let mut reversed = b.points.clone();
                reversed.reverse();
                assert_ne!(a.points, reversed);
            }
        }
    }
    #[test]
    fn empty_group_ends_use_the_placeholder() {
        let case = endpoints(14.0);
        let (g, groups) = run(&case);
        let empty = groups[3].bounds;
        assert!(empty.width >= 160.0 && empty.height >= 60.0);
        // a -> E ranks E below a, and E -> b keeps it above b.
        assert!(bottom(&g.nodes[0]) < empty.y && bottom(&empty) < g.nodes[4].y);
        assert_eq!(g.edges[16].points.last().unwrap().y, empty.y);
        assert_eq!(g.edges[17].points[0].y, bottom(&empty));
    }
    #[test]
    fn group_self_relations_and_bad_ends_are_rejected() {
        let case = endpoints(14.0);
        let policies = vec![AttachmentPolicy::Spread; case.sizes.len()];
        let attempt = |from: GraphEnd, to: GraphEnd| {
            let edges = [GroupEdgeSpec {
                from,
                to,
                label_size: None,
                from_label_size: None,
                to_label_size: None,
                to_ranks_first: false,
            }];
            layout_grouped(
                &case.sizes,
                &case.node_group,
                &case.groups,
                &edges,
                &policies,
                pt(0.0, 0.0),
                &Limits::default(),
            )
            .map(|_| ())
            .map_err(|e| e.code)
        };
        // The C4 validator rejects a boundary related to itself before layout; the geometry
        // rejects it too.
        assert_eq!(
            attempt(Group(2), Group(2)),
            Err(DiagnosticCode::UnsupportedFeature)
        );
        assert_eq!(
            attempt(Group(4), Node(0)),
            Err(DiagnosticCode::UnknownIdentifier)
        );
        assert_eq!(
            attempt(Node(0), Node(7)),
            Err(DiagnosticCode::UnknownIdentifier)
        );
        assert_eq!(attempt(Group(2), Group(0)), Ok(()));
    }
}
