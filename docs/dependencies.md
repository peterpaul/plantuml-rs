# Dependency decisions

## Library

`ttf-parser` 0.25.1 reads metrics from the bundled Liberation Sans Regular, Bold and Italic faces. It runs in Rust and introduces no process or foreign rendering dependency. The font file and its license are stored in `assets/fonts/`. Measurement currently sums glyph advances; it does not perform kerning, ligature substitution, bidirectional shaping, or font fallback. SVG viewers may substitute another font, so measured and displayed bounds can differ on machines without Liberation Sans. These are compatibility gaps, not font-parity claims.

The default production dependency graph contains only `ttf-parser`. `roxmltree` is a development dependency used to validate SVG. A separate temporary development project used `resvg` 0.45.1 with text support and the bundled font for visual inspection. It is not linked into this library or executable, and PNG is not a supported public export format.

## Optional dot-engine backend

The opt-in `dot-engine` feature (`default = []`; `cli` is unchanged) enables a second layout backend for graph families, selected with `Options::layout = LayoutBackend::GraphvizDot` or the CLI `--layout dot` flag. Selecting it without the feature returns a `DiagnosticCode::UnsupportedFeature` diagnostic from `Pipeline::new` instead of failing to compile. Enabling the feature adds `graphviz-pure` and `serde_json` (the latter for JSON geometry extraction); the default library build links neither.

| Dependency | Pin | License | Notes |
| --- | --- | --- | --- |
| `graphviz-pure` | `=1.2.0` (exact, in `Cargo.toml`; the `Cargo.lock` resolves the `graphviz-pure-core`, `-geom`, `-layout`, `-parser` and `-render` implementation crates at 1.2.0 as well) | EPL-2.0 | Pure-Rust Graphviz engine; no Graphviz process, JVM or bundled fonts. |

`graphviz-pure` is licensed under the Eclipse Public License 2.0. EPL-2.0 is weak, file-level copyleft: linking it does not relicense this project's MIT code, and using or distributing the unmodified library imposes no source-disclosure duty. The obligation attaches to modified covered files: if a covered file is modified and the result is distributed, the modified source must be made available under EPL-2.0 (source disclosure on distribution). The feature is optional precisely because the dependency's license and weight differ from the default graph; embedders who do not enable it do not link it. The crate's declared `license = "MIT AND OFL-1.1"` is unchanged by the feature.

`graphviz-pure` declares no `rust-version` in its manifest, so its true MSRV is unknown: the only toolchain it has been exercised with in this project is 1.100.1, and the 1.91 project floor (set by `usage-rs`) is not evidence for it.

The dot-engine class layout measures text with a generated font-metrics table, `src/layout/font_metrics.rs`, produced deterministically by `tools/gen_font_metrics.py` from the bundled Liberation Sans 2.1.5 faces (`hmtx` advances and `hhea` vertical metrics, upem 2048; BMP codepoints only). The table is derived data, not a font file and not an OFL Modified Version; the reserved font name "Liberation" is unchanged. A derivation note records this at the end of `assets/fonts/LICENSE`, and `tests/fonts.rs` pins that file's SHA-256 so the note cannot be lost silently. The table was cross-checked against the pinned reference bounder with a maximum delta of 0.0 units over its probe set (see [dot-engine evidence](../tests/reference/dot-engine/EVIDENCE.md#font-metrics-cross-check-task-4-table-vs-the-reference-bounder)).

Reference pin for dot-engine parity work: PlantUML **1.2026.10** (commit `a00edda`), `plantuml.jar` SHA-256 `e9bc9e6b2eb715e8c0c929f3dcb5fc1923be13f37599b09c293c66d354e88686`, driven with JDK 21 (openjdk 21.0.13.1) and Graphviz `dot` 16.1.2 (`/opt/homebrew/bin/dot`, SHA-256 `ec1c4d4a212fad1880bcfeef5ab0f7516cce4149d57038559e0935f75348a6ed`), with the jar's embedded-font bounder forced through a development driver. This is the pin recorded in [EVIDENCE.md](../tests/reference/dot-engine/EVIDENCE.md). Note that `docs/comparison-analysis.md` records a different historical jar hash, `142e5069…c2739d4` (PlantUML 1.2026.10 / `a00edda`, OpenJDK 27.0.1.1, at source revision `6014d26`); that hash does not match the official release asset and must not be used as a reference pin.

## Bundled fonts

`assets/fonts/` holds three Liberation Sans 2.1.5 faces. `BundledFont` parses each face once and measures with the face matching the requested `TextStyle` weight and style. Bold Italic is not bundled; requesting it returns an `InvalidMetrics` diagnostic.

| File | SHA-256 | Bytes | Source |
| --- | --- | ---: | --- |
| `LiberationSans-Regular.ttf` | `baccc64becc3eb7d104b7c84d99f5314a0a1f896e2b3ea6c2f22fc08d2003bee` | 410,820 | distribution build of 2.1.5 |
| `LiberationSans-Bold.ttf` | `788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173` | 414,456 | release archive |
| `LiberationSans-Italic.ttf` | `e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0` | 415,816 | release archive |
| `LICENSE` | `400baefefef3fd0e461bf5f0a3404a2831ae141c275447d643feaf74fdcd579a` | 4,680 | release-archive text plus a derivation note (see below) |

Bold and Italic were copied unmodified from the official release `liberation-fonts-ttf-2.1.5.tar.gz` of [liberationfonts/liberation-fonts](https://github.com/liberationfonts/liberation-fonts), archive SHA-256 `7191c669bf38899f73a2094ed00f7b800553364f90e2637010a69c0e268f25d0`. The archive hash and both file hashes were verified before copying; the files entered the repository in commit `91914c7` (2026-10-21). The archive itself is not stored in the repository. The Regular file predates them: it is a distribution build of the same 2.1.5 font version, not byte-identical to the release file, but with identical `hmtx` and `hhea` tables (its `cmap` and `head` tables differ), so it was kept to avoid churning hashes and measurements. `tests/fonts.rs` checks all four hashes.

The fonts are licensed under the SIL Open Font License 1.1 (copyright Google for Arimo and Red Hat, Reserved Font Name "Liberation"). They are not relicensed as MIT; the crate declares `license = "MIT AND OFL-1.1"`. Under OFL 1.1 this project:

- may bundle, embed and redistribute the fonts with the software, including the published crate, source archives and compiled binaries, whether or not the software is sold;
- must keep the copyright notice and license with every copy: `assets/fonts/LICENSE` ships in the repository and crate, and the embedded TTFs carry the copyright and license in their name tables, which OFL condition 2 accepts for binaries; binary release archives should still include `assets/fonts/LICENSE` and the README notice;
- must not sell the fonts by themselves.

**Do not modify the font files.** Subsetting, re-hinting, merging or otherwise changing them creates a Modified Version that may not use the reserved name "Liberation". Replace a face only with another unmodified upstream release file, and update the hashes here and in `tests/fonts.rs`. SVG output references the font family by name and does not embed it; OFL places no requirements on rendered documents. Bold and Italic add about 830 KB of embedded data to library builds and binaries, next to the 410 KB Regular face.

The `LICENSE` file is no longer byte-identical to the release archive: a short derivation note is appended recording that `src/layout/font_metrics.rs` is derived data (advance widths and vertical metrics) generated from these faces, not a Modified Version, with the reserved name unchanged. `tests/fonts.rs` pins the resulting SHA-256 (`400baef…`), so any later edit to `LICENSE` — including removing the note — fails a test until the pins here and in the test are updated together.

## CLI

The optional `cli` feature enables `usage-rs` 7.0.0 and `serde_json`. This version and its transitive packages were available locally; the exact resolved graph is in Cargo.lock. `usage-rs` supports the required repeated paths, help/version, choices, and OS-native file paths, including a tested non-UTF-8 Unix filename.

Enabled usage-rs features: `spec`, `help`, `diagnostics`; default features, advanced help, configuration, completions, and response files are disabled. Unknown flags must explicitly use `unknown_flags = "error"`, because the crate defaults to treating them as positional values. A regression test pins the expected exit code.

The upstream [performance methodology](https://usage.jdx.dev/rust/) motivates this choice, but it uses a much larger command tree. Our benchmark measures this project's argument declaration separately from rendering and records cold full CLI timing. Those parser measurements make no clap comparison or independent renderer-speed claim. The separate [Java comparison](java-benchmark-comparison.md) measures complete rendering. Clap was not added as a benchmark dependency. Compilation overhead is not included in parse timings; release builds here compiled usage-rs and its proc macro, so the small runtime comes with build-time work.

The external consumer fixture and `cargo tree --no-default-features` verify parser dependencies are absent from library-only builds. Filesystem adapters currently live behind `cli`; embedders needing local files can enable that feature or provide their own input/include adapters.

## Version and license checks

Project Rust minimum is 1.91 because usage-rs declares that floor; the actual verified toolchain is 1.98.1. The minimum toolchain itself has not been tested. Source and feature declarations were inspected locally. Original project source forbids unsafe code; this does not make a blanket assertion about transitive dependency internals. The lockfile is committed for reproducible development.

## Optional official Java benchmark

`tools/bench_java_compare.py` and `tools/java/PlantUmlBench.java` are development-only comparison harnesses. They require a caller-supplied official PlantUML JAR, a JDK and Graphviz for upstream class layout. Neither Cargo dependencies nor the native renderer changed. The JAR is not redistributed. Its self-reported version and SHA-256 are recorded; an upstream checksum could not be fetched because shell DNS access was unavailable.
