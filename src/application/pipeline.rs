use crate::{Diagnostic, DiagnosticCode, Options, SourceDocument};
/// A compilation in a statically known stage. State payloads are private.
#[derive(Debug)]
pub struct Pipeline<S> { pub(crate) state: S, pub(crate) options: Options }
#[derive(Debug)]
pub struct Loaded { pub(crate) documents: Vec<SourceDocument> }
impl Pipeline<Loaded> {
    pub fn new(documents: Vec<SourceDocument>, options: Options) -> Result<Self, Diagnostic> {
        let size = documents.iter().try_fold(0usize, |n, d| n.checked_add(d.text.len()));
        if size.is_none_or(|n| n > options.limits.source_bytes) || !options.limits.dimension.is_finite() || options.limits.dimension <= 0.0 {
            return Err(Diagnostic::new(DiagnosticCode::ResourceLimit, "source or dimension limit exceeded/invalid"));
        }
        Ok(Self { state: Loaded { documents }, options })
    }
    pub fn documents(&self) -> &[SourceDocument] { &self.state.documents }
    pub fn options(&self) -> &Options { &self.options }
}
#[derive(Debug)]
pub struct Expanded { pub(crate) blocks: Vec<crate::frontend::blocks::Block> }
impl Pipeline<Loaded> {
    pub fn preprocess(self, resolver: &impl crate::IncludeResolver)->Result<Pipeline<Expanded>,Diagnostic> {
        let blocks=crate::frontend::preprocess::expand(self.state.documents,resolver,&self.options)?;
        Ok(Pipeline {state: Expanded{blocks},options:self.options})
    }
}
impl Pipeline<Expanded> { pub fn blocks(&self)->&[crate::frontend::blocks::Block] {&self.state.blocks} }
