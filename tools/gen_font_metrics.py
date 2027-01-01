#!/usr/bin/env python3
"""Generate src/layout/font_metrics.rs from the bundled Liberation Sans faces.

Reads assets/fonts/LiberationSans-{Regular,Bold,Italic}.ttf (SIL OFL 1.1) and writes a
deterministic Rust metrics table: per face the upem and hhea vertical metrics, plus a
block-compressed table of u16 hmtx advances (one 256-entry row per codepoint block the face's
cmap maps, BMP only). Measurement reproduces `crate::layout::text::BundledFont`'s arithmetic
exactly: per character `advance x size / upem` with no intermediate rounding, and a half-upem
fallback for codepoints the cmap does not map.

The lookup semantics mirror the ttf-parser crate (the parser BundledFont uses) so the generated
table and BundledFont agree bit-for-bit:

- cmap subtables are scanned in file order; only Unicode-compatible subtables count (platform 0
  any encoding, or platform 3 encodings 1 and 10). The first subtable that maps a codepoint wins.
- format 4: idRangeOffset == 0 maps `(cp + idDelta) mod 65536` (including glyph 0, which keeps
  the .notdef advance); idRangeOffset == 0xFFFF is invalid and maps nothing; otherwise the
  idRangeOffset array is consulted and a stored value of 0 means "missing".
- format 12 (segmented coverage) is supported for completeness; the bundled faces have none.
- hmtx has no count header: numberOfHMetrics comes from hhea and numGlyphs from maxp; glyph ids
  beyond numberOfHMetrics reuse the last record's advance, and ids beyond numGlyphs are unmeasurable.

Pure Python 3 standard library, no dependencies. Same TTFs -> byte-identical output; run from
anywhere: `python3 tools/gen_font_metrics.py`.
"""

import struct
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "src" / "layout" / "font_metrics.rs"

FACES = [
    ("REGULAR", "LiberationSans-Regular.ttf"),
    ("BOLD", "LiberationSans-Bold.ttf"),
    ("ITALIC", "LiberationSans-Italic.ttf"),
]

# Sentinel advance stored in table rows for codepoints the face's cmap does not map.
UNMAPPED = 0xFFFF


def table_directory(data):
    num = struct.unpack(">H", data[4:6])[0]
    tables = {}
    for i in range(num):
        off = 12 + 16 * i
        tag = data[off : off + 4].decode("ascii")
        toff, tlen = struct.unpack(">II", data[off + 8 : off + 16])
        tables[tag] = (toff, tlen)
    return tables


def is_unicode_subtable(platform, encoding):
    # Mirrors ttf_parser cmap Subtable::is_unicode.
    return platform == 0 or (platform == 3 and encoding in (1, 10))


def cmap_subtables(data, cmap_off):
    _, num = struct.unpack(">HH", data[cmap_off : cmap_off + 4])
    subs = []
    for i in range(num):
        platform, encoding, soff = struct.unpack(
            ">HHI", data[cmap_off + 4 + 8 * i : cmap_off + 12 + 8 * i]
        )
        subs.append((platform, encoding, cmap_off + soff))
    return subs


def fmt4_segments(data, sub):
    """Parse a format-4 subtable into (starts, ends, deltas, range_offsets, range_offset_pos)."""
    fmt, = struct.unpack(">H", data[sub : sub + 2])
    if fmt != 4:
        raise ValueError("expected format 4 subtable")
    seg_x2, = struct.unpack(">H", data[sub + 6 : sub + 8])
    seg = seg_x2 // 2
    if seg < 1:
        raise ValueError("format 4 subtable has no segments")
    endo = sub + 14
    starto = endo + seg_x2 + 2
    deltao = starto + seg_x2
    rangeo = deltao + seg_x2
    ends = struct.unpack(">%dH" % seg, data[endo : endo + seg_x2])
    starts = struct.unpack(">%dH" % seg, data[starto : starto + seg_x2])
    deltas = struct.unpack(">%dh" % seg, data[deltao : deltao + seg_x2])
    roffs = struct.unpack(">%dH" % seg, data[rangeo : rangeo + seg_x2])
    return starts, ends, deltas, roffs, rangeo - sub


def fmt4_resolve(data, sub, segs, index, cp):
    """Glyph id for `cp` in segment `index`, or None. Mirrors ttf_parser Subtable4::glyph_index."""
    starts, ends, deltas, roffs, roff_pos = segs
    start, delta, roff = starts[index], deltas[index], roffs[index]
    if cp < start or cp > ends[index]:
        return None
    if roff == 0:
        # ttf_parser returns Some even for glyph 0, which keeps the .notdef advance.
        return (cp + delta) & 0xFFFF
    if roff == 0xFFFF:
        # Some malformed fonts have 0xFFFF as the last offset; ttf_parser ignores it.
        return None
    delta_bytes = (cp - start) * 2
    if delta_bytes > 0xFFFF:
        return None
    # u16 wrapping arithmetic relative to the subtable start, then a read within the face data.
    pos = (roff_pos + 2 * index + delta_bytes + roff) & 0xFFFF
    addr = sub + pos
    if addr + 2 > len(data):
        return None
    value, = struct.unpack(">H", data[addr : addr + 2])
    if value == 0:
        return None
    signed = value - 65536 if value >= 32768 else value
    resolved = signed + delta
    resolved = ((resolved + 32768) & 0xFFFF) - 32768  # i16 wrapping_add
    if resolved < 0:
        return None
    return resolved


def hmtx_advance(data, hmtx_off, nhm, num_glyphs):
    """Advance for a glyph id, or None when unmeasurable. Mirrors ttf_parser hmtx::Table::advance."""
    if nhm < 1:
        raise ValueError("hhea numberOfHMetrics is zero")
    advances = [
        struct.unpack(">H", data[hmtx_off + 4 * i : hmtx_off + 4 * i + 2])[0]
        for i in range(nhm)
    ]

    def advance(gid):
        if gid >= num_glyphs:
            return None
        if gid < nhm:
            return advances[gid]
        return advances[-1]

    return advance


def face_cmap(data, cmap_off, advance):
    """Resolve BMP codepoints to advances, first Unicode subtable winning, like BundledFont.

    Returns {codepoint: advance_or_None}. None marks a codepoint BundledFont would measure with
    its half-upem fallback (mapped to a glyph id beyond the hmtx table).
    """
    resolved = {}
    for platform, _encoding, sub in cmap_subtables(data, cmap_off):
        if not is_unicode_subtable(platform, _encoding):
            continue
        fmt, = struct.unpack(">H", data[sub : sub + 2])
        if fmt == 4:
            segs = fmt4_segments(data, sub)
            starts, ends = segs[0], segs[1]
            for index in range(len(starts)):
                for cp in range(starts[index], ends[index] + 1):
                    if cp in resolved or cp > 0xFFFF:
                        continue
                    gid = fmt4_resolve(data, sub, segs, index, cp)
                    if gid is None:
                        continue
                    resolved[cp] = advance(gid)
        elif fmt == 12:
            num_groups, = struct.unpack(">I", data[sub + 12 : sub + 16])
            for g in range(num_groups):
                goff = sub + 16 + 12 * g
                g_start, g_end, g_id = struct.unpack(">III", data[goff : goff + 12])
                for cp in range(g_start, min(g_end, 0xFFFF) + 1):
                    if cp in resolved:
                        continue
                    resolved[cp] = advance(g_id + (cp - g_start))
        else:
            raise ValueError("unsupported cmap format %d; extend the generator" % fmt)
    return resolved


def load_face(path):
    data = path.read_bytes()
    tables = table_directory(data)
    for tag in ("head", "hhea", "maxp", "cmap", "hmtx"):
        if tag not in tables:
            raise ValueError("%s: missing %s table" % (path.name, tag))
    upem, = struct.unpack(">H", data[tables["head"][0] + 18 : tables["head"][0] + 20])
    if upem == 0:
        raise ValueError("%s: zero upem" % path.name)
    ascender, descender, line_gap = struct.unpack(">hhh", data[tables["hhea"][0] + 4 : tables["hhea"][0] + 10])
    nhm, = struct.unpack(">H", data[tables["hhea"][0] + 34 : tables["hhea"][0] + 36])
    num_glyphs, = struct.unpack(">H", data[tables["maxp"][0] + 4 : tables["maxp"][0] + 6])
    if nhm > num_glyphs:
        raise ValueError("%s: numberOfHMetrics %d exceeds numGlyphs %d" % (path.name, nhm, num_glyphs))
    advance = hmtx_advance(data, tables["hmtx"][0], nhm, num_glyphs)
    resolved = face_cmap(data, tables["cmap"][0], advance)
    advances = [v for v in resolved.values() if v is not None]
    if any(a == UNMAPPED for a in advances):
        raise ValueError("%s: an hmtx advance collides with the %d sentinel" % (path.name, UNMAPPED))
    # Block-compress: one 256-entry row per codepoint block with at least one mapped codepoint.
    blocks = {}
    for cp in sorted(resolved):
        value = resolved[cp]
        blocks.setdefault(cp >> 8, [UNMAPPED] * 256)[cp & 0xFF] = (
            UNMAPPED if value is None else value
        )
    return {
        "upem": upem,
        "ascent": ascender,
        # Positive distance below the baseline, matching BundledFont's TextMetrics convention.
        "descent": abs(descender),
        "line_gap": line_gap,
        "blocks": sorted(blocks.items()),
        "mapped": len(resolved),
    }


def render_blocks(prefix, blocks):
    lines = []
    lines.append("#[rustfmt::skip]")
    lines.append("const %s_BLOCKS: &[(u16, [u16; 256])] = &[" % prefix)
    for block, row in blocks:
        lines.append("    (0x%02X, [" % block)
        for start in range(0, 256, 16):
            lines.append("        " + ", ".join(str(v) for v in row[start : start + 16]) + ",")
        lines.append("    ]),")
    lines.append("];")
    return lines


def render(face, prefix, source, doc):
    lines = []
    lines.append("/// %s" % doc)
    lines.append("pub(crate) const %s_UPEM: u32 = %d;" % (prefix, face["upem"]))
    lines.append("/// hhea ascender of %s (font units)." % source)
    lines.append("pub(crate) const %s_ASCENT: u32 = %d;" % (prefix, face["ascent"]))
    lines.append(
        "/// hhea descender of %s as the positive distance below the baseline (font units)." % source
    )
    lines.append("pub(crate) const %s_DESCENT: u32 = %d;" % (prefix, face["descent"]))
    lines.append("/// hhea line gap of %s (font units)." % source)
    lines.append("pub(crate) const %s_LINE_GAP: u32 = %d;" % (prefix, face["line_gap"]))
    lines.append(
        "/// Codepoint blocks %s's cmap maps, sorted by block index; 256 hmtx advances per row."
        % source
    )
    lines.extend(render_blocks(prefix, face["blocks"]))
    return lines


def main():
    faces = [(prefix, load_face(ROOT / "assets" / "fonts" / name)) for prefix, name in FACES]
    out = []
    out.append("//! Font metrics for the dot-engine layout backend, generated from the bundled")
    out.append("//! Liberation Sans faces by `tools/gen_font_metrics.py`. Regenerate with:")
    out.append("//!")
    out.append("//! ```text")
    out.append("//! python3 tools/gen_font_metrics.py")
    out.append("//! ```")
    out.append("//!")
    out.append("//! Do not edit by hand: the generator rewrites this file wholesale and must stay")
    out.append("//! byte-deterministic for the same TTF inputs.")
    out.append("//!")
    out.append("//! Advances are `hmtx` horizontal advance widths in font units; vertical metrics are")
    out.append("//! `hhea` values. [`measure`] reproduces `crate::layout::text::BundledFont`'s arithmetic")
    out.append("//! exactly: per character `advance x size / upem` with no intermediate rounding, no")
    out.append("//! kerning, no ligatures, and a half-upem fallback for codepoints the cmap does not")
    out.append("//! map. Only BMP codepoints are covered. Rows use `0xFFFF` for unmapped codepoints,")
    out.append("//! and a row exists only for blocks the face's cmap maps.")
    out.append("")
    out.append("#![allow(dead_code)]")
    out.append("// Consumed by the dot-engine layout backends (`layout::dot_engine::*`):")
    out.append("// `measure` anchors on the Regular face, `measure_bold` on Bold for cluster titles")
    out.append("// and boundary type captions, `measure_italic` on Italic for C4 «kind» captions and")
    out.append("// `[techn]` lines.")
    out.append("")
    out.append("/// Anchor metrics in device units at a given text size.")
    out.append("pub(crate) struct AnchorMetrics {")
    out.append("    pub width: f64,")
    out.append("    pub ascent: f64,")
    out.append("    pub descent: f64,")
    out.append("    pub line_gap: f64,")
    out.append("}")
    out.append("")
    out.append("/// Sentinel advance for codepoints a face's cmap does not map.")
    out.append("const UNMAPPED: u16 = 0xFFFF;")
    out.append("")
    for prefix, face in faces:
        source = dict(FACES)[prefix]
        doc = (
            "Anchor face metrics; [`measure`] uses this face."
            if prefix == "REGULAR"
            else "Generated for completeness; [`measure`] uses the Regular anchor face only."
        )
        out.extend(render(face, prefix, source, doc))
        out.append("")
    out.append("/// Advance in font units for `c` in a face table, or the half-upem fallback when")
    out.append("/// the face does not map the codepoint (non-BMP codepoints are never in the table).")
    out.append("fn advance_units(blocks: &[(u16, [u16; 256])], upem: u32, c: char) -> u32 {")
    out.append("    let cp = u32::from(c);")
    out.append("    if cp > 0xFFFF {")
    out.append("        return upem / 2;")
    out.append("    }")
    out.append("    let block = (cp >> 8) as u16;")
    out.append("    match blocks.binary_search_by_key(&block, |(b, _)| *b) {")
    out.append("        Ok(row) => {")
    out.append("            let advance = blocks[row].1[(cp & 0xFF) as usize];")
    out.append("            if advance == UNMAPPED {")
    out.append("                upem / 2")
    out.append("            } else {")
    out.append("                u32::from(advance)")
    out.append("            }")
    out.append("        }")
    out.append("        Err(_) => upem / 2,")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("/// Measures `text` with the Regular anchor face: `width` is the sum of")
    out.append("/// `advance x size / upem` per character with no intermediate rounding; the vertical")
    out.append("/// metrics are the face constants scaled the same way. Bold and Italic tables above")
    out.append("/// are generated for completeness; the anchor convention measures every label with")
    out.append("/// Regular (see docs/superpowers/specs/2026-12-30-dot-engine-design.md).")
    out.append("pub(crate) fn measure(text: &str, size: f64) -> AnchorMetrics {")
    out.append("    let scale = size / f64::from(REGULAR_UPEM);")
    out.append("    let width = text")
    out.append("        .chars()")
    out.append("        .map(|c| f64::from(advance_units(REGULAR_BLOCKS, REGULAR_UPEM, c)) * scale)")
    out.append("        .sum();")
    out.append("    AnchorMetrics {")
    out.append("        width,")
    out.append("        ascent: f64::from(REGULAR_ASCENT) * scale,")
    out.append("        descent: f64::from(REGULAR_DESCENT) * scale,")
    out.append("        line_gap: f64::from(REGULAR_LINE_GAP) * scale,")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("/// Measures `text` with the Bold anchor face, mirroring [`measure`]. Used by the dot")
    out.append("/// engine for cluster titles and boundary type captions, which the reference jar draws")
    out.append("/// bold.")
    out.append("pub(crate) fn measure_bold(text: &str, size: f64) -> AnchorMetrics {")
    out.append("    let scale = size / f64::from(BOLD_UPEM);")
    out.append("    let width = text")
    out.append("        .chars()")
    out.append("        .map(|c| f64::from(advance_units(BOLD_BLOCKS, BOLD_UPEM, c)) * scale)")
    out.append("        .sum();")
    out.append("    AnchorMetrics {")
    out.append("        width,")
    out.append("        ascent: f64::from(BOLD_ASCENT) * scale,")
    out.append("        descent: f64::from(BOLD_DESCENT) * scale,")
    out.append("        line_gap: f64::from(BOLD_LINE_GAP) * scale,")
    out.append("    }")
    out.append("}")
    out.append("")
    out.append("/// Measures `text` with the Italic anchor face, mirroring [`measure`]. Used by the")
    out.append("/// dot engine for the C4 «kind» captions and `[techn]` lines, which the reference jar")
    out.append("/// draws italic.")
    out.append("pub(crate) fn measure_italic(text: &str, size: f64) -> AnchorMetrics {")
    out.append("    let scale = size / f64::from(ITALIC_UPEM);")
    out.append("    let width = text")
    out.append("        .chars()")
    out.append("        .map(|c| f64::from(advance_units(ITALIC_BLOCKS, ITALIC_UPEM, c)) * scale)")
    out.append("        .sum();")
    out.append("    AnchorMetrics {")
    out.append("        width,")
    out.append("        ascent: f64::from(ITALIC_ASCENT) * scale,")
    out.append("        descent: f64::from(ITALIC_DESCENT) * scale,")
    out.append("        line_gap: f64::from(ITALIC_LINE_GAP) * scale,")
    out.append("    }")
    out.append("}")
    OUT.write_text("\n".join(out) + "\n", encoding="utf-8")
    for prefix, face in faces:
        print(
            "%s: upem=%d mapped=%d blocks=%d"
            % (prefix, face["upem"], face["mapped"], len(face["blocks"]))
        )
    print("wrote %s" % OUT.relative_to(ROOT))
    return 0


if __name__ == "__main__":
    sys.exit(main())