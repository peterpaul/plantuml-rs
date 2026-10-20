use crate::{Diagnostic, DiagnosticCode, Options, SourceDocument};
/// A compilation in a statically known stage. State payloads are private.
#[derive(Debug)]
pub struct Pipeline<S> {
    pub(crate) state: S,
    pub(crate) options: Options,
}
#[derive(Debug)]
pub struct Loaded {
    pub(crate) documents: Vec<SourceDocument>,
}
impl Pipeline<Loaded> {
    pub fn new(documents: Vec<SourceDocument>, options: Options) -> Result<Self, Diagnostic> {
        let size = documents
            .iter()
            .try_fold(0usize, |n, d| n.checked_add(d.text.len()));
        if size.is_none_or(|n| n > options.limits.source_bytes)
            || !options.limits.dimension.is_finite()
            || options.limits.dimension <= 0.0
        {
            return Err(Diagnostic::new(
                DiagnosticCode::ResourceLimit,
                "source or dimension limit exceeded/invalid",
            ));
        }
        Ok(Self {
            state: Loaded { documents },
            options,
        })
    }
    pub fn documents(&self) -> &[SourceDocument] {
        &self.state.documents
    }
    pub fn options(&self) -> &Options {
        &self.options
    }
}
#[derive(Debug)]
pub struct Expanded {
    pub(crate) blocks: Vec<crate::frontend::blocks::Block>,
}
impl Pipeline<Loaded> {
    pub fn preprocess(
        self,
        resolver: &impl crate::IncludeResolver,
    ) -> Result<Pipeline<Expanded>, Diagnostic> {
        let blocks =
            crate::frontend::preprocess::expand(self.state.documents, resolver, &self.options)?;
        Ok(Pipeline {
            state: Expanded { blocks },
            options: self.options,
        })
    }
}
impl Pipeline<Expanded> {
    pub fn blocks(&self) -> &[crate::frontend::blocks::Block] {
        &self.state.blocks
    }
}
#[derive(Debug)]
pub struct Parsed {
    pub(crate) diagrams: Vec<crate::CompiledDiagram>,
}
#[derive(Debug)]
pub struct Validated {
    pub(crate) diagrams: Vec<crate::CompiledDiagram>,
}
impl Pipeline<Expanded> {
    pub fn parse(self) -> Result<Pipeline<Parsed>, Diagnostic> {
        let mut diagrams = Vec::new();
        let mut count = 0usize;
        for block in self.state.blocks {
            let mut structural = None;
            let mut sequence = None;
            let mut in_class = false;
            for line in &block.lines {
                let text = line.text.trim();
                if in_class {
                    if text == "}" {
                        in_class = false;
                    }
                    continue;
                }
                if text.starts_with("class ") || text.starts_with("interface ") {
                    structural.get_or_insert(line);
                    in_class = text.ends_with('{');
                } else if text.starts_with("participant ") || text.starts_with("actor ") {
                    sequence.get_or_insert(line);
                }
            }
            let d = if structural.is_some() {
                if let Some(line) = sequence {
                    return Err(line.error(
                        DiagnosticCode::AmbiguousFamily,
                        "mixed sequence and class declarations",
                    ));
                }
                crate::frontend::classes::parse(
                    block,
                    self.options.limits.elements.saturating_sub(count),
                )?
            } else {
                crate::frontend::sequence::parse(
                    block,
                    self.options.limits.elements.saturating_sub(count),
                )?
            };
            count = count.saturating_add(match &d.model {
                crate::Diagram::Sequence(s) => s.participants.len() + s.events.len(),
                crate::Diagram::Class(c) => {
                    c.nodes.len()
                        + c.relations.len()
                        + c.nodes.iter().map(|n| n.members.len()).sum::<usize>()
                }
            });
            if count > self.options.limits.elements {
                return Err(Diagnostic::new(
                    DiagnosticCode::ResourceLimit,
                    "model element limit exceeded",
                ));
            }
            diagrams.push(d);
        }
        Ok(Pipeline {
            state: Parsed { diagrams },
            options: self.options,
        })
    }
}
impl Pipeline<Parsed> {
    pub fn diagrams(&self) -> &[crate::CompiledDiagram] {
        &self.state.diagrams
    }
    pub fn validate(self) -> Result<Pipeline<Validated>, Diagnostic> {
        for d in &self.state.diagrams {
            if let crate::Diagram::Sequence(s) = &d.model {
                crate::frontend::sequence::validate(s)?;
            }
        }
        Ok(Pipeline {
            state: Validated {
                diagrams: self.state.diagrams,
            },
            options: self.options,
        })
    }
}
impl Pipeline<Validated> {
    pub fn diagrams(&self) -> &[crate::CompiledDiagram] {
        &self.state.diagrams
    }
}
#[derive(Debug)]
pub struct LaidOut {
    pub(crate) scenes: Vec<crate::Scene>,
    pub(crate) names: Vec<Option<String>>,
}
impl Pipeline<Validated> {
    pub fn layout(
        self,
        measurer: &impl crate::TextMeasurer,
    ) -> Result<Pipeline<LaidOut>, Diagnostic> {
        let mut scenes = Vec::new();
        let mut names = Vec::new();
        for d in self.state.diagrams {
            let scene = match d.model {
                crate::Diagram::Sequence(s) => crate::layout::sequence::layout(
                    &s,
                    d.title.as_deref(),
                    measurer,
                    &self.options.limits,
                )?,
                crate::Diagram::Class(c) => crate::layout::graph::layout(
                    &c,
                    d.title.as_deref(),
                    measurer,
                    &self.options.limits,
                )?,
            };
            scenes.push(scene);
            names.push(d.name);
        }
        Ok(Pipeline {
            state: LaidOut { scenes, names },
            options: self.options,
        })
    }
}
impl Pipeline<LaidOut> {
    pub fn scenes(&self) -> &[crate::Scene] {
        &self.state.scenes
    }
    pub fn suggested_names(&self) -> &[Option<String>] {
        &self.state.names
    }
}
impl Pipeline<LaidOut> {
    pub fn generate(
        self,
        generator: &impl crate::Generator,
    ) -> Result<Vec<crate::Artifact>, Diagnostic> {
        self.state
            .scenes
            .into_iter()
            .zip(self.state.names)
            .enumerate()
            .map(|(index, (scene, name))| {
                let mut artifact = generator.generate(&scene, index)?;
                artifact.diagram_index = index;
                artifact.suggested_name = name;
                Ok(artifact)
            })
            .collect()
    }
}
