use super::args::Args;
use crate::adapters::{
    filesystem::{self, FileResolver},
    svg::SvgGenerator,
};
use crate::{
    Artifact, BundledFont, Compiler, Diagnostic, DiagnosticCode, LayoutBackend, Options,
    write_artifact,
};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::{Path, PathBuf},
};
fn io(e: std::io::Error) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::Io, e.to_string())
}
pub fn run(args: &Args) -> Result<(), Diagnostic> {
    if args.output.is_some() && args.output_dir.is_some() {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "--output and --output-dir conflict",
        ));
    }
    let options = Options {
        layout: match args.layout.as_str() {
            "dot" => LayoutBackend::GraphvizDot,
            "orthogonal" => LayoutBackend::Orthogonal,
            _ => LayoutBackend::Orthogonal,
        },
        ..Options::default()
    };
    let limit = options.limits.source_bytes;
    let resolver = FileResolver::new(&args.include_root, limit)?;
    let compiler = Compiler::new(options);
    let paths = if args.inputs.is_empty() {
        vec![PathBuf::from("-")]
    } else {
        args.inputs.clone()
    };
    let mut pending: Vec<(OsString, Artifact)> = Vec::new();
    let mut used_stdin = false;
    for path in &paths {
        let (document, stem) = if path == Path::new("-") {
            if used_stdin {
                return Err(Diagnostic::new(
                    DiagnosticCode::Syntax,
                    "stdin may be used only once",
                ));
            }
            used_stdin = true;
            (
                filesystem::read_utf8(std::io::stdin().lock(), "stdin", limit)?,
                OsString::from("stdin"),
            )
        } else {
            let canonical = std::fs::canonicalize(path).map_err(io)?;
            (
                filesystem::read_source(&canonical, limit)?,
                path.file_stem().unwrap_or(path.as_os_str()).to_owned(),
            )
        };
        for artifact in compiler.compile(vec![document], &resolver, &BundledFont, &SvgGenerator)? {
            pending.push((stem.clone(), artifact));
        }
    }
    let mut protected_paths = paths.clone();
    protected_paths.extend(resolver.resolved_paths());
    if args.output_dir.is_none() && pending.len() != 1 {
        return Err(Diagnostic::new(
            DiagnosticCode::Syntax,
            "multiple diagrams require --output-dir",
        ));
    }
    if let Some(directory) = &args.output_dir {
        let mut destinations = Vec::new();
        let mut unique = BTreeSet::new();
        for (stem, artifact) in &pending {
            let mut filename = stem.clone();
            filename.push(format!("-{}.svg", artifact.diagram_index));
            let destination = directory.join(filename);
            if !unique.insert(destination.clone()) {
                return Err(Diagnostic::new(
                    DiagnosticCode::Io,
                    "duplicate output destinations",
                ));
            }
            destinations.push(destination);
        }
        for destination in &destinations {
            if filesystem::aliases_input(destination, &protected_paths) {
                return Err(Diagnostic::new(
                    DiagnosticCode::Io,
                    "output aliases an input file",
                ));
            }
        }
        std::fs::create_dir_all(directory).map_err(io)?;
        for (destination, (_, artifact)) in destinations.iter().zip(&pending) {
            filesystem::atomic_write(destination, &artifact.bytes)?;
        }
    } else if let Some(path) = &args.output {
        if filesystem::aliases_input(path, &protected_paths) {
            return Err(Diagnostic::new(
                DiagnosticCode::Io,
                "output aliases an input file",
            ));
        }
        filesystem::atomic_write(path, &pending[0].1.bytes)?;
    } else {
        write_artifact(&pending[0].1, &mut std::io::stdout().lock()).map_err(io)?;
    }
    Ok(())
}
