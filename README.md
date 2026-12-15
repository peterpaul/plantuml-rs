# plantuml-rs

An entirely native Rust PlantUML-to-SVG compiler, built for embedding and low rendering latency. The renderer uses no JVM, Graphviz process, browser, or network renderer. Optional development benchmarks can invoke the official Java implementation.

**Status: an initial working milestone, not a complete PlantUML replacement.** Sequence, class/interface, mind-map, activity, flat state, flat component, object, flat use-case and C4 context/container/component subsets render today ([C4 details](docs/c4.md)). Other diagram families and much of the full language remain unimplemented. Unsupported statements return diagnostics. See [compatibility and closure analysis](docs/compatibility.md) before choosing this for existing diagrams.

## CLI

```sh
cargo run --release --features cli -- examples/diagrams/mindmap.puml -o mindmap.svg
cargo run --release --features cli -- examples/diagrams/activity.puml -o activity.svg
cargo run --release --features cli -- examples/diagrams/sequence.puml -o sequence.svg
cargo run --release --features cli -- examples/diagrams/classes.puml -o classes.svg
cargo run --release --features cli -- examples/diagrams/state.puml -o state.svg
cargo run --release --features cli -- examples/diagrams/components.puml -o components.svg
cargo run --release --features cli -- examples/diagrams/objects.puml -o objects.svg
cargo run --release --features cli -- examples/diagrams/usecases.puml -o usecases.svg
cargo run --release --features cli -- examples/diagrams/c4-container.puml -o c4-container.svg
printf '@startuml\nAlice -> Bob: hello\n@enduml\n' | cargo run --release --features cli
cargo run --release --features cli -- input.puml --output-dir diagrams
cargo run --release --features cli -- input.puml --include-root ./includes --diagnostics json
```

Multiple diagrams require `--output-dir`. Output names are `<input-stem>-<index>.svg`; source-provided diagram names cannot redirect output paths. Input files, including resolved includes, are protected against ordinary path, symlink, and hard-link collisions. Output files are replaced atomically, but a filesystem failure partway through a batch does not roll back earlier completed files. Run `--help` for arguments. Includes require explicit roots.

## Embed

CLI dependencies are disabled by default. An embedding project can declare:

```toml
[dependencies]
plantuml-rs = { path = "../plantuml-rs", default-features = false }
```

```rust
use plantuml_rs::{Options, render_svg};
let diagrams = render_svg("@startuml\nAlice -> Bob: hello\n@enduml", &Options::default())?;
let svg: &[u8] = &diagrams[0].bytes;
# Ok::<(), plantuml_rs::Diagnostic>(())
```

Advanced consumers use `Compiler::compile` with `IncludeResolver`, `TextMeasurer`, and `Generator` implementations, or use the typed pipeline directly:

```rust
use plantuml_rs::*;
use plantuml_rs::adapters::{memory::DenyIncludes, svg::SvgGenerator};
let artifacts = Pipeline::new(
    vec![SourceDocument::new("memory", "@startuml\nAlice -> Bob: hello\n@enduml")],
    Options::default(),
)?
.preprocess(&DenyIncludes)?
.parse()?
.validate()?
.layout(&BundledFont)?
.generate(&SvgGenerator)?;
# Ok::<(), Diagnostic>(())
```

Transitions consume their previous state. Invalid stage ordering does not compile. Read-only models and scenes support inspection and custom output adapters. `SourceReader` adapters return owned documents; `write_artifact` delivers artifacts to any `std::io::Write` sink. The core does not read arguments or environment variables, print, or exit.

The application defines ports, domain types carry diagram meaning, and outer adapters implement I/O and SVG. Only the optional CLI accesses files and process streams. No dependency injection framework or async runtime is required.

See [current additions, exact scope and examples](docs/family-expansion.md) for mind maps, activity control flow, common presentation, numbering, notes and class cardinalities. [Graph families](docs/graph-families.md) covers node-avoiding class routing, flat states, components, reference checks and measurements. [Structural expansion](docs/structural-expansion.md) covers cyclic ranks, lane reuse, objects and use cases.

## Verify and measure

```sh
cargo test --all-features
cargo test --no-default-features
cargo clippy --all-targets --all-features -- -D warnings
cargo check --manifest-path tests/consumer/Cargo.toml
cargo bench --features cli --bench render
cargo build --release --features cli
python3 tools/bench_cli.py target/release/plantuml-rs
```

[Benchmark results and limitations](docs/benchmarks.md) include raw samples, cold process timing, stage timing, and a measured scaling fix. An [official Java comparison](docs/java-benchmark-comparison.md) covers the same sequence and cyclic-class fixtures; [graph-family results](docs/graph-families.md#performance) refresh it at a later revision and add state/component cases.

[Design](docs/superpowers/specs/2026-10-20-native-plantuml-design.md) and [first milestone plan](docs/superpowers/plans/2026-10-20-native-plantuml-foundation.md) explain the target architecture and remaining scope. [Dependency notes](docs/dependencies.md) cover CLI selection and font licensing.

MIT-licensed original project code. The bundled Liberation Sans Regular, Bold and Italic fonts (`assets/fonts/`) are licensed under the SIL Open Font License 1.1, see `assets/fonts/LICENSE`; they stay under that license, are embedded unmodified in library builds and binaries, and the crate license is therefore `MIT AND OFL-1.1`. Ondine inspired the ahead-of-time Rust-to-SVG approach; no Ondine or PlantUML implementation code was copied.
