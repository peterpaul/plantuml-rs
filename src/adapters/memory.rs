use crate::{Diagnostic, DiagnosticCode, IncludeResolver, SourceDocument, SourceReader};
use std::collections::BTreeMap;
#[derive(Default)]
pub struct MemoryResolver {
    sources: BTreeMap<String, String>,
}
impl MemoryResolver {
    pub fn new<K: Into<String>, V: Into<String>>(
        sources: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        Self {
            sources: sources
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }
}
impl IncludeResolver for MemoryResolver {
    fn resolve(&self, _: &SourceDocument, target: &str) -> Result<SourceDocument, Diagnostic> {
        self.sources
            .get(target)
            .map(|s| SourceDocument::new(target, s.clone()))
            .ok_or_else(|| {
                Diagnostic::new(
                    DiagnosticCode::IncludeDenied,
                    format!("include unavailable: {target}"),
                )
            })
    }
}
pub struct DenyIncludes;
impl IncludeResolver for DenyIncludes {
    fn resolve(&self, _: &SourceDocument, target: &str) -> Result<SourceDocument, Diagnostic> {
        Err(Diagnostic::new(
            DiagnosticCode::IncludeDenied,
            format!("include {target} requires an explicit resolver"),
        ))
    }
}
pub struct MemoryReader(pub Vec<SourceDocument>);
impl SourceReader for MemoryReader {
    fn read(&mut self) -> Result<Vec<SourceDocument>, Diagnostic> {
        Ok(std::mem::take(&mut self.0))
    }
}
