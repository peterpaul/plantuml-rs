use plantuml_rs::{Diagram, Options, Pipeline, SourceDocument, render_svg, write_artifact};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let diagrams = render_svg("@startuml\nAlice -> Bob: hello\n@enduml", &Options::default())?;
    write_artifact(&diagrams[0], &mut std::io::stdout().lock())?;
    let source = "@startuml\n[*] --> Idle\nIdle --> [*]\n@enduml\n@startuml\n[Api] --> [Store] : save\n@enduml";
    let parsed = Pipeline::new(vec![SourceDocument::new("graphs", source)], Options::default())?
        .preprocess(&plantuml_rs::adapters::memory::DenyIncludes)?
        .parse()?;
    for d in parsed.diagrams() {
        match &d.model {
            Diagram::State(s) => assert_eq!(s.transitions.len(), 2),
            Diagram::Component(c) => assert_eq!(c.links.len(), 1),
            _ => return Err("unexpected family".into()),
        }
    }
    assert_eq!(render_svg(source, &Options::default())?.len(), 2);
    Ok(())
}
