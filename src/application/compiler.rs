use crate::{
    Artifact, Diagnostic, Generator, IncludeResolver, Options, Pipeline, SourceDocument,
    TextMeasurer,
};
/// Orchestrates the same public typed stages used by advanced consumers.
pub struct Compiler {
    options: Options,
}
impl Compiler {
    pub fn new(options: Options) -> Self {
        Self { options }
    }
    pub fn compile(
        &self,
        documents: Vec<SourceDocument>,
        resolver: &impl IncludeResolver,
        measurer: &impl TextMeasurer,
        generator: &impl Generator,
    ) -> Result<Vec<Artifact>, Diagnostic> {
        Pipeline::new(documents, self.options.clone())?
            .preprocess(resolver)?
            .parse()?
            .validate()?
            .layout(measurer)?
            .generate(generator)
    }
}
