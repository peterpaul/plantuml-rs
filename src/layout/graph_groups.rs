//! Compound graph geometry: nested groups as fixed horizontal column bands.
//!
//! Nodes keep their global ranks. Every group owns one horizontal band across all rows;
//! sibling bands sit side by side inside their parent's band, so siblings are disjoint and
//! members are contiguous in every row. Headers and bottom padding are reserved in the gap
//! margins next to the existing label rows, and routing is the unchanged graph router:
//! group borders are not obstacles.
#![allow(dead_code)] // Used by the C4 renderer in a later slice.
use super::graph_core::{
    AttachmentPolicy, COLUMN_GAP, GraphEdgeSpec, GraphGeometry, check_inputs, layout_core,
    valid_size,
};
use crate::{Bounds, Diagnostic, DiagnosticCode, Limits, Point};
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
const GROUP_PAD: f64 = 12.0;
/// Vertical distance between nested bottom borders that share one gap.
const BORDER_STEP: f64 = 12.0;
/// Space above and below a header inside its reserved level.
const HEADER_PAD: f64 = 6.0;
/// Lay out a graph whose nodes belong to nested groups.
///
/// `node_group` holds each node's innermost group. Results keep the input node and group
/// indexes. With no groups the node and edge geometry equals
/// [`layout_geometry_with_attachments`](super::graph_core::layout_geometry_with_attachments).
pub(crate) fn layout_grouped(
    sizes: &[(f64, f64)],
    node_group: &[Option<usize>],
    groups: &[GroupSpec],
    edges: &[GraphEdgeSpec],
    attachments: &[AttachmentPolicy],
    origin: Point,
    limits: &Limits,
) -> Result<(GraphGeometry, Vec<GroupGeometry>), Diagnostic> {
    check_inputs(sizes, edges)?;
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
    let mut plan = GroupPlan::new(node_group, groups);
    let mut all_sizes = sizes.to_vec();
    all_sizes.extend(plan.placeholders.iter().map(|g| groups[*g].min_size));
    let mut policies = attachments.to_vec();
    policies.resize(all_sizes.len(), AttachmentPolicy::Spread);
    let (mut geometry, frames) = layout_core(
        &all_sizes,
        edges,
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
    pub height: f64,
    pub top_margin: f64,
    pub bottom_margin: f64,
}
/// One reserved header level of a gap: depth, height and the height of deeper levels.
#[derive(Clone, Copy)]
struct Level {
    depth: usize,
    height: f64,
    below: f64,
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
    preorder: Vec<usize>,
    depth: Vec<usize>,
    roots: Vec<usize>,
    children: Vec<Vec<usize>>,
    /// First and last occupied row per group.
    spans: Vec<(usize, usize)>,
    /// Per gap: depths of groups whose last row is above it, deepest first.
    ends: Vec<Vec<usize>>,
    /// Per gap: header levels of groups whose first row is below it, deepest first.
    starts: Vec<Vec<Level>>,
    /// Band x and width per group.
    bands: Vec<(f64, f64)>,
}
impl<'a> GroupPlan<'a> {
    fn new(node_group: &[Option<usize>], groups: &'a [GroupSpec]) -> Self {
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
        let real = node_group.len();
        let mut all_groups = node_group.to_vec();
        all_groups.extend(placeholders.iter().map(|g| Some(*g)));
        Self {
            groups,
            node_group: all_groups,
            real,
            placeholders,
            preorder,
            depth,
            roots,
            children,
            spans: Vec::new(),
            ends: Vec::new(),
            starts: Vec::new(),
            bands: Vec::new(),
        }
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
            row.retain(|id| *id < real);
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
            rows[anchor[*g]].push(real + i);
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
    /// nearest the row; siblings at one depth share a level.
    pub(super) fn reserves(&mut self, gap_count: usize) -> Vec<(f64, f64)> {
        let mut ends = vec![Vec::new(); gap_count];
        let mut starts = vec![Vec::new(); gap_count];
        for (k, &(lo, hi)) in self.spans.iter().enumerate() {
            ends[hi + 1].push(self.depth[k]);
            starts[lo].push(Level {
                depth: self.depth[k],
                height: self.groups[k].header_size.1 + 2.0 * HEADER_PAD,
                below: 0.0,
            });
        }
        for list in &mut ends {
            list.sort_unstable_by(|a, b| b.cmp(a));
            list.dedup();
        }
        for list in &mut starts {
            list.sort_by(|a, b| b.depth.cmp(&a.depth).then(b.height.total_cmp(&a.height)));
            list.dedup_by_key(|l| l.depth);
            let mut below = 0.0;
            for level in list.iter_mut() {
                level.below = below;
                below += level.height;
            }
        }
        let reserves = ends
            .iter()
            .zip(&starts)
            .map(|(e, s)| {
                let heads = s.last().map_or(0.0, |l| l.below + l.height);
                (e.len() as f64 * BORDER_STEP, heads)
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
            .map(|(k, &(lo, hi))| {
                let depth = self.depth[k];
                let (x, width) = self.bands[k];
                let top_frame = &frames[lo];
                let levels = &self.starts[lo];
                let level = levels[levels
                    .binary_search_by(|l| depth.cmp(&l.depth))
                    .expect("header level reserved")];
                let base = top_frame.y + top_frame.height - top_frame.bottom_margin;
                let top = base - level.below - level.height;
                let bottom_frame = &frames[hi + 1];
                let step = self.ends[hi + 1]
                    .binary_search_by(|d| depth.cmp(d))
                    .expect("bottom border reserved");
                let bottom = bottom_frame.y + bottom_frame.top_margin + step as f64 * BORDER_STEP;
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
        Lcg, assert_core_guarantees, interior_hit, labels, stress_graph,
    };
    struct Case {
        sizes: Vec<(f64, f64)>,
        node_group: Vec<Option<usize>>,
        groups: Vec<GroupSpec>,
        edges: Vec<GraphEdgeSpec>,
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
        .map(|(i, (from, to))| GraphEdgeSpec {
            from,
            to,
            label_size: label(40.0 + i as f64),
            from_label_size: (i % 2 == 0).then_some((20.0 * s, 14.0 * s)),
            to_label_size: (i % 3 == 0).then_some((24.0 * s, 14.0 * s)),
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
            edges,
        }
    }
    fn cases() -> Vec<Case> {
        let mut all: Vec<_> = [4.0, 14.0, 48.0, 256.0].into_iter().map(nested).collect();
        all.extend((1..=6).map(random));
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
            assert_core_guarantees(&g, &case.edges);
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
                    let (grouped, groups) = layout_grouped(
                        &sizes,
                        &vec![None; sizes.len()],
                        &[],
                        &edges,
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
                    GraphEdgeSpec {
                        from: 0,
                        to: 1,
                        label_size: Some((20.0, 10.0)),
                        from_label_size: None,
                        to_label_size: None,
                    },
                    GraphEdgeSpec {
                        from: 1,
                        to: 2,
                        label_size: None,
                        from_label_size: None,
                        to_label_size: None,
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
}
