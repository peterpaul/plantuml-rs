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
#[derive(Debug)]
pub struct Parsed { pub(crate) diagrams: Vec<crate::CompiledDiagram> }
#[derive(Debug)]
pub struct Validated { pub(crate) diagrams: Vec<crate::CompiledDiagram> }
impl Pipeline<Expanded> {
 pub fn parse(self)->Result<Pipeline<Parsed>,Diagnostic>{
  let mut diagrams=Vec::new();let mut count=0usize;
  for block in self.state.blocks{
   let structural=block.lines.iter().find(|l|l.text.trim().starts_with("class ")||l.text.trim().starts_with("interface "));
   if let Some(line)=structural{
    let mixed=block.lines.iter().any(|l|l.text.trim().starts_with("participant ")||l.text.trim().starts_with("actor "));
    return Err(Diagnostic::new(if mixed{DiagnosticCode::AmbiguousFamily}else{DiagnosticCode::UnsupportedFeature},"structural declarations require the class parser").at(line.span.clone()));
   }
   let d=crate::frontend::sequence::parse(block)?;
   let crate::Diagram::Sequence(s)=&d.model;count=count.saturating_add(s.participants.len()+s.events.len());
   if count>self.options.limits.elements{return Err(Diagnostic::new(DiagnosticCode::ResourceLimit,"model element limit exceeded"));}
   diagrams.push(d);
  }
  Ok(Pipeline{state:Parsed{diagrams},options:self.options})
 }
}
impl Pipeline<Parsed>{
 pub fn diagrams(&self)->&[crate::CompiledDiagram]{&self.state.diagrams}
 pub fn validate(self)->Result<Pipeline<Validated>,Diagnostic>{
  for d in &self.state.diagrams{let crate::Diagram::Sequence(s)=&d.model;crate::frontend::sequence::validate(s)?;}
  Ok(Pipeline{state:Validated{diagrams:self.state.diagrams},options:self.options})
 }
}
impl Pipeline<Validated>{pub fn diagrams(&self)->&[crate::CompiledDiagram]{&self.state.diagrams}}
#[derive(Debug)]
pub struct LaidOut {pub(crate) scenes: Vec<crate::Scene>,pub(crate) names:Vec<Option<String>>}
impl Pipeline<Validated>{
 pub fn layout(self,measurer:&impl crate::TextMeasurer)->Result<Pipeline<LaidOut>,Diagnostic>{
  let mut scenes=Vec::new();let mut names=Vec::new();
  for d in self.state.diagrams{let crate::Diagram::Sequence(s)=d.model;scenes.push(crate::layout::sequence::layout(&s,d.title.as_deref(),measurer,&self.options.limits)?);names.push(d.name);}
  Ok(Pipeline{state:LaidOut{scenes,names},options:self.options})
 }
}
impl Pipeline<LaidOut>{pub fn scenes(&self)->&[crate::Scene]{&self.state.scenes} pub fn suggested_names(&self)->&[Option<String>]{&self.state.names}}
