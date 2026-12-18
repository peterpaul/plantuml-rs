use plantuml_rs::*;

fn svg(options: Options) -> String {
    let source = "@startuml\nAlice -> Bob: hi\nnote over Alice: n\n@enduml";
    let rendered = render_svg(source, &options).unwrap();
    String::from_utf8(rendered[0].bytes.clone()).unwrap()
}

/// The `font-family` attribute value of every `<text` element, in document order.
fn text_families(xml: &str) -> Vec<String> {
    xml.split("<text")
        .skip(1)
        .map(|element| {
            let start = element.find("font-family=\"").unwrap() + "font-family=\"".len();
            let end = start + element[start..].find('"').unwrap();
            element[start..end].to_owned()
        })
        .collect()
}

#[test]
fn custom_font_family_reaches_every_text_element() {
    let family = "'Open Sans', sans-serif";
    let xml = svg(Options {
        presentation: Presentation {
            font_family: family.into(),
            ..Presentation::default()
        },
        ..Options::default()
    });
    let families = text_families(&xml);
    assert!(!families.is_empty());
    for value in &families {
        assert_eq!(value, "&apos;Open Sans&apos;, sans-serif", "{xml}");
    }
    assert!(!xml.contains("Liberation Sans"), "{xml}");
}

#[test]
fn empty_font_family_is_rejected() {
    for value in ["", "   "] {
        let error = render_svg(
            "@startuml\nAlice -> Bob\n@enduml",
            &Options {
                presentation: Presentation {
                    font_family: value.into(),
                    ..Presentation::default()
                },
                ..Options::default()
            },
        )
        .unwrap_err();
        assert_eq!(error.code, DiagnosticCode::Syntax, "{value:?}");
    }
}

#[test]
fn default_font_family_output_is_unchanged() {
    let default = svg(Options::default());
    let explicit = svg(Options {
        presentation: Presentation {
            font_family: "Liberation Sans".into(),
            ..Presentation::default()
        },
        ..Options::default()
    });
    assert_eq!(default, explicit);
    assert!(default.contains("font-family=\"Liberation Sans\""));
}
