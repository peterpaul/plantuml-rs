use plantuml_rs::adapters::{
    memory::{DenyIncludes, MemoryResolver},
    svg::SvgGenerator,
};
use plantuml_rs::*;
struct SceneCount;
impl Generator for SceneCount {
    fn generate(&self, scene: &Scene, index: usize) -> Result<Artifact, Diagnostic> {
        Ok(Artifact {
            media_type: "text/plain".into(),
            bytes: scene.primitives().len().to_string().into_bytes(),
            diagram_index: index,
            suggested_name: None,
        })
    }
}
#[test]
fn custom_generator_and_include_work_in_memory() {
    let resolver = MemoryResolver::new([("part", "A -> B: hello")]);
    let artifacts = Compiler::new(Options::default())
        .compile(
            vec![SourceDocument::new(
                "root",
                "@startuml\n!include part\n@enduml",
            )],
            &resolver,
            &BundledFont,
            &SceneCount,
        )
        .unwrap();
    assert!(
        String::from_utf8(artifacts[0].bytes.clone())
            .unwrap()
            .parse::<usize>()
            .unwrap()
            > 5
    );
}
#[test]
fn convenience_matches_staged_api() {
    let text = "@startuml\nA -> B: hi\n@enduml";
    let a = render_svg(text, &Options::default()).unwrap();
    let b = Pipeline::new(vec![SourceDocument::new("input", text)], Options::default())
        .unwrap()
        .preprocess(&DenyIncludes)
        .unwrap()
        .parse()
        .unwrap()
        .validate()
        .unwrap()
        .layout(&BundledFont)
        .unwrap()
        .generate(&SvgGenerator)
        .unwrap();
    assert_eq!(a[0].bytes, b[0].bytes);
}
struct Broken;
impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("full"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
#[test]
fn failing_writer_propagates_error() {
    let a = render_svg("@startuml\nA -> B: hi\n@enduml", &Options::default()).unwrap();
    assert!(write_artifact(&a[0], &mut Broken).is_err());
}
#[test]
fn multi_diagram_generation_is_all_or_error() {
    assert!(
        render_svg(
            "@startuml\nA -> B: yes\n@enduml\n@startuml\nunknown\n@enduml",
            &Options::default()
        )
        .is_err()
    );
}
#[test]
fn all_four_families_use_the_same_custom_generator_and_virtual_reader() {
    let mut reader = plantuml_rs::adapters::memory::MemoryReader(vec![SourceDocument::new(
        "virtual",
        "@startmindmap\n* root\n** branch\n@endmindmap\n@startuml\nstart\n:work;\nstop\n@enduml\n@startuml\nclass A\n@enduml\n@startuml\nA -> B: message\n@enduml",
    )]);
    let results = Compiler::new(Options::default())
        .compile(
            reader.read().unwrap(),
            &DenyIncludes,
            &BundledFont,
            &SceneCount,
        )
        .unwrap();
    assert_eq!(results.len(), 4);
    for (i, a) in results.iter().enumerate() {
        assert_eq!(a.diagram_index, i);
        assert_eq!(a.media_type, "text/plain");
        assert!(
            std::str::from_utf8(&a.bytes)
                .unwrap()
                .parse::<usize>()
                .unwrap()
                > 0
        );
    }
}
struct Recording(std::cell::RefCell<Vec<(usize, usize, Vec<String>)>>);
impl Generator for Recording {
    fn generate(&self, scene: &Scene, index: usize) -> Result<Artifact, Diagnostic> {
        let texts = scene
            .primitives()
            .iter()
            .filter_map(|p| match p {
                Primitive::Text { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        let rounded = scene
            .primitives()
            .iter()
            .filter(|p| matches!(p, Primitive::RoundedRect { role, .. } if role == "state"))
            .count();
        self.0.borrow_mut().push((index, rounded, texts));
        SvgGenerator.generate(scene, index)
    }
}
#[test]
fn six_family_document_preserves_artifact_order_and_adapters() {
    let resolver = MemoryResolver::new([
        ("state", "state Idle\n[*] --> Idle : boot\nIdle --> [*]"),
        ("component", "[Api] ..> [Store] : persist"),
    ]);
    let mut reader = plantuml_rs::adapters::memory::MemoryReader(vec![SourceDocument::new(
        "virtual",
        "@startuml\nA -> B: message\n@enduml\n@startuml\nclass K\n@enduml\n@startmindmap\n* root\n@endmindmap\n@startuml\nstart\n:work;\nstop\n@enduml\n@startuml\n!include state\n@enduml\n@startuml\n!include component\n@enduml",
    )]);
    let generator = Recording(Default::default());
    let artifacts = Compiler::new(Options::default())
        .compile(reader.read().unwrap(), &resolver, &BundledFont, &generator)
        .unwrap();
    assert_eq!(artifacts.len(), 6);
    let calls = generator.0.into_inner();
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        vec![0, 1, 2, 3, 4, 5]
    );
    for (i, a) in artifacts.iter().enumerate() {
        assert_eq!(a.diagram_index, i);
        roxmltree::Document::parse(std::str::from_utf8(&a.bytes).unwrap()).unwrap();
    }
    let has = |i: usize, t: &str| calls[i].2.iter().any(|x| x == t);
    assert!(has(0, "message") && has(1, "K") && has(2, "root") && has(3, "work"));
    assert!(has(4, "Idle") && has(4, "boot") && calls[4].1 == 1);
    assert!(has(5, "Api") && has(5, "Store") && has(5, "persist") && calls[5].1 == 0);
}
fn sparse(n: usize, state: bool) -> String {
    let mut s = String::from("@startuml\n");
    for i in 0..n {
        if state {
            s.push_str(&format!("state S{i}\n"));
        } else {
            s.push_str(&format!("component C{i}\n"));
        }
    }
    let p = if state { "S" } else { "C" };
    for i in 0..n.saturating_sub(1) {
        s.push_str(&format!("{p}{i} --> {p}{} : e{i}\n", i + 1));
        if i > 0 && i % 10 == 0 {
            s.push_str(&format!("{p}{i} --> {p}{} : b{i}\n", i - 5));
        }
    }
    s.push_str("@enduml\n");
    s
}
#[test]
fn new_graphs_are_deterministic_bounded_and_iterative() {
    for state in [true, false] {
        let source = sparse(1000, state);
        let a = render_svg(&source, &Options::default()).unwrap();
        let b = render_svg(&source, &Options::default()).unwrap();
        assert_eq!(a[0].bytes, b[0].bytes);
        let xml = std::str::from_utf8(&a[0].bytes).unwrap();
        let doc = roxmltree::Document::parse(xml).unwrap();
        let width: f64 = doc
            .root_element()
            .attribute("width")
            .unwrap()
            .parse()
            .unwrap();
        let height: f64 = doc
            .root_element()
            .attribute("height")
            .unwrap()
            .parse()
            .unwrap();
        assert!(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0);
        for (dimension, primitives) in [(500.0, 1_000_000), (1_000_000.0, 50)] {
            let mut options = Options::default();
            options.limits.dimension = dimension;
            options.limits.primitives = primitives;
            let err = render_svg(&source, &options).unwrap_err();
            assert_eq!(err.code, DiagnosticCode::ResourceLimit);
        }
    }
    let escaped = render_svg(
        "@startuml\n[A & <B>] --> [C] : \"x\" < y\n@enduml",
        &Options::default(),
    )
    .unwrap();
    let xml = std::str::from_utf8(&escaped[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    assert!(doc.descendants().any(|n| n.text() == Some("A & <B>")));
}
#[test]
fn cumulative_limits_span_state_and_component_blocks() {
    // State: 2 nodes + 1 description + 1 transition; component: 2 nodes + 1 link.
    let source = "@startuml\nstate A\nA : d\nA --> B\n@enduml\n@startuml\n[X] --> [Y]\n@enduml";
    let mut options = Options::default();
    options.limits.elements = 7;
    render_svg(source, &options).unwrap();
    for limit in [6, 4] {
        options.limits.elements = limit;
        let err = render_svg(source, &options).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::ResourceLimit, "limit {limit}");
    }
}
