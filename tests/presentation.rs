use plantuml_rs::adapters::memory::DenyIncludes;
use plantuml_rs::*;
fn scene(source: &str, options: Options) -> Pipeline<LaidOut> {
    Pipeline::new(vec![SourceDocument::new("input", source)], options)
        .unwrap()
        .preprocess(&DenyIncludes)
        .unwrap()
        .parse()
        .unwrap()
        .validate()
        .unwrap()
        .layout(&BundledFont)
        .unwrap()
}
#[test]
fn newline_escapes_expand_once_and_literal_backslashes_survive() {
    let svg = render_svg(
        "@startuml\nA -> B: first\\nsecond \\\\n literal\n@enduml",
        &Options::default(),
    )
    .unwrap();
    let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    let labels: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("text"))
        .filter_map(|n| n.text())
        .collect();
    assert!(labels.contains(&"first"));
    assert!(labels.contains(&"second \\n literal"));
}
#[test]
fn font_size_changes_measured_geometry_and_svg_for_every_family() {
    for source in [
        "@startuml\nA -> B: a long message\n@enduml",
        "@startuml\nclass \"A long class name\" as A\n@enduml",
        "@startmindmap\n* root\n** child\n@endmindmap",
        "@startuml\nstate \"A long state name\" as A\n[*] --> A : go\n@enduml",
    ] {
        let small = scene(source, Options::default());
        let mut options = Options::default();
        options.presentation.font_size = 28.0;
        let large = scene(source, options);
        assert!(large.scenes()[0].bounds().width > small.scenes()[0].bounds().width);
        // Every role scales with the base size: PlantUML's role sizes at 14 map to 28 here.
        let roles = [11.0, 12.0, 13.0, 14.0];
        let mut texts = 0;
        for p in large.scenes()[0].primitives() {
            if let Primitive::Text { style, metrics, .. } = p {
                texts += 1;
                assert!(
                    roles
                        .iter()
                        .any(|r| (style.size - 28.0 * r / 14.0).abs() < 1e-9),
                    "{} at {}",
                    source,
                    style.size
                );
                assert!(metrics.ascent > 20.0 * style.size / 28.0);
            }
        }
        assert!(texts > 0);
    }
}
#[test]
fn common_skinparams_are_per_diagram_and_apply_to_svg() {
    let source = "@startmindmap\nskinparam defaultFontSize 20\nskinparam defaultFontColor red\nskinparam backgroundColor #f0f0f0\n* Root\n@endmindmap\n@startuml\nA -> B: plain\n@enduml";
    let a = render_svg(source, &Options::default()).unwrap();
    let first = String::from_utf8_lossy(&a[0].bytes);
    let second = String::from_utf8_lossy(&a[1].bytes);
    assert!(
        first.contains("font-size=\"20.00\"")
            && first.contains("fill=\"red\"")
            && first.contains("fill=\"#f0f0f0\"")
    );
    assert!(second.contains("font-size=\"14.00\"") && !second.contains("fill=\"red\""));
}
#[test]
fn presentation_commands_inside_class_members_remain_literal() {
    let p = scene(
        "@startuml\nclass A {\nskinparam defaultFontSize 99\n}\n@enduml",
        Options::default(),
    );
    assert!(p.scenes()[0].primitives().iter().any(|p|matches!(p,Primitive::Text{text,style,..}if text=="skinparam defaultFontSize 99"&&style.size==14.0)));
}
#[test]
fn invalid_presentation_is_rejected() {
    for value in [0.0, f64::NAN, 1e9] {
        let mut o = Options::default();
        o.presentation.font_size = value;
        assert!(render_svg("@startuml\nA -> B: x\n@enduml", &o).is_err());
    }
    for value in ["url(evil)", "#gggggg", "red\" onload=\"evil"] {
        assert!(
            render_svg(
                &format!("@startmindmap\nskinparam backgroundColor {value}\n* root\n@endmindmap"),
                &Options::default()
            )
            .is_err()
        );
    }
}
#[test]
fn state_description_skinparam_text_is_literal_and_block_skinparam_applies() {
    let p = scene(
        "@startuml\nskinparam defaultFontSize 20\nstate A\nA : skinparam defaultFontSize 80\n@enduml",
        Options::default(),
    );
    assert!(p.scenes()[0].primitives().iter().any(|p| matches!(p, Primitive::Text { text, style, .. } if text == "skinparam defaultFontSize 80" && style.size == 20.0)));
}
#[test]
fn arrow_color_reaches_sequence_and_class_svg() {
    for source in [
        "@startuml\nskinparam ArrowColor red\nA -> B: x\n@enduml",
        "@startuml\nskinparam arrowcolor red\nclass A\nA --> B\n@enduml",
    ] {
        let p = scene(source, Options::default());
        assert_eq!(p.scenes()[0].presentation().line_color, "red");
        let svg = render_svg(source, &Options::default()).unwrap();
        assert!(String::from_utf8_lossy(&svg[0].bytes).contains("stroke=\"red\""));
    }
}
#[test]
fn node_background_reaches_class_and_state_svg() {
    for source in [
        "@startuml\nskinparam NodeBackgroundColor #ff0000\nclass A\n@enduml",
        "@startuml\nskinparam NodeBackgroundColor #ff0000\nstate A\n@enduml",
    ] {
        let p = scene(source, Options::default());
        assert_eq!(p.scenes()[0].presentation().node_fill, "#ff0000");
        let svg = render_svg(source, &Options::default()).unwrap();
        assert!(String::from_utf8_lossy(&svg[0].bytes).contains("fill=\"#ff0000\""));
    }
}
#[test]
fn border_color_remains_unsupported() {
    let error = render_svg(
        "@startuml\nskinparam BorderColor red\nclass A\n@enduml",
        &Options::default(),
    )
    .unwrap_err();
    assert_eq!(error.code, DiagnosticCode::UnsupportedFeature);
}
#[test]
fn invalid_arrow_and_node_colors_are_syntax_errors() {
    for source in [
        "@startuml\nskinparam ArrowColor url(evil)\nA -> B\n@enduml",
        "@startuml\nskinparam NodeBackgroundColor #gggggg\nclass A\n@enduml",
    ] {
        let error = render_svg(source, &Options::default()).unwrap_err();
        assert_eq!(error.code, DiagnosticCode::Syntax);
    }
}

#[test]
fn note_activation_and_ref_fills_follow_the_presentation() {
    let presentation = Presentation {
        note_fill: "#1e293b".into(),
        activation_fill: "#334155".into(),
        frame_fill: "#0b1120".into(),
        ..Presentation::default()
    };
    let source = "@startuml\nAlice -> Bob: hi\nactivate Bob\nnote over Alice: n\nref over Alice, Bob: r\n@enduml";
    let svg = render_svg(
        source,
        &Options {
            presentation,
            ..Options::default()
        },
    )
    .unwrap();
    let xml = std::str::from_utf8(&svg[0].bytes).unwrap();
    for fill in ["#1e293b", "#334155", "#0b1120"] {
        assert!(xml.contains(fill), "missing {fill} in {xml}");
    }
    for default in ["#fef9c3", "#dbeafe", "#ffffff\" stroke"] {
        assert!(
            !xml.contains(default),
            "default {default} leaked into {xml}"
        );
    }
}

#[test]
fn dark_palette_skinparams_reach_notes_activations_and_refs() {
    let source = "@startuml\nskinparam backgroundColor #0f172a\nskinparam defaultFontColor #e2e8f0\nskinparam NoteBackgroundColor #1e293b\nskinparam SequenceLifeLineBackgroundColor #334155\nskinparam SequenceReferenceBackgroundColor #0b1120\nAlice -> Bob: hi\nactivate Bob\nnote over Alice: n\nref over Alice, Bob: r\n@enduml";
    let p = scene(source, Options::default());
    let presentation = p.scenes()[0].presentation();
    assert_eq!(presentation.note_fill, "#1e293b");
    assert_eq!(presentation.activation_fill, "#334155");
    assert_eq!(presentation.frame_fill, "#0b1120");
    let svg = render_svg(source, &Options::default()).unwrap();
    let xml = String::from_utf8_lossy(&svg[0].bytes);
    for fill in ["#1e293b", "#334155", "#0b1120", "#0f172a"] {
        assert!(xml.contains(fill), "missing {fill} in {xml}");
    }
    for default in ["#fef9c3", "#dbeafe"] {
        assert!(
            !xml.contains(default),
            "default {default} leaked into {xml}"
        );
    }
}

#[test]
fn invalid_note_skinparam_color_is_a_syntax_error() {
    let error = render_svg(
        "@startuml\nskinparam NoteBackgroundColor url(evil)\nAlice -> Bob\n@enduml",
        &Options::default(),
    )
    .unwrap_err();
    assert_eq!(error.code, DiagnosticCode::Syntax);
}

#[test]
fn invalid_note_fill_is_rejected() {
    let options = Options {
        presentation: Presentation {
            note_fill: "rebeccapurple".into(),
            ..Presentation::default()
        },
        ..Options::default()
    };
    let source = "@startuml\nAlice -> Bob\n@enduml";
    assert!(render_svg(source, &options).is_err());
}
