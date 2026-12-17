use plantuml_rs::TextMeasurer;
use plantuml_rs::*;
#[test]
fn svg_is_well_formed_escaped_and_deterministic() {
    let input =
        "@startuml\ntitle UTF-8 café & <tag>\nA -> B: \"hello\" & <xml>\nB -> B: again\n@enduml";
    let a = render_svg(input, &Options::default()).unwrap();
    let b = render_svg(input, &Options::default()).unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
    let xml = std::str::from_utf8(&a[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    assert_eq!(
        doc.root_element().tag_name().namespace(),
        Some("http://www.w3.org/2000/svg")
    );
    assert!(xml.contains("&amp;"));
    assert!(
        doc.descendants()
            .any(|n| n.text() == Some("\"hello\" & <xml>"))
    );
    assert!(xml.contains("viewBox="));
}
#[test]
fn xml_control_characters_are_rejected() {
    assert!(render_svg("@startuml\nA -> B: bad\u{1}\n@enduml", &Options::default()).is_err());
}
#[test]
fn graph_reference_fixtures_render_natively_with_escaped_labels() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference");
    let mut paths: Vec<_> = ["graph-families", "structural-expansion", "c4"]
        .iter()
        .flat_map(|d| std::fs::read_dir(root.join(d)).unwrap())
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "puml"))
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 37);
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let svg = render_svg(&source, &Options::default())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
        roxmltree::Document::parse(xml).unwrap();
    }
}
#[test]
fn c4_expected_labels_appear_natively_for_non_probe_fixtures() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/reference/c4");
    let expected: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(root.join("expected.json")).unwrap())
            .unwrap();
    let expected = expected.as_object().unwrap();
    let mut checked = 0;
    for (name, labels) in expected {
        // Probes document known deviations from the Java reference and are not asserted here.
        if name.starts_with("c4-probe-") {
            continue;
        }
        checked += 1;
        let source = std::fs::read_to_string(root.join(format!("{name}.puml"))).unwrap();
        let svg =
            render_svg(&source, &Options::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
        let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
        let doc = roxmltree::Document::parse(xml).unwrap();
        let texts: std::collections::HashSet<String> = doc
            .descendants()
            .filter(|n| n.has_tag_name("text"))
            .map(|t| {
                t.descendants()
                    .filter(|d| d.is_text())
                    .filter_map(|d| d.text())
                    .collect()
            })
            .collect();
        for label in labels.as_array().unwrap() {
            let label = label.as_str().unwrap();
            assert!(texts.contains(label), "{name}: missing label {label:?}");
        }
    }
    assert_eq!(checked, 10);
}
#[test]
fn existing_examples_keep_regular_text_without_style_attributes() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/diagrams");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "puml"))
        .collect();
    paths.sort();
    // C4 examples use the bold and italic faces; every other example stays regular except its title.
    let (c4, paths): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with("c4-"))
    });
    assert_eq!(c4.len(), 3);
    for path in c4 {
        let source = std::fs::read_to_string(&path).unwrap();
        let svg = render_svg(&source, &Options::default()).unwrap();
        let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
        assert!(xml.contains("font-weight=\"bold\""), "{}", path.display());
    }
    assert!(!paths.is_empty());
    for path in paths {
        let source = std::fs::read_to_string(&path).unwrap();
        let title = source.lines().find_map(|l| {
            l.trim()
                .strip_prefix("title ")
                .map(|t| t.trim().to_string())
        });
        let packages: Vec<String> = source
            .lines()
            .filter_map(|l| {
                let rest = l
                    .trim()
                    .strip_prefix("package ")
                    .or_else(|| l.trim().strip_prefix("namespace "))?;
                let name = match rest.strip_prefix('"') {
                    Some(quoted) => quoted.split('"').next()?,
                    None => rest.split([' ', '{']).next()?,
                };
                Some(name.to_string())
            })
            .collect();
        let svg = render_svg(&source, &Options::default())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
        let doc = roxmltree::Document::parse(xml).unwrap();
        let texts: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("text"))
            .collect();
        assert!(!texts.is_empty(), "{}", path.display());
        for text in texts {
            // Bold text outside C4 is the diagram title and package names (PlantUML draws both bold).
            let is_package = text.text().is_some_and(|t| packages.iter().any(|p| p == t));
            let is_title = title.as_deref().is_some_and(|t| text.text() == Some(t));
            if is_package || is_title {
                assert_eq!(
                    text.attribute("font-weight"),
                    Some("bold"),
                    "{}",
                    path.display()
                );
            } else {
                assert_eq!(text.attribute("font-weight"), None, "{}", path.display());
            }
            assert_eq!(text.attribute("font-style"), None, "{}", path.display());
        }
    }
}

// PlantUML 1.2026.10 reference measurements (examples/comparison/plantuml/*.svg):
// titles are bold 14 and centred; route polylines are stroked at 1.0; node boxes at 0.5;
// edge and message labels and notes are 13; activity actions are 12; activity decisions and
// branch labels are 11; class names, members and participants stay 14.

fn example_sources(dir: &str) -> Vec<(std::path::PathBuf, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(dir);
    let mut paths: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "puml"))
        .collect();
    paths.sort();
    paths
        .into_iter()
        .map(|p| {
            let source = std::fs::read_to_string(&p).unwrap();
            (p, source)
        })
        .collect()
}

fn render_xml(source: &str) -> String {
    let svg = render_svg(source, &Options::default()).unwrap();
    String::from_utf8(svg[0].bytes.clone()).unwrap()
}

/// The stroke width a shape inherits: the nearest `stroke-width` on itself or an ancestor.
fn effective_stroke(node: roxmltree::Node) -> f64 {
    node.ancestors()
        .find_map(|n| n.attribute("stroke-width"))
        .expect("stroke width is set")
        .parse()
        .unwrap()
}

fn text_node<'a, 'i>(doc: &'a roxmltree::Document<'i>, content: &str) -> roxmltree::Node<'a, 'i> {
    doc.descendants()
        .find(|n| n.has_tag_name("text") && n.text() == Some(content))
        .unwrap_or_else(|| panic!("no text element {content:?}"))
}

fn font_size(node: roxmltree::Node) -> f64 {
    node.attribute("font-size").unwrap().parse().unwrap()
}

#[test]
fn example_titles_are_bold_and_centred_over_the_canvas() {
    let mut checked = 0;
    for (path, source) in example_sources("examples/diagrams") {
        let Some(title) = source.lines().find_map(|l| {
            l.trim()
                .strip_prefix("title ")
                .map(|t| t.trim().to_string())
        }) else {
            continue;
        };
        checked += 1;
        let xml = render_xml(&source);
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let canvas: f64 = doc
            .root_element()
            .attribute("width")
            .unwrap()
            .parse()
            .unwrap();
        let node = text_node(&doc, &title);
        let ctx = path.display();
        assert_eq!(
            node.attribute("font-weight"),
            Some("bold"),
            "{ctx}: title weight"
        );
        let style = TextStyle {
            size: font_size(node),
            weight: FontWeight::Bold,
            ..TextStyle::default()
        };
        let width = BundledFont.measure(&title, &style).unwrap().width;
        let x: f64 = node.attribute("x").unwrap().parse().unwrap();
        let centre = x + width / 2.0;
        assert!(
            (centre - canvas / 2.0).abs() <= 1.0,
            "{ctx}: title centre {centre:.2} is not the canvas centre {:.2}",
            canvas / 2.0
        );
    }
    assert!(checked >= 20, "only {checked} titled examples");
}

#[test]
fn example_route_polylines_and_node_boxes_use_plantuml_stroke_widths() {
    for (path, source) in example_sources("examples/diagrams") {
        let xml = render_xml(&source);
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let ctx = path.display();
        for route in doc.descendants().filter(|n| n.has_tag_name("polyline")) {
            let width = effective_stroke(route);
            assert!(
                (width - 1.0).abs() <= 0.05,
                "{ctx}: route stroke {width} is not PlantUML's 1.0"
            );
        }
        for shape in doc.descendants().filter(|n| n.has_tag_name("rect")) {
            if shape.attribute("data-role").is_none() {
                continue;
            }
            let width = effective_stroke(shape);
            assert!(
                (width - 0.5).abs() <= 0.05,
                "{ctx}: box stroke {width} is not PlantUML's 0.5"
            );
        }
    }
}

#[test]
fn label_note_and_activity_texts_use_plantuml_role_sizes() {
    // (example, text, PlantUML size). Each text is the first with that content.
    let expected = [
        ("classes", "persists", 13.0),
        ("sequence", "POST /orders", 13.0),
        ("sequence-notes", "retries are", 13.0),
        ("activity", "Read request", 12.0),
        ("activity", "Valid request?", 11.0),
        ("activity", "yes", 11.0),
        // Names, participants and members keep PlantUML's 14.
        ("classes", "Order", 14.0),
        ("sequence", "Web client", 14.0),
    ];
    for (name, content, size) in expected {
        let source = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("examples/diagrams")
                .join(format!("{name}.puml")),
        )
        .unwrap();
        let xml = render_xml(&source);
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let node = text_node(&doc, content);
        assert_eq!(font_size(node), size, "{name}: {content:?}");
    }
}

#[test]
fn notes_are_drawn_with_a_folded_corner_like_plantuml() {
    let svg = render_xml("@startuml\nclass A\nnote right of A : hello\n@enduml");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    // A note is no plain rectangle: its outline is a path with the top-right corner cut, plus a
    // flap path for the folded triangle, both in the note fill.
    let note_fill = "#fef9c3";
    assert!(
        !doc.descendants()
            .any(|n| n.has_tag_name("rect") && n.attribute("fill") == Some(note_fill)),
        "note box must not be a plain rect"
    );
    let flaps: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("path") && n.attribute("fill") == Some(note_fill))
        .collect();
    assert_eq!(
        flaps.len(),
        2,
        "one outline path and one fold flap expected"
    );
    let outline = flaps[0].attribute("d").unwrap();
    assert_eq!(
        outline.matches('L').count(),
        4,
        "cut corner adds one segment: {outline}"
    );
    let flap = flaps[1].attribute("d").unwrap();
    assert_eq!(
        flap.matches('L').count(),
        2,
        "fold flap is a triangle: {flap}"
    );
}

#[test]
fn packages_are_drawn_with_a_bold_name_on_a_folder_tab() {
    let svg = render_xml("@startuml\npackage Core {\nclass A\n}\n@enduml");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    // A package frame is one open path: a tab over the name, then the frame sides and bottom.
    // A plain rectangle frame is what PlantUML does not draw.
    assert!(
        !doc.descendants()
            .any(|n| n.has_tag_name("rect") && n.attribute("data-role") == Some("package")),
        "package frame must not be a plain rect"
    );
    let frames: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("path") && n.attribute("data-role") == Some("package"))
        .collect();
    assert_eq!(frames.len(), 1, "one tabbed frame path expected");
    let d = frames[0].attribute("d").unwrap();
    assert_eq!(
        d.matches('L').count(),
        5,
        "tab, slant, right, bottom, left: {d}"
    );
    assert!(d.ends_with('Z'), "frame path closes: {d}");
    assert_eq!(font_size(text_node(&doc, "Core")), 14.0);
    assert_eq!(
        text_node(&doc, "Core").attribute("font-weight"),
        Some("bold"),
        "package name is bold like PlantUML"
    );
}
