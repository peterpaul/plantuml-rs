# Dependency decisions

## Library

`ttf-parser` 0.25.1 reads metrics from bundled Liberation Sans Regular. It runs in Rust and introduces no process or foreign rendering dependency. The font file and its license are stored in `assets/fonts/`. Measurement currently sums glyph advances; it does not perform kerning, ligature substitution, bidirectional shaping, or font fallback. SVG viewers may substitute another font, so measured and displayed bounds can differ on machines without Liberation Sans. These are compatibility gaps, not font-parity claims.

The default production dependency graph contains only `ttf-parser`. `roxmltree` is a development dependency used to validate SVG. A separate temporary development project used `resvg` 0.45.1 with text support and the bundled font for visual inspection. It is not linked into this library or executable, and PNG is not a supported public export format.

## CLI

The optional `cli` feature enables `usage-rs` 7.0.0 and `serde_json`. This version and its transitive packages were available locally; the exact resolved graph is in Cargo.lock. `usage-rs` supports the required repeated paths, help/version, choices, and OS-native file paths, including a tested non-UTF-8 Unix filename.

Enabled usage-rs features: `spec`, `help`, `diagnostics`; default features, advanced help, configuration, completions, and response files are disabled. Unknown flags must explicitly use `unknown_flags = "error"`, because the crate defaults to treating them as positional values. A regression test pins the expected exit code.

The upstream [performance methodology](https://usage.jdx.dev/rust/) motivates this choice, but it uses a much larger command tree. Our benchmark measures this project's argument declaration separately from rendering and records cold full CLI timing. Those parser measurements make no clap comparison or independent renderer-speed claim. The separate [Java comparison](java-benchmark-comparison.md) measures complete rendering. Clap was not added as a benchmark dependency. Compilation overhead is not included in parse timings; release builds here compiled usage-rs and its proc macro, so the small runtime comes with build-time work.

The external consumer fixture and `cargo tree --no-default-features` verify parser dependencies are absent from library-only builds. Filesystem adapters currently live behind `cli`; embedders needing local files can enable that feature or provide their own input/include adapters.

## Version and license checks

Project Rust minimum is 1.91 because usage-rs declares that floor; the actual verified toolchain is 1.98.1. The minimum toolchain itself has not been tested. Source and feature declarations were inspected locally. Original project source forbids unsafe code; this does not make a blanket assertion about transitive dependency internals. The lockfile is committed for reproducible development.

## Optional official Java benchmark

`tools/bench_java_compare.py` and `tools/java/PlantUmlBench.java` are development-only comparison harnesses. They require a caller-supplied official PlantUML JAR, a JDK and Graphviz for upstream class layout. Neither Cargo dependencies nor the native renderer changed. The JAR is not redistributed. Its self-reported version and SHA-256 are recorded; an upstream checksum could not be fetched because shell DNS access was unavailable.
