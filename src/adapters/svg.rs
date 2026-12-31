use crate::{
    Artifact, Diagnostic, DiagnosticCode, FontStyle, FontWeight, Generator, Primitive, Scene,
};
use std::fmt::Write;
pub struct SvgGenerator;

/// Size of the folded corner on a note box, as PlantUML draws it at 10 units.
const NOTE_FOLD: f64 = 10.0;
/// Horizontal run of the slanted edge where a package tab meets its frame.
const PACKAGE_SLANT: f64 = 8.0;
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
        writeln!(out,"<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>\n<g stroke=\"{}\" stroke-width=\"1.0\" stroke-linejoin=\"round\">",xml(&scene.presentation().background_color)?,xml(&scene.presentation().line_color)?).expect("String write");
        for primitive in scene.primitives() {
            match primitive {
                Primitive::Package { bounds: b, tab } => {
                    // Open outline: the top edge runs only over the tab, whose right side slants
                    // down into the header rule that continues to the frame's right edge.
                    let (x0, y0) = (b.x, b.y);
                    let (x1, y1) = (b.x + b.width, b.y + b.height);
                    let tab_right = (tab.x + tab.width).min(x1);
                    let tab_bottom = (tab.y + tab.height).min(y1);
                    let slant = PACKAGE_SLANT.min(tab_right - x0);
                    writeln!(out,"<path d=\"M{x0:.2},{y1:.2} L{x0:.2},{y0:.2} L{:.2},{y0:.2} L{tab_right:.2},{tab_bottom:.2} L{x1:.2},{tab_bottom:.2} L{x1:.2},{y1:.2} Z\" fill=\"none\" stroke-width=\"0.5\" data-role=\"package\"/>", tab_right - slant).expect("String write");
                }
                Primitive::Rect {
                    bounds: b,
                    fill,
                    role,
                } if role == "note" => {
                    // PlantUML draws a note with a folded top-right corner: the outline cuts the
                    // corner and a triangle flap sits inside it.
                    let fold = NOTE_FOLD.min(b.width).min(b.height);
                    let (x0, y0) = (b.x, b.y);
                    let (x1, y1) = (b.x + b.width, b.y + b.height);
                    writeln!(out,"<path d=\"M{x0:.2},{y0:.2} L{:.2},{y0:.2} L{x1:.2},{:.2} L{x1:.2},{y1:.2} L{x0:.2},{y1:.2} Z\" fill=\"{}\" stroke-width=\"0.5\" data-role=\"{}\"/>", x1 - fold, y0 + fold, xml(fill)?, xml(role)?).expect("String write");
                    writeln!(out,"<path d=\"M{:.2},{y0:.2} L{:.2},{:.2} L{x1:.2},{:.2} Z\" fill=\"{}\" stroke-width=\"0.5\"/>", x1 - fold, x1 - fold, y0 + fold, y0 + fold, xml(fill)?).expect("String write");
                }
                Primitive::Rect {
                    bounds: b,
                    fill,
                    role,
                } => {
                    writeln!(out,"<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\" stroke-width=\"0.5\" data-role=\"{}\"/>",b.x,b.y,b.width,b.height,xml(fill)?,xml(role)?).expect("String write");
                }
                Primitive::RoundedRect {
                    bounds: b,
                    fill,
                    role,
                    radius,
                } => {
                    writeln!(out,"<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" rx=\"{:.2}\" fill=\"{}\" stroke-width=\"0.5\" data-role=\"{}\"/>",b.x,b.y,b.width,b.height,radius,xml(fill)?,xml(role)?).expect("String write");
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
                Primitive::Bezier {
                    start,
                    segments,
                    dashed,
                } => {
                    out.push_str("<path fill=\"none\" d=\"");
                    write!(out, "M{:.2},{:.2}", start.x, start.y).expect("String write");
                    for [c1, c2, end] in segments {
                        write!(
                            out,
                            " C{:.2},{:.2} {:.2},{:.2} {:.2},{:.2}",
                            c1.x, c1.y, c2.x, c2.y, end.x, end.y
                        )
                        .expect("String write");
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
                    // Regular upright text carries no weight/style attributes, keeping its bytes stable.
                    let weight = match style.weight {
                        FontWeight::Regular => "",
                        FontWeight::Bold => " font-weight=\"bold\"",
                    };
                    let slant = match style.style {
                        FontStyle::Normal => "",
                        FontStyle::Italic => " font-style=\"italic\"",
                    };
                    writeln!(out,"<text x=\"{:.2}\" y=\"{:.2}\" font-family=\"{}\" font-size=\"{:.2}\"{}{} fill=\"{}\" stroke=\"none\" xml:space=\"preserve\">{}</text>",p.x,p.y,xml(&style.family)?,style.size,weight,slant,xml(&style.color)?,xml(text)?).expect("String write");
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
#[cfg(test)]
mod tests {
    use super::SvgGenerator;
    use crate::domain::scene::pt;
    use crate::{
        FontStyle, FontWeight, Generator, Limits, Owner, Presentation, Primitive, Scene,
        TextMetrics, TextStyle,
    };

    fn svg_of(owned: bool) -> Vec<u8> {
        let mut scene = Scene::new(&Limits::default(), &Presentation::default());
        let rect = || Primitive::Rect {
            bounds: crate::Bounds {
                x: 5.0,
                y: 5.0,
                width: 60.0,
                height: 30.0,
            },
            fill: "#ffffff".into(),
            role: "node".into(),
        };
        let route = || Primitive::Polyline {
            points: vec![pt(5.0, 50.0), pt(90.0, 50.0)],
            dashed: true,
        };
        let label = || text("label", FontWeight::Bold, FontStyle::Normal, 80.0);
        if owned {
            scene
                .with_owner(Owner::Node(0), |s| s.push(rect()))
                .unwrap();
            scene
                .with_owner(Owner::Edge(0), |s| s.push(route()))
                .unwrap();
            scene
                .with_owner(Owner::EdgeLabel(0), |s| s.push(label()))
                .unwrap();
        } else {
            scene.push(rect()).unwrap();
            scene.push(route()).unwrap();
            scene.push(label()).unwrap();
        }
        SvgGenerator.generate(&scene, 0).unwrap().bytes
    }

    #[test]
    fn owners_do_not_change_svg() {
        assert_eq!(svg_of(true), svg_of(false));
        let svg = String::from_utf8(svg_of(true)).unwrap();
        assert!(!svg.contains("Node") && !svg.contains("EdgeLabel") && !svg.contains("owner"));
    }

    fn text(label: &str, weight: FontWeight, style: FontStyle, y: f64) -> Primitive {
        Primitive::Text {
            position: pt(10.0, y),
            text: label.into(),
            style: TextStyle {
                weight,
                style,
                ..TextStyle::default()
            },
            metrics: TextMetrics {
                width: 20.0,
                ascent: 10.0,
                descent: 3.0,
            },
        }
    }

    #[test]
    fn weight_and_style_attributes_appear_only_on_styled_text() {
        let mut scene = Scene::new(&Limits::default(), &Presentation::default());
        for p in [
            text("plain", FontWeight::Regular, FontStyle::Normal, 20.0),
            text("strong", FontWeight::Bold, FontStyle::Normal, 40.0),
            text("slanted", FontWeight::Regular, FontStyle::Italic, 60.0),
        ] {
            scene.push(p).unwrap();
        }
        let svg = String::from_utf8(SvgGenerator.generate(&scene, 0).unwrap().bytes).unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let attrs: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("text"))
            .map(|n| {
                (
                    n.text().unwrap().to_string(),
                    n.attribute("font-weight"),
                    n.attribute("font-style"),
                )
            })
            .collect();
        assert_eq!(
            attrs,
            [
                ("plain".to_string(), None, None),
                ("strong".to_string(), Some("bold"), None),
                ("slanted".to_string(), None, Some("italic")),
            ]
        );
        assert!(svg.contains("<text x=\"10.00\" y=\"20.00\" font-family=\"Liberation Sans\" font-size=\"14.00\" fill=\"#0f172a\" stroke=\"none\" xml:space=\"preserve\">plain</text>"));
    }

    fn bezier(dashed: bool) -> Primitive {
        Primitive::Bezier {
            start: pt(10.0, 20.0),
            segments: vec![
                [pt(25.0, 5.0), pt(35.0, 35.0), pt(50.0, 20.0)],
                [pt(60.0, 10.0), pt(70.0, 30.0), pt(80.0, 25.0)],
            ],
            dashed,
        }
    }

    #[test]
    fn bezier_emits_cubic_path_with_fill_none() {
        let mut scene = Scene::new(&Limits::default(), &Presentation::default());
        scene.push(bezier(false)).unwrap();
        let svg = String::from_utf8(SvgGenerator.generate(&scene, 0).unwrap().bytes).unwrap();
        assert!(svg.contains("<path fill=\"none\" d=\"M10.00,20.00 C25.00,5.00 35.00,35.00 50.00,20.00 C60.00,10.00 70.00,30.00 80.00,25.00\"/>\n"));
        assert!(!svg.contains("stroke-dasharray"));
    }

    #[test]
    fn bezier_dash_attributes_mirror_polyline() {
        let mut scene = Scene::new(&Limits::default(), &Presentation::default());
        scene
            .push(Primitive::Polyline {
                points: vec![pt(0.0, 0.0), pt(5.0, 5.0)],
                dashed: true,
            })
            .unwrap();
        scene.push(bezier(true)).unwrap();
        let svg = String::from_utf8(SvgGenerator.generate(&scene, 0).unwrap().bytes).unwrap();
        // The dashed Bézier carries the same dash attribute as the dashed polyline above it.
        assert_eq!(svg.matches("stroke-dasharray=\"6 4\"").count(), 2);
        assert!(svg.contains("<path fill=\"none\" d=\"M10.00,20.00 C25.00,5.00 35.00,35.00 50.00,20.00 C60.00,10.00 70.00,30.00 80.00,25.00\" stroke-dasharray=\"6 4\"/>"));
    }
}
