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
