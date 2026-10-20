//! Native PlantUML compilation with replaceable adapters and ownership-based stages.
pub mod application;
pub mod domain;
pub use application::{options::*, pipeline::*, ports::*};
pub use domain::{diagnostic::*, source::*};
pub mod adapters;
pub mod frontend;
pub use domain::model::*;
pub mod layout;
pub use application::compiler::Compiler;
pub use domain::scene::*;
pub use layout::text::BundledFont;
/// Render one or more diagrams entirely in memory. Includes require an explicit resolver.
///
/// ```
/// use plantuml_rs::{render_svg, Options};
/// let diagrams = render_svg("@startuml\nA -> B: hello\n@enduml", &Options::default())?;
/// assert_eq!(diagrams[0].media_type, "image/svg+xml");
/// # Ok::<(), plantuml_rs::Diagnostic>(())
/// ```
pub fn render_svg(source: &str, options: &Options) -> Result<Vec<Artifact>, Diagnostic> {
    Compiler::new(options.clone()).compile(
        vec![SourceDocument::new("input", source)],
        &adapters::memory::DenyIncludes,
        &BundledFont,
        &adapters::svg::SvgGenerator,
    )
}
/// Deliver bytes to a caller-owned sink, propagating all writer errors.
pub fn write_artifact(
    artifact: &Artifact,
    writer: &mut impl std::io::Write,
) -> std::io::Result<()> {
    writer.write_all(&artifact.bytes)
}
/// Compile-time guarantees for stage ordering.
///
/// ```compile_fail
/// use plantuml_rs::{Pipeline, SourceDocument, Options, adapters::svg::SvgGenerator};
/// let loaded = Pipeline::new(vec![SourceDocument::new("x", "@startuml\nA -> B\n@enduml")], Options::default()).unwrap();
/// loaded.generate(&SvgGenerator); // Only LaidOut can generate.
/// ```
///
/// ```compile_fail
/// use plantuml_rs::{Pipeline, SourceDocument, Options, BundledFont, adapters::memory::DenyIncludes};
/// let parsed = Pipeline::new(vec![SourceDocument::new("x", "@startuml\nA -> B\n@enduml")], Options::default()).unwrap().preprocess(&DenyIncludes).unwrap().parse().unwrap();
/// parsed.layout(&BundledFont); // Validate first.
/// ```
///
/// ```
/// use plantuml_rs::*;
/// use plantuml_rs::adapters::{memory::DenyIncludes, svg::SvgGenerator};
/// let artifacts = Pipeline::new(vec![SourceDocument::new("x", "@startuml\nA -> B\n@enduml")], Options::default())?
///     .preprocess(&DenyIncludes)?.parse()?.validate()?.layout(&BundledFont)?.generate(&SvgGenerator)?;
/// assert_eq!(artifacts.len(), 1);
/// # Ok::<(), Diagnostic>(())
/// ```
pub struct StageOrdering;
#[cfg(feature = "cli")]
pub mod cli;
pub use domain::presentation::Presentation;
