//! Opt-in filesystem adapters. No implicit include roots or environment lookup.
use crate::{Diagnostic, DiagnosticCode, IncludeResolver, SourceDocument};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
fn io(error: std::io::Error) -> Diagnostic {
    Diagnostic::new(DiagnosticCode::Io, error.to_string())
}
pub fn read_source(path: &Path, limit: usize) -> Result<SourceDocument, Diagnostic> {
    let file = fs::File::open(path).map_err(io)?;
    read_utf8(file, &path.to_string_lossy(), limit)
}
pub fn read_utf8(
    reader: impl Read,
    name: &str,
    limit: usize,
) -> Result<SourceDocument, Diagnostic> {
    let mut bytes = Vec::new();
    reader
        .take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() > limit {
        return Err(Diagnostic::new(
            DiagnosticCode::ResourceLimit,
            "source byte limit exceeded",
        ));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| Diagnostic::new(DiagnosticCode::Syntax, "input must be UTF-8"))?;
    Ok(SourceDocument::new(name, text))
}
pub struct FileResolver {
    roots: Vec<PathBuf>,
    resolved: RefCell<BTreeSet<PathBuf>>,
    limit: usize,
}
impl FileResolver {
    pub fn new(roots: &[PathBuf], limit: usize) -> Result<Self, Diagnostic> {
        Ok(Self {
            roots: roots
                .iter()
                .map(fs::canonicalize)
                .collect::<Result<_, _>>()
                .map_err(io)?,
            limit,
            resolved: RefCell::new(BTreeSet::new()),
        })
    }
}
impl FileResolver {
    /// Canonical files read during expansion, for source/output collision protection.
    pub fn resolved_paths(&self) -> Vec<PathBuf> {
        self.resolved.borrow().iter().cloned().collect()
    }
}
impl IncludeResolver for FileResolver {
    fn resolve(&self, from: &SourceDocument, target: &str) -> Result<SourceDocument, Diagnostic> {
        if target.starts_with("http:") || target.starts_with("https:") || target.starts_with('<') {
            return Err(Diagnostic::new(
                DiagnosticCode::IncludeDenied,
                "remote/standard-library includes are not implemented",
            ));
        }
        let relative = Path::new(target);
        let mut candidates = Vec::new();
        if let Some(parent) = Path::new(&from.name).parent() {
            candidates.push(parent.join(relative));
        }
        candidates.extend(self.roots.iter().map(|root| root.join(relative)));
        for candidate in candidates {
            if let Ok(path) = fs::canonicalize(candidate)
                && self.roots.iter().any(|root| path.starts_with(root))
            {
                self.resolved.borrow_mut().insert(path.clone());
                return read_source(&path, self.limit);
            }
        }
        Err(Diagnostic::new(
            DiagnosticCode::IncludeDenied,
            format!("include not found within explicit roots: {target}"),
        ))
    }
}
/// Compare canonical paths and, on Unix, hard-link identities before output delivery.
pub fn aliases_input(destination: &Path, inputs: &[PathBuf]) -> bool {
    inputs.iter().any(|input| {
        if let (Ok(a), Ok(b)) = (fs::canonicalize(destination), fs::canonicalize(input))
            && a == b
        {
            return true;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if let (Ok(a), Ok(b)) = (fs::metadata(destination), fs::metadata(input)) {
                return a.dev() == b.dev() && a.ino() == b.ino();
            }
        }
        false
    })
}
pub fn atomic_write(destination: &Path, bytes: &[u8]) -> Result<(), Diagnostic> {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut last = None;
    for _ in 0..16 {
        let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let temporary = parent.join(format!(".plantuml-rs-{}-{id}.tmp", std::process::id()));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(mut file) => {
                let result = (|| {
                    file.write_all(bytes)?;
                    file.sync_all()?;
                    drop(file);
                    fs::rename(&temporary, destination)
                })();
                if result.is_err() {
                    let _ = fs::remove_file(&temporary);
                }
                return result.map_err(io);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(io(e)),
        }
    }
    Err(io(last.expect("all retries collided")))
}
