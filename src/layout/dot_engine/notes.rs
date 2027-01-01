//! Graph notes for the dot-engine backend (slice 8).
//!
//! Every probe value here was captured from the pinned jar and recorded in
//! `tests/reference/dot-engine/EVIDENCE.md` ("Graph-notes probes"): a note is a
//! plain `shape=rect` DOT node allocated after the family's nodes (in note
//! order) and printed after the root-level node section, before any clusters,
//! and is joined to its target by a connector edge allocated after the family
//! edges (in note order). The connector direction and rank hint depend on the
//! side: left/top notes point at the target (`note->target`, left `minlen=0`,
//! top `minlen=1`), right/bottom notes point away (`target->note`, right
//! `minlen=0`, bottom `minlen=1`). Left/right connectors therefore rank with
//! their target; top/bottom sit one rank away. The jar draws the connector as
//! a spike folded into the note's own path (or, when the note sits far from
//! its target, one solid spline); dot mode draws a dashed spline instead —
//! the geometry tier exempts note connector splines for that reason, and pins
//! the note box itself through its dimensions and text baselines.
//!
//! The scene half keeps the orthogonal note path's owner mapping
//! ([`Owner::Note`] per note, in note order) and draws the box with the
//! presentation note fill and role `"note"`; only the text metrics and
//! baseline convention are the jar's (size 13, left pad 6, top pad 5).

use super::common::{self, LABEL_SIZE, hex_color, inches, line_height, uid};
use crate::layout::{font_metrics, text};
use crate::{Bounds, Diagnostic, GraphNote, GraphNoteSide, Owner, Scene, TextMeasurer};

/// Left pad between the note text and the box edge (probed: text x = box x + 6).
const TEXT_LEFT_PAD: f64 = 6.0;
/// Top pad between the box edge and the first line's ascent (probed: first
/// baseline = box y + 5 + logical ascent at 13).
const TEXT_TOP_PAD: f64 = 5.0;
/// Box width = widest text line at 13 + 21 (probed exact on every fixture).
const WIDTH_PAD: f64 = 21.0;
/// Box height = line count × line height at 13 + 10 (probed exact).
const HEIGHT_PAD: f64 = 10.0;

/// A measured note box in pixels.
#[derive(Clone, Copy)]
pub(crate) struct Dimensions {
    pub width: f64,
    pub height: f64,
}

/// The jar's DOT box for `note`: text at [`LABEL_SIZE`], widest line + 21 wide,
/// one line height per line + 10 tall.
pub(crate) fn dimensions(note: &GraphNote) -> Dimensions {
    let mut width: f64 = 0.0;
    let mut lines = 0usize;
    for line in note.text.split('\n') {
        width = width.max(font_metrics::measure(line, LABEL_SIZE).width);
        lines += 1;
    }
    Dimensions {
        width: width + WIDTH_PAD,
        height: lines as f64 * line_height(LABEL_SIZE) + HEIGHT_PAD,
    }
}

/// Emits the note's DOT node line: a plain `shape=rect` with no label.
pub(crate) fn note_node(out: &mut String, note: &GraphNote, color: u32) {
    let dimensions = dimensions(note);
    out.push_str(&format!(
        "{uid} [shape=rect,label=\"\",width={width},height={height},color=\"{color}\"];\n",
        uid = uid(color),
        width = inches(dimensions.width),
        height = inches(dimensions.height),
        color = hex_color(color),
    ));
}

/// The connector's DOT endpoints in combined node-index space (family nodes
/// first, then note `note_index`), plus its `minlen`. Left/top point at the
/// target, right/bottom point away; left/right are `minlen=0` (same rank),
/// top/bottom `minlen=1`.
pub(crate) fn connector(
    note: &GraphNote,
    note_index: usize,
    node_count: usize,
) -> ((usize, usize), u32) {
    let note_node = node_count + note_index;
    match note.side {
        GraphNoteSide::Left => ((note_node, note.target), 0),
        GraphNoteSide::Right => ((note.target, note_node), 0),
        GraphNoteSide::Top => ((note_node, note.target), 1),
        GraphNoteSide::Bottom => ((note.target, note_node), 1),
    }
}

/// The note connector slots (family edge count + note index) split by print
/// section: horizontal (left/right, `minlen=0`, lines0) and vertical
/// (top/bottom, `minlen=1`, lines1), each in note order.
pub(crate) fn note_slots(
    notes: &[GraphNote],
    family_edge_count: usize,
) -> (Vec<usize>, Vec<usize>) {
    let mut horizontal = Vec::new();
    let mut vertical = Vec::new();
    for (index, note) in notes.iter().enumerate() {
        match note.side {
            GraphNoteSide::Left | GraphNoteSide::Right => {
                horizontal.push(family_edge_count + index)
            }
            GraphNoteSide::Top | GraphNoteSide::Bottom => vertical.push(family_edge_count + index),
        }
    }
    (horizontal, vertical)
}

fn color_of(node_colors: &[u32], note_colors: &[u32], combined: usize) -> u32 {
    if combined < node_colors.len() {
        node_colors[combined]
    } else {
        note_colors
            .get(combined - node_colors.len())
            .copied()
            .expect("note connector endpoint out of range")
    }
}

/// Emits the note's connector edge line with the pre-allocated line color.
pub(crate) fn push_connector(
    out: &mut String,
    note: &GraphNote,
    note_index: usize,
    node_count: usize,
    node_colors: &[u32],
    note_colors: &[u32],
    line: u32,
) {
    let ((start, end), minlen) = connector(note, note_index, node_count);
    out.push_str(&format!(
        "{start}->{end}[arrowtail=none,arrowhead=none,minlen={minlen},color=\"{color}\"];\n",
        start = uid(color_of(node_colors, note_colors, start)),
        end = uid(color_of(node_colors, note_colors, end)),
        color = hex_color(line),
    ));
}

/// Draws note boxes and their text onto `scene`. `note_bounds` are the tails of
/// the placed node geometry belonging to the notes, in note order. Connectors
/// are drawn as dashed splines by [`super::common::render_placed_common`] from
/// the placed edges; each note's primitives keep the orthogonal note path's
/// `Owner::Note(k)` mapping.
pub(crate) fn draw<M: TextMeasurer>(
    scene: &mut Scene,
    m: &text::TextLayout<'_, M>,
    notes: &[GraphNote],
    note_bounds: &[Bounds],
) -> Result<(), Diagnostic> {
    let note_m = m.role(LABEL_SIZE);
    for (index, (note, bounds)) in notes.iter().zip(note_bounds).enumerate() {
        scene.with_owner(Owner::Note(index), |scene| {
            scene.rect(*bounds, &scene.presentation().note_fill.clone(), "note")?;
            for (line_index, line) in note.text.split('\n').enumerate() {
                let baseline = bounds.y
                    + TEXT_TOP_PAD
                    + common::jar_ascent(LABEL_SIZE)
                    + line_index as f64 * line_height(LABEL_SIZE);
                let top = baseline - text::measure(&note_m, line)?.ascent;
                text::draw(scene, &note_m, line, bounds.x + TEXT_LEFT_PAD, top)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::source::SourceSpan;

    fn note(side: GraphNoteSide, text: &str) -> GraphNote {
        GraphNote {
            target: 1,
            side,
            text: text.to_string(),
            span: SourceSpan {
                source: String::new(),
                start: 0,
                end: 0,
                line: 1,
                column: 1,
            },
            context: Vec::new(),
        }
    }

    #[test]
    fn dimensions_match_pinned_jar() {
        // "left note" (46.255371 px at 13) → 67.255371 × 26.3515625;
        // two lines → 88.22168 × 42.703125 (see EVIDENCE.md).
        let single = dimensions(&note(GraphNoteSide::Left, "left note"));
        assert!((single.width - 67.255371).abs() < 1e-6);
        assert!((single.height - 26.3515625).abs() < 1e-9);
        let block = dimensions(&note(GraphNoteSide::Top, "top line one\ntop line two"));
        assert!((block.width - 88.22168).abs() < 1e-6);
        assert!((block.height - 42.703125).abs() < 1e-9);
    }

    #[test]
    fn connector_direction_and_minlen_per_side() {
        assert_eq!(
            connector(&note(GraphNoteSide::Left, "x"), 0, 4),
            ((4, 1), 0)
        );
        assert_eq!(
            connector(&note(GraphNoteSide::Right, "x"), 2, 4),
            ((1, 6), 0)
        );
        assert_eq!(connector(&note(GraphNoteSide::Top, "x"), 1, 4), ((5, 1), 1));
        assert_eq!(
            connector(&note(GraphNoteSide::Bottom, "x"), 3, 4),
            ((1, 7), 1)
        );
    }

    #[test]
    fn note_node_line_is_a_plain_rect() {
        let mut out = String::new();
        note_node(&mut out, &note(GraphNoteSide::Right, "right note"), 11);
        assert_eq!(
            out,
            "sh0011 [shape=rect,label=\"\",width=1.044481,height=0.365994,color=\"#00000B\"];\n"
        );
    }
}
