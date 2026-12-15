# Dependency decisions

## Library

`ttf-parser` 0.25.1 reads metrics from the bundled Liberation Sans Regular, Bold and Italic faces. It runs in Rust and introduces no process or foreign rendering dependency. The font file and its license are stored in `assets/fonts/`. Measurement currently sums glyph advances; it does not perform kerning, ligature substitution, bidirectional shaping, or font fallback. SVG viewers may substitute another font, so measured and displayed bounds can differ on machines without Liberation Sans. These are compatibility gaps, not font-parity claims.

The default production dependency graph contains only `ttf-parser`. `roxmltree` is a development dependency used to validate SVG. A separate temporary development project used `resvg` 0.45.1 with text support and the bundled font for visual inspection. It is not linked into this library or executable, and PNG is not a supported public export format.

## Bundled fonts

`assets/fonts/` holds three Liberation Sans 2.1.5 faces. `BundledFont` parses each face once and measures with the face matching the requested `TextStyle` weight and style. Bold Italic is not bundled; requesting it returns an `InvalidMetrics` diagnostic.

| File | SHA-256 | Bytes | Source |
| --- | --- | ---: | --- |
| `LiberationSans-Regular.ttf` | `baccc64becc3eb7d104b7c84d99f5314a0a1f896e2b3ea6c2f22fc08d2003bee` | 410,820 | distribution build of 2.1.5 |
| `LiberationSans-Bold.ttf` | `788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173` | 414,456 | release archive |
| `LiberationSans-Italic.ttf` | `e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0` | 415,816 | release archive |
| `LICENSE` | `93fed46019c38bbe566b479d22148e2e8a1e85ada614accb0211c37b2c61c19b` | 4,414 | identical in the release archive |

Bold and Italic were copied unmodified from the official release `liberation-fonts-ttf-2.1.5.tar.gz` of [liberationfonts/liberation-fonts](https://github.com/liberationfonts/liberation-fonts), archive SHA-256 `7191c669bf38899f73a2094ed00f7b800553364f90e2637010a69c0e268f25d0`. The archive hash and both file hashes were verified before copying; the files entered the repository in commit `91914c7` (2026-10-21). The archive itself is not stored in the repository. The Regular file predates them: it is a distribution build of the same 2.1.5 font version, not byte-identical to the release file, but with identical `hmtx` and `hhea` tables (its `cmap` and `head` tables differ), so it was kept to avoid churning hashes and measurements. `tests/fonts.rs` checks all four hashes.

The fonts are licensed under the SIL Open Font License 1.1 (copyright Google for Arimo and Red Hat, Reserved Font Name "Liberation"). They are not relicensed as MIT; the crate declares `license = "MIT AND OFL-1.1"`. Under OFL 1.1 this project:

- may bundle, embed and redistribute the fonts with the software, including the published crate, source archives and compiled binaries, whether or not the software is sold;
- must keep the copyright notice and license with every copy: `assets/fonts/LICENSE` ships in the repository and crate, and the embedded TTFs carry the copyright and license in their name tables, which OFL condition 2 accepts for binaries; binary release archives should still include `assets/fonts/LICENSE` and the README notice;
- must not sell the fonts by themselves.

**Do not modify the font files.** Subsetting, re-hinting, merging or otherwise changing them creates a Modified Version that may not use the reserved name "Liberation". Replace a face only with another unmodified upstream release file, and update the hashes here and in `tests/fonts.rs`. SVG output references the font family by name and does not embed it; OFL places no requirements on rendered documents. Bold and Italic add about 830 KB of embedded data to library builds and binaries, next to the 410 KB Regular face.

## CLI

The optional `cli` feature enables `usage-rs` 7.0.0 and `serde_json`. This version and its transitive packages were available locally; the exact resolved graph is in Cargo.lock. `usage-rs` supports the required repeated paths, help/version, choices, and OS-native file paths, including a tested non-UTF-8 Unix filename.

Enabled usage-rs features: `spec`, `help`, `diagnostics`; default features, advanced help, configuration, completions, and response files are disabled. Unknown flags must explicitly use `unknown_flags = "error"`, because the crate defaults to treating them as positional values. A regression test pins the expected exit code.

The upstream [performance methodology](https://usage.jdx.dev/rust/) motivates this choice, but it uses a much larger command tree. Our benchmark measures this project's argument declaration separately from rendering and records cold full CLI timing. Those parser measurements make no clap comparison or independent renderer-speed claim. The separate [Java comparison](java-benchmark-comparison.md) measures complete rendering. Clap was not added as a benchmark dependency. Compilation overhead is not included in parse timings; release builds here compiled usage-rs and its proc macro, so the small runtime comes with build-time work.

The external consumer fixture and `cargo tree --no-default-features` verify parser dependencies are absent from library-only builds. Filesystem adapters currently live behind `cli`; embedders needing local files can enable that feature or provide their own input/include adapters.

## Version and license checks

Project Rust minimum is 1.91 because usage-rs declares that floor; the actual verified toolchain is 1.98.1. The minimum toolchain itself has not been tested. Source and feature declarations were inspected locally. Original project source forbids unsafe code; this does not make a blanket assertion about transitive dependency internals. The lockfile is committed for reproducible development.

## Optional official Java benchmark

`tools/bench_java_compare.py` and `tools/java/PlantUmlBench.java` are development-only comparison harnesses. They require a caller-supplied official PlantUML JAR, a JDK and Graphviz for upstream class layout. Neither Cargo dependencies nor the native renderer changed. The JAR is not redistributed. Its self-reported version and SHA-256 are recorded; an upstream checksum could not be fetched because shell DNS access was unavailable.
