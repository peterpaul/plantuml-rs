//! Notes on graph-family nodes (decision D8). Each note is an extra measured node appended after
//! the family nodes, joined to its target by an extra connector edge appended after the family
//! edges, so ranking and routing keep it in a gap row beside the target. Notes are never drawn
//! beside a node directly, which keeps the shared geometry free of side constraints.
use super::graph_core::{AttachmentPolicy, EdgeGeometry, GraphEdgeSpec};
use super::text;
use crate::{Bounds, Diagnostic, GraphNote, GraphNoteSide, Owner, Scene, TextMeasurer};

/// Padding between a note's text and its box edge.
const PAD: f64 = 6.0;

/// Appends one measured node and one connector spec per note. Must run after the family's own
/// node sizes, policies and edge specs are complete, and before layout. A family without notes
/// leaves its inputs unchanged.
pub(crate) fn extend(
    notes: &[GraphNote],
    sizes: &mut Vec<(f64, f64)>,
    policies: &mut Vec<AttachmentPolicy>,
    specs: &mut Vec<GraphEdgeSpec>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
) -> Result<(), Diagnostic> {
    for note in notes {
        let (w, h) = text::dimensions(m, &note.text)?;
        let node = sizes.len();
        sizes.push((w + 2.0 * PAD, h + 2.0 * PAD));
        policies.push(AttachmentPolicy::Spread);
        // Top and left notes rank before their target; bottom and right notes rank after it.
        let (from, to) = match note.side {
            GraphNoteSide::Top | GraphNoteSide::Left => (node, note.target),
            GraphNoteSide::Bottom | GraphNoteSide::Right => (note.target, node),
        };
        specs.push(GraphEdgeSpec {
            from,
            to,
            label_size: None,
            from_label_size: None,
            to_label_size: None,
            to_ranks_first: false,
        });
    }
    Ok(())
}

/// Draws note boxes and their dashed connectors. `note_nodes` and `note_routes` are the tails of
/// the node and edge geometry that belong to the notes, in note order; family entries come first.
pub(crate) fn draw(
    scene: &mut Scene,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    notes: &[GraphNote],
    note_nodes: &[Bounds],
    note_routes: &[EdgeGeometry],
) -> Result<(), Diagnostic> {
    for (k, ((note, b), route)) in notes.iter().zip(note_nodes).zip(note_routes).enumerate() {
        scene.with_owner(Owner::Note(k), |scene| {
            scene.line(route.points.clone(), true)?;
            scene.rect(*b, &scene.presentation().note_fill.clone(), "note")?;
            text::draw(scene, m, &note.text, b.x + PAD, b.y + PAD)
        })?;
    }
    Ok(())
}
