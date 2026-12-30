//! Unit tests for the generated [`font_metrics`] table.
//!
//! These tests live in a sibling module because `font_metrics.rs` is regenerated wholesale by
//! `tools/gen_font_metrics.py` and must stay byte-deterministic (Controller Ruling B).
use super::font_metrics::{
    AnchorMetrics, REGULAR_ASCENT, REGULAR_DESCENT, REGULAR_LINE_GAP, REGULAR_UPEM, measure,
};
use crate::{BundledFont, FontStyle, FontWeight, TextMeasurer, TextStyle};

/// Liberation Sans units per em (asserted below against the generated constant).
const UPEM: u32 = 2048;
/// Advances of 'h', 'e', 'l', 'l', 'o' in LiberationSans-Regular.ttf, in font units.
const HELLO_ADVANCES: [u32; 5] = [1139, 1139, 455, 455, 1139];

#[test]
fn anchor_width_matches_font_units() {
    assert_eq!(REGULAR_UPEM, UPEM);
    let expected: f64 = HELLO_ADVANCES
        .iter()
        .map(|a| f64::from(*a) * 14.0 / f64::from(UPEM))
        .sum();
    assert_eq!(measure("hello", 14.0).width, expected);
}

#[test]
fn vertical_metrics_scale_with_size() {
    let small = measure("x", 10.0);
    let large = measure("x", 20.0);
    assert_eq!(large.ascent, 2.0 * small.ascent);
    assert_eq!(large.descent, 2.0 * small.descent);
    assert_eq!(large.line_gap, 2.0 * small.line_gap);
    // At size == upem the vertical metrics are the raw face constants; descent is the positive
    // distance below the baseline, matching `BundledFont`'s TextMetrics convention.
    let full = measure("x", f64::from(REGULAR_UPEM));
    assert_eq!(full.ascent, f64::from(REGULAR_ASCENT));
    assert_eq!(full.descent, f64::from(REGULAR_DESCENT));
    assert_eq!(full.line_gap, f64::from(REGULAR_LINE_GAP));
    assert_eq!(REGULAR_ASCENT, 1854);
    assert_eq!(REGULAR_DESCENT, 434);
    assert_eq!(REGULAR_LINE_GAP, 67);
}

#[test]
fn missing_glyph_falls_back() {
    // U+0E01 (Thai KO KA) is absent from every bundled face's cmap. The fallback is half the
    // upem — the same convention `BundledFont` uses.
    let expected = f64::from(REGULAR_UPEM / 2) * 14.0 / f64::from(REGULAR_UPEM);
    assert_eq!(measure("\u{0E01}", 14.0).width, expected);
    // Non-BMP codepoints are not in the table either (BMP only).
    assert_eq!(measure("\u{1F600}", 14.0).width, expected);
    // A missing glyph between mapped ones still contributes its fallback width.
    let mixed = measure("h\u{0E01}o", 14.0);
    let mapped: f64 = [HELLO_ADVANCES[0], HELLO_ADVANCES[4]]
        .iter()
        .map(|a| f64::from(*a) * 14.0 / f64::from(UPEM))
        .sum::<f64>();
    assert_eq!(mixed.width, mapped + expected);
}

#[test]
fn measure_is_deterministic() {
    let text = "hello world — 123";
    let a = measure(text, 13.0);
    let b = measure(text, 13.0);
    assert_eq!(
        (a.width, a.ascent, a.descent, a.line_gap),
        (b.width, b.ascent, b.descent, b.line_gap)
    );
}

/// The anchor table must reproduce `BundledFont`'s arithmetic exactly: same cmap subtable,
/// same hmtx advances, same half-upem fallback, same per-character scaling order.
#[test]
fn widths_match_bundled_font_measurement() {
    let font = BundledFont;
    let style = TextStyle {
        size: 14.0,
        weight: FontWeight::Regular,
        style: FontStyle::Normal,
        ..TextStyle::default()
    };
    for text in [
        "hello",
        "Hello, World!",
        "café naïve",
        "αβγ δ",
        "1234567890",
        "\u{0E01}",
        "\u{1F600}",
        "\u{FFFF}",
    ] {
        let bundled = font.measure(text, &style).unwrap();
        let anchor: AnchorMetrics = measure(text, 14.0);
        assert_eq!(bundled.width, anchor.width, "width mismatch for {text:?}");
        assert_eq!(
            bundled.ascent, anchor.ascent,
            "ascent mismatch for {text:?}"
        );
        assert_eq!(
            bundled.descent, anchor.descent,
            "descent mismatch for {text:?}"
        );
    }
}
