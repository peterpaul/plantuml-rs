use crate::{Diagnostic, DiagnosticCode};
/// Common presentation used by measurement, scene generation and output adapters.
#[derive(Clone, Debug)]
pub struct Presentation {
    pub font_size: f64,
    /// CSS font-family list for every text run in SVG output, stored as given. Measurement
    /// still uses the bundled Liberation Sans faces (see `docs/compatibility.md`).
    pub font_family: String,
    pub text_color: String,
    pub node_fill: String,
    pub line_color: String,
    pub background_color: String,
    pub note_fill: String,
    pub activation_fill: String,
    pub frame_fill: String,
}
impl Default for Presentation {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            font_family: "Liberation Sans".into(),
            text_color: "#0f172a".into(),
            node_fill: "#eff6ff".into(),
            line_color: "#334155".into(),
            background_color: "white".into(),
            note_fill: "#fef9c3".into(),
            activation_fill: "#dbeafe".into(),
            frame_fill: "#ffffff".into(),
        }
    }
}
impl Presentation {
    pub fn validate(&self) -> Result<(), Diagnostic> {
        if !self.font_size.is_finite() || !(4.0..=256.0).contains(&self.font_size) {
            return Err(Diagnostic::new(
                DiagnosticCode::Syntax,
                "font size must be finite and between 4 and 256",
            ));
        }
        if self.font_family.trim().is_empty() {
            return Err(Diagnostic::new(
                DiagnosticCode::Syntax,
                "font family must not be empty",
            ));
        }
        for color in [
            &self.text_color,
            &self.node_fill,
            &self.line_color,
            &self.background_color,
            &self.note_fill,
            &self.activation_fill,
            &self.frame_fill,
        ] {
            if !valid_color(color) {
                return Err(Diagnostic::new(
                    DiagnosticCode::Syntax,
                    format!(
                        "unsupported color {color}; use #RGB, #RRGGBB or a supported basic name"
                    ),
                ));
            }
        }
        Ok(())
    }
}
pub(crate) fn valid_color(color: &str) -> bool {
    if let Some(hex) = color.strip_prefix('#') {
        matches!(hex.len(), 3 | 6) && hex.bytes().all(|b| b.is_ascii_hexdigit())
    } else {
        matches!(
            color.to_ascii_lowercase().as_str(),
            "black"
                | "white"
                | "red"
                | "green"
                | "blue"
                | "yellow"
                | "gray"
                | "grey"
                | "orange"
                | "purple"
                | "pink"
                | "cyan"
                | "magenta"
                | "transparent"
                | "none"
        )
    }
}
