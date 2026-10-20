use plantuml_rs::{Options, render_svg, write_artifact};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let diagrams = render_svg(
        "@startuml\nAlice -> Bob: hello\n@enduml",
        &Options::default(),
    )?;
    write_artifact(&diagrams[0], &mut std::io::stdout().lock())?;
    Ok(())
}
