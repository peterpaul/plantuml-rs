use super::text;
use crate::{ComponentDiagram, Diagnostic, Limits, Scene, TextMeasurer};
pub(crate) fn layout(
    _c: &ComponentDiagram,
    _title: Option<&str>,
    m: &text::TextLayout<'_, impl TextMeasurer>,
    limits: &Limits,
) -> Result<Scene, Diagnostic> {
    Ok(Scene::new(limits, m.presentation))
}
