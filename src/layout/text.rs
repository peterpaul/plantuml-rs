use crate::domain::scene::pt;
use crate::{Diagnostic, DiagnosticCode, Primitive, Scene, TextMeasurer, TextMetrics, TextStyle};
use std::sync::OnceLock;
static FACE: OnceLock<ttf_parser::Face<'static>> = OnceLock::new();
pub(crate) struct TextLayout<'a, M> {
    measurer: &'a M,
    pub(crate) presentation: &'a crate::Presentation,
    style: TextStyle,
}
impl<'a, M: TextMeasurer> TextLayout<'a, M> {
    pub(crate) fn new(measurer: &'a M, presentation: &'a crate::Presentation) -> Self {
        Self {
            measurer,
            presentation,
            style: TextStyle {
                size: presentation.font_size,
                color: presentation.text_color.clone(),
                ..TextStyle::default()
            },
        }
    }
}
pub struct BundledFont;
impl TextMeasurer for BundledFont {
    fn measure(&self, text: &str, style: &TextStyle) -> Result<TextMetrics, Diagnostic> {
        let face = FACE.get_or_init(|| {
            ttf_parser::Face::parse(
                include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf"),
                0,
            )
            .expect("bundled font is valid")
        });
        let scale = style.size / f64::from(face.units_per_em());
        let width = text
            .chars()
            .map(|c| {
                face.glyph_index(c)
                    .and_then(|g| face.glyph_hor_advance(g))
                    .unwrap_or(face.units_per_em() / 2) as f64
                    * scale
            })
            .sum();
        Ok(TextMetrics {
            width,
            ascent: f64::from(face.ascender()) * scale,
            descent: -f64::from(face.descender()) * scale,
        })
    }
}
pub(crate) fn measure(
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
) -> Result<TextMetrics, Diagnostic> {
    let metrics = m.measurer.measure(text, &m.style)?;
    if ![metrics.width, metrics.ascent, metrics.descent]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0)
        || metrics.ascent + metrics.descent <= 0.0
    {
        return Err(Diagnostic::new(
            DiagnosticCode::InvalidMetrics,
            "text measurer returned invalid geometry",
        ));
    }
    Ok(metrics)
}
pub(crate) fn dimensions(
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
) -> Result<(f64, f64), Diagnostic> {
    let mut width: f64 = 0.0;
    let mut height = 0.0;
    for line in text.split('\n') {
        let t = measure(m, line)?;
        width = width.max(t.width);
        height += t.ascent + t.descent + 4.0;
    }
    Ok((width, height))
}
pub(crate) fn draw(
    scene: &mut Scene,
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
    x: f64,
    top: f64,
) -> Result<(), Diagnostic> {
    let mut y = top;
    for line in text.split('\n') {
        let metrics = measure(m, line)?;
        scene.push(Primitive::Text {
            position: pt(x, y + metrics.ascent),
            text: line.into(),
            style: m.style.clone(),
            metrics,
        })?;
        y += metrics.ascent + metrics.descent + 4.0;
    }
    Ok(())
}
