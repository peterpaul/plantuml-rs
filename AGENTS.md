# Project guidance

## Purpose and scope

Build a fast, embeddable PlantUML renderer entirely in native Rust. Runtime rendering must not invoke Java, Graphviz, a browser, a remote service, or an external rendering fallback.

Read [README.md](README.md) for entry points and [compatibility](docs/compatibility.md) for supported syntax and known gaps. Check implementation and tests before changing syntax or claiming support. Unsupported constructs must produce explicit diagnostics rather than generic graphs, source-code panels, or silently altered meaning. Plain label/member text remains literal where the grammar permits it.

Keep this file focused on durable engineering rules. Feature inventories, release/version details, environment workarounds, plans, and completion records belong in their maintained documentation or task artifacts. A plan's presence does not authorize executing it; follow the active user request.

## Architecture

Keep the library usable independently of the CLI. Preserve clean boundaries and the ownership-based typestate pipeline:

```text
Pipeline::new -> preprocess -> parse -> validate -> layout -> generate
```

Transitions consume their previous state; invalid ordering must remain a compile-time error. Do not combine stages or move validation into output adapters to bypass this contract.

- `src/domain/`: semantic models, source spans, diagnostics, presentation, and scene primitives. Family meaning belongs here, not in SVG drawing code.
- `src/application/`: options, orchestration, typed stages, and adapter ports. Preserve replaceable input/include, measurement, generation, and output boundaries.
- `src/frontend/`: preprocessing, block extraction, family dispatch, and parsers. Family selection must respect quoted text and literal member/note/action scopes.
- `src/layout/`: measured geometry and family layout. Reuse geometry where useful while retaining dedicated semantic models for distinct families.
- `src/adapters/`: concrete input/output implementations. Keep I/O outside domain and layout logic.
- `src/cli/` and `src/bin/`: argument parsing, filesystem/process-stream orchestration, and user-facing diagnostics. Core compilation must not read arguments/environment variables, print, or exit.
- `tests/`: behavior, geometry, adapters, CLI, and embedding checks. `tests/consumer/` is a separate library consumer.

Preserve existing public adapter and typestate signatures unless the task explicitly requires an API change. Document new public fields/enum variants and their impact on exhaustive matches.

## Implementation rules

- Treat [Cargo.toml](Cargo.toml) and the committed lockfile as the source of truth for edition, MSRV, features, and dependency versions. Do not raise the MSRV implicitly through dependencies. Distinguish declared toolchain compatibility from toolchains actually tested.
- Preserve the unsafe-code prohibition and library-only builds without CLI dependencies. Keep CLI dependencies optional and unknown flags explicit errors.
- Prefer existing dependencies and focused modules. Justify dependency changes and preserve reproducible resolution and bundled asset licenses.
- Use the same effective font/style to measure and draw text. Preserve single-pass escape decoding, XML escaping, finite coordinates, and checked scene bounds. Do not claim shaping, font fallback, rich text, or pixel parity that is not implemented.
- Preserve source spans and include context through parsing and diagnostics. Return structured errors for malformed/unsupported input; user input must not cause panics.
- Charge model budgets before inserting elements. Keep cumulative byte/line/element limits, include depth/cycle checks, primitive/dimension limits, and iterative traversal for deep graphs/trees. Do not remove limits to make a fixture pass.
- Preserve deterministic node/edge ordering and byte-identical SVG for repeated identical inputs/options. Avoid output ordering based on hash-map iteration.
- Keep explicit include authorization and root restrictions. Preserve output collision protections, source-independent output paths, atomic file replacement, and writer-error propagation.

## Tests and checks

For behavior changes, first add a meaningful failing regression, then implement the narrow change. Assert semantic meaning and geometry where applicable; label presence alone cannot prove arrow direction, node avoidance, or correct branching. Retain existing regression tests. Documentation-only changes need link/content/whitespace checks, not a gratuitous full build.

Run focused tests during development. Before reporting implementation complete, run the checks relevant to the change; for a family/layout/API slice, use this full gate from the repository root:

```sh
cargo fmt --check
cargo test --all-features
cargo test --no-default-features
CARGO_TARGET_DIR=target/consumer cargo check --manifest-path tests/consumer/Cargo.toml
cargo clippy --all-targets --all-features -- -D warnings
cargo build --release --features cli
git diff --check
```

Use `--offline` when dependencies are cached and network access is unavailable. Adapt commands to maintained build configuration if paths/features change, while retaining equivalent library, CLI, embedding, and lint coverage. Diagnose environment failures separately from product failures; do not change machine-wide settings. Report actual checks and limitations; historical test counts are not current verification.

For visual layout changes, regenerate affected examples and inspect native rasterizations. Keep preview tooling separate from runtime dependencies and supported export formats.

## Performance and official references

Performance work must retain correctness checks. Use the maintained benchmark harnesses and reproduction instructions in [benchmark documentation](docs/benchmarks.md). Check each tool's current arguments instead of copying historical invocations blindly.

Java/JDK and Graphviz are permitted only as development tools for official reference checks and comparisons. Supply the reference implementation explicitly; do not bundle it or make it a native runtime dependency. Verify its actual version and hash, and distinguish the executed reference from the documented language target.

Compare byte-identical inputs, validate outputs before trusting timings, and distinguish warm library from cold CLI measurements. Preserve raw samples and record source revision, dirty state, fixture/binary/reference hashes, tool versions, CPU, font, and methodology. Save new evidence separately; do not overwrite historical results or present old ratios as current. Report missing reference tools precisely and continue authorized native work without a rendering fallback.

## Working style and handoff

Inspect the worktree before editing and preserve unrelated changes. Use `rg` for targeted searches. Follow the active task/spec, make routine reversible decisions autonomously, and avoid unrelated refactoring or feature expansion. No particular agent platform, installed skill package, or delegation setup is required to work on this repository.

Keep changes reviewable. Update compatibility documentation and examples when supported syntax or layout behavior changes. Report what changed, what was verified, and remaining gaps. Never claim complete PlantUML compatibility or infer image equivalence from Java syntax acceptance. Do not push, merge, publish, or release without authorization.
