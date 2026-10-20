use crate::{Artifact, Diagnostic, DiagnosticCode, Generator, Primitive, Scene};
use std::fmt::Write;
pub struct SvgGenerator;
fn xml(text: &str) -> Result<String, Diagnostic> {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) >= 0x20 && c != '\u{fffe}' && c != '\u{ffff}' => out.push(c),
            _ => {
                return Err(Diagnostic::new(
                    DiagnosticCode::Syntax,
                    "text contains invalid XML control character",
                ));
            }
        }
    }
    Ok(out)
}
impl Generator for SvgGenerator {
    fn generate(&self, scene: &Scene, diagram_index: usize) -> Result<Artifact, Diagnostic> {
        let b = scene.bounds();
        let mut out = String::with_capacity(scene.primitives().len() * 110);
        writeln!(out,"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{:.2}\" height=\"{:.2}\" viewBox=\"0 0 {:.2} {:.2}\" role=\"img\">",b.width,b.height,b.width,b.height).expect("String write");
        writeln!(out,"<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>\n<g stroke=\"{}\" stroke-width=\"1.3\" stroke-linejoin=\"round\">",xml(&scene.presentation().background_color)?,xml(&scene.presentation().line_color)?).expect("String write");
        for primitive in scene.primitives() {
            match primitive {
                Primitive::Rect {
                    bounds: b,
                    fill,
                    role,
                } => {
                    writeln!(out,"<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\" data-role=\"{}\"/>",b.x,b.y,b.width,b.height,xml(fill)?,xml(role)?).expect("String write");
                }
                Primitive::RoundedRect {
                    bounds: b,
                    fill,
                    role,
                    radius,
                } => {
                    writeln!(out,"<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"{}\" data-role=\"{}\"/>",b.x,b.y,b.width,b.height,radius,xml(fill)?,xml(role)?).expect("String write");
                }
                Primitive::Ellipse { bounds: b, fill } => {
                    writeln!(out,"<ellipse cx=\"{:.2}\" cy=\"{:.2}\" rx=\"{:.2}\" ry=\"{:.2}\" fill=\"{}\"/>",b.x+b.width/2.0,b.y+b.height/2.0,b.width/2.0,b.height/2.0,xml(fill)?).expect("String write");
                }
                Primitive::Polyline { points, dashed } => {
                    out.push_str("<polyline fill=\"none\" points=\"");
                    for p in points {
                        write!(out, "{:.2},{:.2} ", p.x, p.y).expect("String write");
                    }
                    if *dashed {
                        out.push_str("\" stroke-dasharray=\"6 4\"/>\n");
                    } else {
                        out.push_str("\"/>\n");
                    }
                }
                Primitive::Polygon { points, fill } => {
                    write!(out, "<polygon fill=\"{}\" points=\"", xml(fill)?)
                        .expect("String write");
                    for p in points {
                        write!(out, "{:.2},{:.2} ", p.x, p.y).expect("String write");
                    }
                    out.push_str("\"/>\n");
                }
                Primitive::Text {
                    position: p,
                    text,
                    style,
                    ..
                } => {
                    writeln!(out,"<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{}\" font-size=\"{:.2}\" fill=\"{}\" stroke=\"none\" xml:space=\"preserve\">{}</text>",p.x,p.y,xml(&style.family)?,style.size,xml(&style.color)?,xml(text)?).expect("String write");
                }
            }
        }
        out.push_str("</g>\n</svg>\n");
        Ok(Artifact {
            media_type: "image/svg+xml".into(),
            bytes: out.into_bytes(),
            diagram_index,
            suggested_name: None,
        })
    }
}
