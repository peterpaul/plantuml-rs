use std::path::PathBuf;
use usage_rs::Cli;
/// Compile supported PlantUML syntax to SVG entirely in native Rust.
#[derive(Cli, Debug)]
#[usage(bin = "plantuml-rs", version = "0.1.0", unknown_flags = "error")]
pub struct Args {
    /// Write one diagram to this file.
    #[usage(short = 'o', long)]
    pub output: Option<PathBuf>,
    /// Write all diagrams into this directory.
    #[usage(long)]
    pub output_dir: Option<PathBuf>,
    /// Diagnostic format.
    #[usage(long, default = "text", choices("text", "json"))]
    pub diagnostics: String,
    /// Layout backend for graph families.
    #[usage(long, default = "orthogonal", choices("orthogonal", "dot"))]
    pub layout: String,
    /// Allow local includes under this directory (repeatable).
    #[usage(long)]
    pub include_root: Vec<PathBuf>,
    /// Input files; use - or omit for standard input.
    pub inputs: Vec<PathBuf>,
}
