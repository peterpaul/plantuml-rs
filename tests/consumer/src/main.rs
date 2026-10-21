use plantuml_rs::{Diagram, Options, Pipeline, SourceDocument, render_svg, write_artifact};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let diagrams = render_svg("@startuml\nAlice -> Bob: hello\n@enduml", &Options::default())?;
    write_artifact(&diagrams[0], &mut std::io::stdout().lock())?;
    let source = "@startuml\n[*] --> Idle\nIdle --> [*]\n@enduml\n@startuml\n[Api] --> [Store] : save\n@enduml\n@startuml\nobject A {\nx = 1\n}\nA --> A\n@enduml\n@startuml\nactor U\nU --> (Go)\n@enduml";
    let parsed = Pipeline::new(vec![SourceDocument::new("graphs", source)], Options::default())?
        .preprocess(&plantuml_rs::adapters::memory::DenyIncludes)?
        .parse()?;
    for d in parsed.diagrams() {
        match &d.model {
            Diagram::State(s) => assert_eq!(s.transitions.len(), 2),
            Diagram::Component(c) => assert_eq!(c.links.len(), 1),
            Diagram::Object(o) => assert_eq!(o.nodes[0].fields.len(), 1),
            Diagram::UseCase(u) => assert_eq!(u.nodes.len(), 2),
            _ => return Err("unexpected family".into()),
        }
    }
    assert_eq!(render_svg(source, &Options::default())?.len(), 4);
    // The C4 model is public and C4 diagrams render without the CLI features.
    let c4 = "@startuml\n!include <C4/C4_Container>\nPerson(u, \"User\")\nSystem_Boundary(s, \"S\") {\nContainer(w, \"Web\", \"Rust\")\n}\nRel(u, s, \"Uses\")\n@enduml";
    let parsed = Pipeline::new(vec![SourceDocument::new("c4", c4)], Options::default())?
        .preprocess(&plantuml_rs::adapters::memory::DenyIncludes)?
        .parse()?
        .validate()?;
    match &parsed.diagrams()[0].model {
        Diagram::C4(c) => {
            assert_eq!(c.elements[1].boundary, Some(0));
            assert_eq!(c.relations[0].to, plantuml_rs::C4Endpoint::Boundary(0));
        }
        _ => return Err("unexpected family".into()),
    }
    let svg = render_svg(c4, &Options::default())?;
    let text = std::str::from_utf8(&svg[0].bytes)?;
    assert!(text.contains(">Web</text>") && text.contains("font-weight=\"bold\""));
    Ok(())
}
