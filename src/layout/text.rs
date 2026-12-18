use crate::domain::scene::pt;
use crate::{
    Diagnostic, DiagnosticCode, FontStyle, FontWeight, Primitive, Scene, TextMeasurer, TextMetrics,
    TextStyle,
};
use std::sync::OnceLock;
static REGULAR: OnceLock<ttf_parser::Face<'static>> = OnceLock::new();
static BOLD: OnceLock<ttf_parser::Face<'static>> = OnceLock::new();
static ITALIC: OnceLock<ttf_parser::Face<'static>> = OnceLock::new();
pub(crate) struct TextLayout<'a, M> {
    measurer: &'a M,
    pub(crate) presentation: &'a crate::Presentation,
    style: TextStyle,
}
impl<'a, M: TextMeasurer> TextLayout<'a, M> {
    /// The same layout at a PlantUML role size. `pt` is the size PlantUML uses for the role at
    /// its default 14; it scales with `skinparam defaultFontSize` like the base size does.
    pub(crate) fn role(&self, pt: f64) -> TextLayout<'a, M> {
        TextLayout {
            measurer: self.measurer,
            presentation: self.presentation,
            style: TextStyle {
                size: self.style.size * pt / 14.0,
                ..self.style.clone()
            },
        }
    }
    pub(crate) fn new(measurer: &'a M, presentation: &'a crate::Presentation) -> Self {
        Self {
            measurer,
            presentation,
            style: TextStyle {
                size: presentation.font_size,
                family: presentation.font_family.clone(),
                color: presentation.text_color.clone(),
                ..TextStyle::default()
            },
        }
    }
}
/// Measures with the bundled, unmodified Liberation Sans 2.1.5 faces: Regular, Bold and
/// Italic. Bold Italic is not bundled and is rejected with an `InvalidMetrics` diagnostic.
pub struct BundledFont;
fn parse_face(
    cell: &'static OnceLock<ttf_parser::Face<'static>>,
    data: &'static [u8],
) -> &'static ttf_parser::Face<'static> {
    cell.get_or_init(|| ttf_parser::Face::parse(data, 0).expect("bundled font is valid"))
}
impl TextMeasurer for BundledFont {
    fn measure(&self, text: &str, style: &TextStyle) -> Result<TextMetrics, Diagnostic> {
        let face = match (style.weight, style.style) {
            (FontWeight::Regular, FontStyle::Normal) => parse_face(
                &REGULAR,
                include_bytes!("../../assets/fonts/LiberationSans-Regular.ttf"),
            ),
            (FontWeight::Bold, FontStyle::Normal) => parse_face(
                &BOLD,
                include_bytes!("../../assets/fonts/LiberationSans-Bold.ttf"),
            ),
            (FontWeight::Regular, FontStyle::Italic) => parse_face(
                &ITALIC,
                include_bytes!("../../assets/fonts/LiberationSans-Italic.ttf"),
            ),
            (FontWeight::Bold, FontStyle::Italic) => {
                return Err(Diagnostic::new(
                    DiagnosticCode::InvalidMetrics,
                    "bold italic text is not supported by the bundled fonts",
                ));
            }
        };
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
/// One single-line text run relative to the layout's base style.
#[derive(Clone, Debug)]
pub(crate) struct Run {
    pub(crate) text: String,
    /// Multiplies the base font size.
    pub(crate) size_scale: f64,
    pub(crate) weight: FontWeight,
    pub(crate) style: FontStyle,
    /// Overrides the base text color.
    pub(crate) color: Option<String>,
}
fn run_style(m: &TextLayout<'_, impl TextMeasurer>, run: &Run) -> Result<TextStyle, Diagnostic> {
    let size = m.style.size * run.size_scale;
    if !(size.is_finite() && size > 0.0) {
        return Err(Diagnostic::new(
            DiagnosticCode::InvalidMetrics,
            "text run size must be finite and positive",
        ));
    }
    Ok(TextStyle {
        size,
        family: m.style.family.clone(),
        color: run.color.clone().unwrap_or_else(|| m.style.color.clone()),
        weight: run.weight,
        style: run.style,
    })
}
fn measure_styled(
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
    style: &TextStyle,
) -> Result<TextMetrics, Diagnostic> {
    let metrics = m.measurer.measure(text, style)?;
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
/// Measures a run with its effective style.
pub(crate) fn measure_run(
    m: &TextLayout<'_, impl TextMeasurer>,
    run: &Run,
) -> Result<TextMetrics, Diagnostic> {
    measure_styled(m, &run.text, &run_style(m, run)?)
}
/// Draws a run with its left edge at `x` and its top at `top`, measured and drawn with the same
/// effective style. Returns the measured metrics.
pub(crate) fn draw_run(
    scene: &mut Scene,
    m: &TextLayout<'_, impl TextMeasurer>,
    run: &Run,
    x: f64,
    top: f64,
) -> Result<TextMetrics, Diagnostic> {
    let style = run_style(m, run)?;
    let metrics = measure_styled(m, &run.text, &style)?;
    scene.push(Primitive::Text {
        position: pt(x, top + metrics.ascent),
        text: run.text.clone(),
        style,
        metrics,
    })?;
    Ok(metrics)
}
/// Greedily wraps `text` on spaces so each line fits `width` when measured with the style of
/// `run` (its own `text` is ignored). Explicit `\n` breaks are kept, a single overlong word
/// stays on one line, and the space at each wrap point is dropped.
pub(crate) fn wrap(
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
    width: f64,
    run: &Run,
) -> Result<Vec<String>, Diagnostic> {
    let style = run_style(m, run)?;
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            if line.is_empty() {
                line.push_str(word);
                continue;
            }
            let candidate = format!("{line} {word}");
            if word.is_empty() || measure_styled(m, &candidate, &style)?.width <= width {
                line = candidate;
            } else {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            }
        }
        lines.push(line);
    }
    Ok(lines)
}
pub(crate) fn measure(
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
) -> Result<TextMetrics, Diagnostic> {
    measure_styled(m, text, &m.style)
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
/// Distance from the top of `text` to the baseline of its last line, as [`draw`] places lines.
pub(crate) fn last_baseline(
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
) -> Result<f64, Diagnostic> {
    let mut top = 0.0;
    let mut baseline = 0.0;
    for line in text.split('\n') {
        let metrics = measure(m, line)?;
        baseline = top + metrics.ascent;
        top += metrics.ascent + metrics.descent + 4.0;
    }
    Ok(baseline)
}
/// Draws `text` horizontally centered in `[x, x + width]` with its top at `top`. Returns the
/// height the text occupies, so callers can stack the next line below it.
pub(crate) fn draw_centered(
    scene: &mut Scene,
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
    x: f64,
    width: f64,
    top: f64,
) -> Result<f64, Diagnostic> {
    let (w, h) = dimensions(m, text)?;
    draw(scene, m, text, x + (width - w) / 2.0, top)?;
    Ok(h)
}
/// Draws a diagram title: bold, at the base size. Its position is fixed later by
/// [`Scene::centre_titles`], once the canvas width is known.
pub(crate) fn draw_title(
    scene: &mut Scene,
    m: &TextLayout<'_, impl TextMeasurer>,
    text: &str,
    x: f64,
    top: f64,
) -> Result<(), Diagnostic> {
    draw(scene, &bold(m), text, x, top)
}

/// The same layout in bold at the same size. Measure and draw bold text with this layout.
pub(crate) fn bold<'a, M: TextMeasurer>(m: &TextLayout<'a, M>) -> TextLayout<'a, M> {
    TextLayout {
        measurer: m.measurer,
        presentation: m.presentation,
        style: TextStyle {
            weight: FontWeight::Bold,
            ..m.style.clone()
        },
    }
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
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FontStyle, FontWeight, Limits, Presentation};
    use std::cell::RefCell;

    /// Records every requested style; each char is 10 units wide at size 10.
    type Request = (String, f64, FontWeight, FontStyle, String);
    #[derive(Default)]
    struct Recorder(RefCell<Vec<Request>>);
    impl TextMeasurer for Recorder {
        fn measure(&self, text: &str, style: &TextStyle) -> Result<TextMetrics, Diagnostic> {
            self.0.borrow_mut().push((
                text.into(),
                style.size,
                style.weight,
                style.style,
                style.color.clone(),
            ));
            Ok(TextMetrics {
                width: text.chars().count() as f64 * style.size,
                ascent: style.size * 0.8,
                descent: style.size * 0.2,
            })
        }
    }

    fn run(text: &str, weight: FontWeight, style: FontStyle) -> Run {
        Run {
            text: text.into(),
            size_scale: 1.0,
            weight,
            style,
            color: None,
        }
    }

    fn presentation() -> Presentation {
        Presentation {
            font_size: 10.0,
            ..Presentation::default()
        }
    }

    #[test]
    fn custom_measurer_receives_requested_weight_style_size_and_color() {
        let recorder = Recorder::default();
        let p = presentation();
        let m = TextLayout::new(&recorder, &p);
        let mut bold = run("Name", FontWeight::Bold, FontStyle::Normal);
        bold.size_scale = 1.5;
        measure_run(&m, &bold).unwrap();
        let mut italic = run("[Rust]", FontWeight::Regular, FontStyle::Italic);
        italic.color = Some("#ff0000".into());
        measure_run(&m, &italic).unwrap();
        let seen = recorder.0.borrow();
        assert_eq!(
            seen[0],
            (
                "Name".into(),
                15.0,
                FontWeight::Bold,
                FontStyle::Normal,
                p.text_color.clone()
            )
        );
        assert_eq!(
            seen[1],
            (
                "[Rust]".into(),
                10.0,
                FontWeight::Regular,
                FontStyle::Italic,
                "#ff0000".into()
            )
        );
    }

    #[test]
    fn drawn_run_carries_the_style_it_was_measured_with() {
        let recorder = Recorder::default();
        let p = presentation();
        let m = TextLayout::new(&recorder, &p);
        let mut scene = Scene::new(&Limits::default(), &p);
        let mut bold = run("Name", FontWeight::Bold, FontStyle::Normal);
        bold.size_scale = 2.0;
        let metrics = draw_run(&mut scene, &m, &bold, 5.0, 7.0).unwrap();
        assert_eq!(metrics.width, 80.0);
        let Primitive::Text {
            position,
            text,
            style,
            metrics: drawn,
        } = &scene.primitives()[0]
        else {
            panic!("expected text");
        };
        assert_eq!(text, "Name");
        assert_eq!(
            (style.size, style.weight, style.style),
            (20.0, FontWeight::Bold, FontStyle::Normal)
        );
        assert_eq!((position.x, position.y), (5.0, 7.0 + 16.0));
        assert_eq!(drawn.width, metrics.width);
        let seen = recorder.0.borrow();
        assert!(seen.iter().all(|s| s.2 == FontWeight::Bold && s.1 == 20.0));
    }

    #[test]
    fn wrap_is_greedy_on_measured_widths() {
        let recorder = Recorder::default();
        let p = presentation();
        let m = TextLayout::new(&recorder, &p);
        let r = run("", FontWeight::Regular, FontStyle::Normal);
        // Each char is 10 wide: "aa bb" is 50, "aa bb cc" is 80.
        let lines = wrap(&m, "aa bb cc dd", 50.0, &r).unwrap();
        assert_eq!(lines, ["aa bb", "cc dd"]);
        let lines = wrap(&m, "aa bb cc dd", 49.0, &r).unwrap();
        assert_eq!(lines, ["aa", "bb", "cc", "dd"]);
        let mut bold = r.clone();
        bold.size_scale = 2.0;
        assert_eq!(wrap(&m, "aa bb", 50.0, &bold).unwrap(), ["aa", "bb"]);
    }

    #[test]
    fn wrap_keeps_overlong_words_and_explicit_breaks() {
        let recorder = Recorder::default();
        let p = presentation();
        let m = TextLayout::new(&recorder, &p);
        let r = run("", FontWeight::Regular, FontStyle::Normal);
        assert_eq!(
            wrap(&m, "a extraordinarily b", 30.0, &r).unwrap(),
            ["a", "extraordinarily", "b"]
        );
        assert_eq!(wrap(&m, "aa\nbb cc", 100.0, &r).unwrap(), ["aa", "bb cc"]);
        assert_eq!(wrap(&m, "", 100.0, &r).unwrap(), [""]);
    }
}
