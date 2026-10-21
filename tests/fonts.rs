//! Bundled font provenance and face selection.
use plantuml_rs::{BundledFont, DiagnosticCode, FontStyle, FontWeight, TextMeasurer, TextStyle};

const BOLD_SHA256: &str = "788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173";
const ITALIC_SHA256: &str = "e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0";
const REGULAR_SHA256: &str = "baccc64becc3eb7d104b7c84d99f5314a0a1f896e2b3ea6c2f22fc08d2003bee";
const LICENSE_SHA256: &str = "93fed46019c38bbe566b479d22148e2e8a1e85ada614accb0211c37b2c61c19b";

fn asset(name: &str) -> Vec<u8> {
    let path = format!("{}/assets/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// Minimal FIPS 180-4 SHA-256, so the hash check needs no extra dependency.
fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, v) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(v);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

#[test]
fn sha256_helper_matches_known_vectors() {
    assert_eq!(
        sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn committed_fonts_and_license_are_unmodified() {
    let bold = asset("LiberationSans-Bold.ttf");
    let italic = asset("LiberationSans-Italic.ttf");
    assert_eq!(bold.len(), 414_456);
    assert_eq!(italic.len(), 415_816);
    assert_eq!(sha256(&bold), BOLD_SHA256);
    assert_eq!(sha256(&italic), ITALIC_SHA256);
    assert_eq!(sha256(&asset("LiberationSans-Regular.ttf")), REGULAR_SHA256);
    assert_eq!(sha256(&asset("LICENSE")), LICENSE_SHA256);
}

/// Width computed directly from a face, independent of `BundledFont`.
fn width_in(face: &ttf_parser::Face<'_>, text: &str, size: f64) -> f64 {
    let scale = size / f64::from(face.units_per_em());
    text.chars()
        .map(|c| {
            face.glyph_index(c)
                .and_then(|g| face.glyph_hor_advance(g))
                .unwrap_or(face.units_per_em() / 2) as f64
                * scale
        })
        .sum()
}

fn face_width(file: &str, text: &str, size: f64) -> f64 {
    let data = asset(file);
    width_in(&ttf_parser::Face::parse(&data, 0).unwrap(), text, size)
}

fn styled(weight: FontWeight, style: FontStyle) -> TextStyle {
    TextStyle {
        weight,
        style,
        ..TextStyle::default()
    }
}

#[test]
fn default_text_style_is_regular_upright() {
    let s = TextStyle::default();
    assert_eq!(s.weight, FontWeight::Regular);
    assert_eq!(s.style, FontStyle::Normal);
}

#[test]
fn bold_text_is_measured_with_the_bold_face() {
    let text = "Internet Banking System";
    let regular = BundledFont.measure(text, &TextStyle::default()).unwrap();
    let bold = BundledFont
        .measure(text, &styled(FontWeight::Bold, FontStyle::Normal))
        .unwrap();
    assert!(bold.width > regular.width, "{bold:?} vs {regular:?}");
    assert_eq!(
        bold.width,
        face_width("LiberationSans-Bold.ttf", text, 14.0)
    );
    assert_eq!(
        regular.width,
        face_width("LiberationSans-Regular.ttf", text, 14.0)
    );
}

#[test]
fn italic_text_is_measured_with_the_italic_face() {
    // Liberation Sans is metric-compatible with Arial, so most italic advances equal the
    // regular ones. Find BMP characters whose advances differ, so the check distinguishes the
    // faces instead of passing on identical widths.
    let (italic_data, regular_data) = (
        asset("LiberationSans-Italic.ttf"),
        asset("LiberationSans-Regular.ttf"),
    );
    let italic_face = ttf_parser::Face::parse(&italic_data, 0).unwrap();
    let regular_face = ttf_parser::Face::parse(&regular_data, 0).unwrap();
    let differing: String = (' '..='\u{ffff}')
        .filter(|c| {
            let s = c.to_string();
            width_in(&italic_face, &s, 14.0) != width_in(&regular_face, &s, 14.0)
        })
        .collect();
    let text = format!("[Java and Spring MVC] {differing}");
    let italic = BundledFont
        .measure(&text, &styled(FontWeight::Regular, FontStyle::Italic))
        .unwrap();
    assert_eq!(italic.width, width_in(&italic_face, &text, 14.0));
    assert!(
        !differing.is_empty(),
        "italic advances match regular across the BMP"
    );
    let regular = BundledFont.measure(&text, &TextStyle::default()).unwrap();
    assert_ne!(italic.width, regular.width);
}

#[test]
fn bold_italic_is_not_bundled_and_fails_explicitly() {
    let err = BundledFont
        .measure("x", &styled(FontWeight::Bold, FontStyle::Italic))
        .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::InvalidMetrics);
}
