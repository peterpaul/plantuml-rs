use plantuml_rs::adapters::{
    memory::{DenyIncludes, MemoryResolver},
    svg::SvgGenerator,
};
use plantuml_rs::*;
fn parse(source: &str) -> Result<Pipeline<Validated>, Diagnostic> {
    Pipeline::new(
        vec![SourceDocument::new("memory", source)],
        Options::default(),
    )?
    .preprocess(&DenyIncludes)?
    .parse()?
    .validate()
}
#[test]
fn depth_markers_preserve_hierarchy_and_order() {
    let p = parse("@startmindmap map\n* Root\n** Left\n*** Leaf\n** Right\n@endmindmap").unwrap();
    let Diagram::MindMap(tree) = &p.diagrams()[0].model else {
        panic!("family")
    };
    assert_eq!(
        tree.nodes
            .iter()
            .map(|n| (n.label.as_str(), n.parent))
            .collect::<Vec<_>>(),
        vec![
            ("Root", None),
            ("Left", Some(0)),
            ("Leaf", Some(1)),
            ("Right", Some(0))
        ]
    );
}
#[test]
fn malformed_depths_roots_and_delimiters_fail() {
    for text in [
        "** no root",
        "* root\n*** skipped",
        "* first\n* second",
        "*",
        "* root\nleft side",
    ] {
        assert!(
            parse(&format!("@startmindmap\n{text}\n@endmindmap")).is_err(),
            "{text}"
        );
    }
    assert_eq!(
        parse("@startmindmap\n* root\n@enduml").unwrap_err().code,
        DiagnosticCode::Syntax
    );
}
#[test]
fn mixed_document_uses_existing_output_adapter() {
    let artifacts = render_svg(
        "@startuml\nA -> B: hello\n@enduml\n@startmindmap\n* root\n** branch\n@endmindmap",
        &Options::default(),
    )
    .unwrap();
    assert_eq!(artifacts.len(), 2);
    assert!(String::from_utf8_lossy(&artifacts[1].bytes).contains("branch"));
}
#[test]
fn deep_and_wide_trees_are_iterative_and_inside_bounds() {
    for wide in [false, true] {
        let mut s = String::from("@startmindmap\n* root\n");
        for i in 1..1000 {
            s.push_str(&format!(
                "{} node {i}\n",
                "*".repeat(if wide { 2 } else { i + 1 })
            ));
        }
        s.push_str("@endmindmap");
        let p = parse(&s).unwrap().layout(&BundledFont).unwrap();
        let scene = &p.scenes()[0];
        let nodes: Vec<_> = scene
            .primitives()
            .iter()
            .filter_map(|p| {
                if let Primitive::Rect { bounds, role, .. } = p {
                    (role == "mindmap").then_some(*bounds)
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(nodes.len(), 1000);
        for n in nodes {
            assert!(
                n.x + n.width <= scene.bounds().width && n.y + n.height <= scene.bounds().height
            );
        }
    }
}
#[test]
fn mindmap_budget_and_include_provenance_survive_stages() {
    let resolver = MemoryResolver::new([("a", "!include b"), ("b", "* root\n*** skipped")]);
    let err = Compiler::new(Options::default())
        .compile(
            vec![SourceDocument::new(
                "root",
                "@startmindmap\n!include a\n@endmindmap",
            )],
            &resolver,
            &BundledFont,
            &SvgGenerator,
        )
        .unwrap_err();
    assert_eq!(err.span.unwrap().source, "b");
    assert_eq!(err.context.len(), 2);
    let mut options = Options::default();
    options.limits.elements = 1;
    let err = render_svg(
        "@startmindmap\n* root\n** over budget\nunknown later\n@endmindmap",
        &options,
    )
    .unwrap_err();
    assert_eq!(err.code, DiagnosticCode::ResourceLimit);
}
