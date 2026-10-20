use crate::{Diagnostic, SourceDocument};
pub trait SourceReader { fn read(&mut self) -> Result<Vec<SourceDocument>, Diagnostic>; }
pub trait IncludeResolver { fn resolve(&self, from: &SourceDocument, target: &str) -> Result<SourceDocument, Diagnostic>; }
pub trait TextMeasurer { fn measure(&self,text:&str,style:&crate::TextStyle)->Result<crate::TextMetrics,Diagnostic>; }
