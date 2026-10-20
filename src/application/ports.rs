use crate::{Diagnostic, SourceDocument};
pub trait SourceReader {
    fn read(&mut self) -> Result<Vec<SourceDocument>, Diagnostic>;
}
pub trait IncludeResolver {
    fn resolve(&self, from: &SourceDocument, target: &str) -> Result<SourceDocument, Diagnostic>;
}
pub trait TextMeasurer {
    fn measure(
        &self,
        text: &str,
        style: &crate::TextStyle,
    ) -> Result<crate::TextMetrics, Diagnostic>;
}
#[derive(Debug)]
pub struct Artifact {
    pub media_type: String,
    pub bytes: Vec<u8>,
    pub diagram_index: usize,
    pub suggested_name: Option<String>,
}
pub trait Generator {
    fn generate(&self, scene: &crate::Scene, diagram_index: usize) -> Result<Artifact, Diagnostic>;
}
