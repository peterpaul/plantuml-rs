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
