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
#[test]
fn eight_family_document_preserves_ports_and_artifact_order() {
    let resolver = MemoryResolver::new([
        ("objects", "object A {\nx = 1\n}\nA --> B : link\nobject B"),
        ("usecases", "actor User\nUser --> (Login)"),
    ]);
    let mut reader = plantuml_rs::adapters::memory::MemoryReader(vec![SourceDocument::new(
        "virtual",
        "@startuml\nA -> B: message\n@enduml\n@startuml\nclass K\n@enduml\n@startmindmap\n* root\n@endmindmap\n@startuml\nstart\n:work;\nstop\n@enduml\n@startuml\n[*] --> Idle\n@enduml\n@startuml\n[Api] --> [Store]\n@enduml\n@startuml\n!include objects\n@enduml\n@startuml\n!include usecases\n@enduml",
    )]);
    let generator = Recording(Default::default());
    let artifacts = Compiler::new(Options::default())
        .compile(reader.read().unwrap(), &resolver, &BundledFont, &generator)
        .unwrap();
    assert_eq!(artifacts.len(), 8);
    let calls = generator.0.into_inner();
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        (0..8).collect::<Vec<_>>()
    );
    let has = |i: usize, t: &str| calls[i].2.iter().any(|x| x == t);
    assert!(has(6, "A") && has(6, "x = 1") && has(6, "link"));
    assert!(has(7, "User") && has(7, "Login"));
    for a in &artifacts {
        roxmltree::Document::parse(std::str::from_utf8(&a.bytes).unwrap()).unwrap();
    }
}
#[test]
fn custom_measurer_drives_object_and_usecase_geometry() {
    struct Fixed(f64);
    impl TextMeasurer for Fixed {
        fn measure(&self, text: &str, _: &TextStyle) -> Result<TextMetrics, Diagnostic> {
            Ok(TextMetrics {
                width: self.0 * text.chars().count() as f64,
                ascent: 10.0,
                descent: 3.0,
            })
        }
    }
    for source in [
        "@startuml\nobject \"a long object name\" as A\n@enduml",
        "@startuml\n(a long use case name)\n@enduml",
    ] {
        let width = |m: &Fixed| {
            Pipeline::new(vec![SourceDocument::new("m", source)], Options::default())
                .unwrap()
                .preprocess(&DenyIncludes)
                .unwrap()
                .parse()
                .unwrap()
                .validate()
                .unwrap()
                .layout(m)
                .unwrap()
                .scenes()[0]
                .bounds()
                .width
        };
        assert!(width(&Fixed(20.0)) > width(&Fixed(5.0)) + 200.0, "{source}");
    }
}
#[test]
fn cumulative_limits_include_buffered_fields_and_links() {
    // Objects: 2 nodes + 2 fields + 1 link; use cases: 2 nodes + 1 link.
    let source = "@startuml\nA : early\nobject A {\nx\n}\nA --> B\nobject B\n@enduml\n@startuml\nactor U\nU --> (Go)\n@enduml";
    let mut options = Options::default();
    options.limits.elements = 8;
    render_svg(source, &options).unwrap();
    for limit in [7, 4, 1] {
        options.limits.elements = limit;
        let err = render_svg(source, &options).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::ResourceLimit, "limit {limit}");
    }
}
fn sparse_objects(n: usize) -> String {
    let mut s = String::from("@startuml\n");
    for i in 0..n {
        s.push_str(&format!("object O{i} {{\nid = {i}\nv = {}\n}}\n", i * 2));
    }
    for i in 0..n.saturating_sub(1) {
        s.push_str(&format!("O{i} --> O{} : e{i}\n", i + 1));
        if i > 0 && i % 10 == 0 {
            s.push_str(&format!("O{i} --> O{} : b{i}\n", i - 5));
        }
    }
    s + "@enduml\n"
}
fn sparse_usecases(n: usize) -> String {
    let mut s = String::from("@startuml\nactor A0\nactor A1\n");
    for i in 0..n {
        s.push_str(&format!("usecase U{i}\n"));
    }
    for i in 0..n {
        s.push_str(&format!("A{} --> U{i}\n", i % 2));
        if i + 1 < n {
            s.push_str(&format!("U{i} --> U{} : e{i}\n", i + 1));
        }
        if i > 0 && i % 10 == 0 {
            s.push_str(&format!("U{i} --> U{} : b{i}\n", i - 5));
        }
    }
    s + "@enduml\n"
}
#[test]
fn sparse_object_and_usecase_graphs_are_deterministic_and_bounded() {
    for source in [sparse_objects(1000), sparse_usecases(1000)] {
        let a = render_svg(&source, &Options::default()).unwrap();
        assert_eq!(
            a[0].bytes,
            render_svg(&source, &Options::default()).unwrap()[0].bytes
        );
        roxmltree::Document::parse(std::str::from_utf8(&a[0].bytes).unwrap()).unwrap();
        let mut options = Options::default();
        options.limits.dimension = 500.0;
        assert_eq!(
            render_svg(&source, &options).unwrap_err().code,
            DiagnosticCode::ResourceLimit
        );
    }
}
/// Virtual reader that hands out its documents once.
struct OnceReader(Option<Vec<SourceDocument>>);
impl SourceReader for OnceReader {
    fn read(&mut self) -> Result<Vec<SourceDocument>, Diagnostic> {
        self.0
            .take()
            .ok_or_else(|| Diagnostic::new(DiagnosticCode::Io, "documents already read"))
    }
}
/// Bundled measurement that records every requested weight and slant.
#[derive(Default)]
struct StyleLog(std::cell::RefCell<Vec<(FontWeight, FontStyle)>>);
impl TextMeasurer for StyleLog {
    fn measure(&self, text: &str, style: &TextStyle) -> Result<TextMetrics, Diagnostic> {
        self.0.borrow_mut().push((style.weight, style.style));
        BundledFont.measure(text, style)
    }
}
#[test]
fn nine_family_document_preserves_ports_and_artifact_order() {
    let resolver = MemoryResolver::new([
        ("objects", "object A {\nx = 1\n}\nA --> B : link\nobject B"),
        ("usecases", "actor User\nUser --> (Login)"),
        (
            "c4",
            "!include <C4/C4_Container>\nPerson(u, \"Customer\")\nSystem_Boundary(s, \"Shop\") {\nContainer(w, \"Web\", \"Rust\", \"Serves pages\")\n}\nRel(u, s, \"Buys\", \"HTTPS\")",
        ),
    ]);
    let mut reader = OnceReader(Some(vec![SourceDocument::new(
        "virtual",
        "@startuml\nA -> B: message\n@enduml\n@startuml\nclass K\n@enduml\n@startmindmap\n* root\n@endmindmap\n@startuml\nstart\n:work;\nstop\n@enduml\n@startuml\n[*] --> Idle\n@enduml\n@startuml\n[Api] --> [Store]\n@enduml\n@startuml\n!include objects\n@enduml\n@startuml\n!include usecases\n@enduml\n@startuml\n!include c4\n@enduml",
    )]));
    let generator = Recording(Default::default());
    let measurer = StyleLog::default();
    let artifacts = Compiler::new(Options::default())
        .compile(reader.read().unwrap(), &resolver, &measurer, &generator)
        .unwrap();
    assert!(reader.read().is_err(), "the reader port was consumed once");
    assert_eq!(artifacts.len(), 9);
    let calls = generator.0.into_inner();
    assert_eq!(
        calls.iter().map(|c| c.0).collect::<Vec<_>>(),
        (0..9).collect::<Vec<_>>()
    );
    let has = |i: usize, t: &str| calls[i].2.iter().any(|x| x == t);
    assert!(has(0, "message") && has(1, "K") && has(2, "root") && has(3, "work"));
    assert!(has(4, "Idle") && has(5, "Api"));
    assert!(has(6, "A") && has(6, "x = 1") && has(6, "link"));
    assert!(has(7, "User") && has(7, "Login"));
    assert!(has(8, "Customer") && has(8, "Web") && has(8, "Buys") && has(8, "[HTTPS]"));
    assert!(has(8, "Shop") && has(8, "[Rust]") && has(8, "Serves pages"));
    // The custom measurer received the C4 bold and italic faces it is drawn with.
    let styles = measurer.0.into_inner();
    assert!(styles.contains(&(FontWeight::Bold, FontStyle::Normal)));
    assert!(styles.contains(&(FontWeight::Regular, FontStyle::Italic)));
    for (i, a) in artifacts.iter().enumerate() {
        assert_eq!(a.diagram_index, i);
        assert_eq!(a.media_type, "image/svg+xml");
        roxmltree::Document::parse(std::str::from_utf8(&a.bytes).unwrap()).unwrap();
    }
}
#[test]
fn cumulative_limits_span_c4_and_other_blocks() {
    // Objects: 2 nodes + 1 link; C4: 1 person + 1 boundary + 1 container + 1 relation.
    let objects = "@startuml\nobject A\nA --> B\nobject B\n@enduml\n";
    let c4 = "@startuml\n!include <C4/C4_Container>\nPerson(a, \"A\")\nSystem_Boundary(b, \"B\") {\nContainer(c, \"C\")\n}\nRel(a, b, \"x\")\n@enduml\n";
    // Each order: the source, the budget of the first block alone and the line of the
    // first item of the second block, which is charged against the remaining budget.
    for (source, first, line) in [
        (format!("{objects}{c4}"), 3, 8),
        (format!("{c4}{objects}"), 4, 10),
    ] {
        let mut options = Options::default();
        options.limits.elements = 7;
        assert_eq!(render_svg(&source, &options).unwrap().len(), 2);
        for limit in [6, 4, 1] {
            options.limits.elements = limit;
            let err = render_svg(&source, &options).unwrap_err();
            assert_eq!(err.code, DiagnosticCode::ResourceLimit, "limit {limit}");
        }
        options.limits.elements = first;
        let err = render_svg(&source, &options).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::ResourceLimit);
        assert_eq!(err.span.unwrap().line, line, "{source}");
    }
}
/// `n` containers in system boundaries of ten, five systems per enterprise boundary, with
/// a relation chain, a back link every tenth element and a boundary end every twentieth.
fn sparse_c4(n: usize) -> String {
    let mut s = String::from("@startuml\n!include <C4/C4_Container>\n");
    for i in 0..n {
        if i % 50 == 0 {
            s.push_str(&format!(
                "Enterprise_Boundary(e{}, \"E{}\") {{\n",
                i / 50,
                i / 50
            ));
        }
        if i % 10 == 0 {
            s.push_str(&format!(
                "System_Boundary(s{}, \"S{}\") {{\n",
                i / 10,
                i / 10
            ));
        }
        s.push_str(&format!("Container(c{i}, \"C{i}\", \"T\")\n"));
        if i % 10 == 9 || i + 1 == n {
            s.push_str("}\n");
        }
        if i % 50 == 49 || i + 1 == n {
            s.push_str("}\n");
        }
    }
    for i in 0..n.saturating_sub(1) {
        s.push_str(&format!("Rel(c{i}, c{}, \"e{i}\")\n", i + 1));
        if i > 0 && i % 10 == 0 {
            s.push_str(&format!("Rel(c{i}, c{}, \"b{i}\")\n", i - 5));
        }
        if i > 0 && i % 20 == 0 {
            s.push_str(&format!(
                "Rel(c{i}, s{}, \"g{i}\")\n",
                (i / 10 + 3) % n.div_ceil(10)
            ));
        }
    }
    s + "@enduml\n"
}
#[test]
fn thousand_element_c4_is_deterministic_and_bounded() {
    let source = sparse_c4(1000);
    let a = render_svg(&source, &Options::default()).unwrap();
    assert_eq!(
        a[0].bytes,
        render_svg(&source, &Options::default()).unwrap()[0].bytes
    );
    let xml = std::str::from_utf8(&a[0].bytes).unwrap();
    let doc = roxmltree::Document::parse(xml).unwrap();
    for name in ["C0", "C999", "S99", "E19", "e998", "b990", "g980"] {
        assert!(doc.descendants().any(|n| n.text() == Some(name)), "{name}");
    }
    for (dimension, primitives) in [(500.0, 1_000_000), (1_000_000.0, 50)] {
        let mut options = Options::default();
        options.limits.dimension = dimension;
        options.limits.primitives = primitives;
        let err = render_svg(&source, &options).unwrap_err();
        assert_eq!(err.code, DiagnosticCode::ResourceLimit);
    }
}
