#[cfg(not(feature = "dot-engine"))]
use crate::LayoutBackend;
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
        options.presentation.validate()?;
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
        #[cfg(not(feature = "dot-engine"))]
        if options.layout == LayoutBackend::GraphvizDot {
            return Err(Diagnostic::new(
                DiagnosticCode::UnsupportedFeature,
                "dot-engine layout backend is not compiled in; rebuild with --features dot-engine",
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
            let (block, presentation) =
                crate::frontend::presentation::extract(block, &self.options.presentation)?;
            let mut d = crate::frontend::dispatch::parse(
                block,
                self.options.limits.elements.saturating_sub(count),
            )?;
            d.presentation = presentation;
            crate::frontend::presentation::decode_labels(&mut d);
            count = count.saturating_add(d.model.element_count());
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
            crate::frontend::dispatch::validate(&d.model)?;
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
            let text = crate::layout::text::TextLayout::new(measurer, &d.presentation);
            let mut scene = match d.model {
                crate::Diagram::Sequence(s) => crate::layout::sequence::layout(
                    &s,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                )?,
                crate::Diagram::Class(c) => crate::layout::graph::layout(
                    &c,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                    self.options.layout,
                )?,
                crate::Diagram::Activity(a) => crate::layout::activity::layout(
                    &a,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                )?,
                crate::Diagram::MindMap(t) => crate::layout::tree::layout(
                    &t,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                )?,
                crate::Diagram::State(s) => crate::layout::state::layout(
                    &s,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                    self.options.layout,
                )?,
                crate::Diagram::UseCase(u) => crate::layout::usecase::layout(
                    &u,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                    self.options.layout,
                )?,
                crate::Diagram::Object(o) => crate::layout::object::layout(
                    &o,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                    self.options.layout,
                )?,
                crate::Diagram::Component(c) => crate::layout::component::layout(
                    &c,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                    self.options.layout,
                )?,
                crate::Diagram::C4(c) => crate::layout::c4::layout(
                    &c,
                    d.title.as_deref(),
                    &text,
                    &self.options.limits,
                    self.options.layout,
                )?,
            };
            scene.centre_titles();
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
