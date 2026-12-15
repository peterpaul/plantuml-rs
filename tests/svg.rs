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
    // C4 examples use the bold and italic faces; every other example stays regular.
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
            assert_eq!(text.attribute("font-weight"), None, "{}", path.display());
            assert_eq!(text.attribute("font-style"), None, "{}", path.display());
        }
    }
}
