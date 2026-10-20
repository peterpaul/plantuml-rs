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
}
