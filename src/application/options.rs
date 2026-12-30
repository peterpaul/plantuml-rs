#[derive(Clone, Debug)]
pub struct Limits {
    pub source_bytes: usize,
    pub source_lines: usize,
    pub include_depth: usize,
    pub elements: usize,
    pub primitives: usize,
    pub dimension: f64,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            source_bytes: 8 * 1024 * 1024,
            source_lines: 200_000,
            include_depth: 64,
            elements: 100_000,
            primitives: 1_000_000,
            dimension: 1_000_000.0,
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Options {
    pub presentation: crate::Presentation,
    pub limits: Limits,
    pub layout: LayoutBackend,
}
/// Layout backend for graph families.
///
/// Added before 1.0; exhaustive matches need an arm. `GraphvizDot` requires the
/// `dot-engine` feature; selecting it without the feature returns an
/// `UnsupportedFeature` diagnostic instead of failing to compile, so embedders
/// can branch on it. Struct literals of `Options` must set `layout` or use
/// `..Options::default()` (the repo's documented pattern).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LayoutBackend {
    /// The measured orthogonal engine in `graph_core`. The default.
    #[default]
    Orthogonal,
    /// The `graphviz-pure` Graphviz engine; requires the `dot-engine` feature.
    GraphvizDot,
}
