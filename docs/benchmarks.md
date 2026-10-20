# Native rendering measurements

Measured on 2026-10-20 using Rust 1.98.1, release optimization, thin LTO and one codegen unit. Host: Linux x86-64, Intel Core i7-10750H (6 cores / 12 threads), shared interactive machine. Font: bundled Liberation Sans Regular. Values are observations, not guarantees. These initial native measurements are retained below. A later [official Java comparison](java-benchmark-comparison.md) reruns native measurements alongside PlantUML 1.2026.8, with matching source fixtures.

## Warm library rendering

Five warmups precede 30 individually timed, uncached renders per case. Inputs are owned and parsed anew. Outputs are consumed with `black_box`; text/font tables may benefit from ordinary process/CPU caching. Median is sorted sample 16; p95 is sorted sample 29. Source construction is included in end-to-end timing; phase setup is outside each isolated stage timing.

| Input | Source bytes | SVG bytes | Median | p95 |
| --- | ---: | ---: | ---: | ---: |
| sequence-10 | 226 | 3681 | 0.087 ms | 0.095 ms |
| sequence-100 | 1936 | 29645 | 0.792 ms | 0.821 ms |
| sequence-1000 | 19936 | 295406 | 5.837 ms | 6.004 ms |
| cycle-100 | 3978 | 55039 | 1.044 ms | 1.076 ms |

The convenience and staged APIs use the same work. Separate records measure preprocessing, parsing, semantic validation, layout, SVG generation, and the full staged call. The small-diagram target is met for the 10-message case; larger inputs have larger costs. These fixtures are simple and do not represent broad PlantUML feature coverage.

## Cold CLI

Each sample starts a fresh process, reads a file, renders it and writes to a discarded stdout. Thirty samples per case; includes process creation and I/O, excludes compilation. Python process-launch overhead is included.

| Input | Median | p95 |
| --- | ---: | ---: |
| sequence-10 | 1.736 ms | 2.467 ms |
| sequence-100 | 3.850 ms | 4.213 ms |
| sequence-1000 | 17.438 ms | 17.806 ms |

A separate 1,000-parse batch for the actual usage-rs argument declaration took 324.20 µs median per batch (approximately 0.324 µs per parse). It includes argument struct allocations, excludes process startup and renderer work, and is not a clap comparison.

## Measured improvement

Initial source spans rescanned the complete source prefix per line. For 100 versus 1,000 messages, preprocessing grew 61.7× for 10× the lines. The new source stores a shared line-start index and finds line locations by binary search. Unicode column counting is confined to the current line. Before/after raw data are retained; these are separate runs on a variable-frequency shared host, not a controlled statistical trial.

After indexing, measured preprocessing was 43.92 µs for 100 messages and 317.99 µs for 1,000 messages, a 7.24× increase. This fixes the identified quadratic prefix scan; it does not establish a worst-case bound for every parser or layout.

## Reproduction and raw samples

```sh
cargo bench --offline --features cli --bench render > docs/benchmark-data/native.jsonl
cargo build --offline --release --features cli
python3 tools/bench_cli.py target/release/plantuml-rs > docs/benchmark-data/cold-cli.jsonl
```

The `--offline` option works when dependencies are cached; omit it otherwise. Host compiler-cache setup may need `RUSTC_WRAPPER=` in restricted sandboxes.

Raw files: [warm stages](benchmark-data/native.jsonl), [cold CLI](benchmark-data/cold-cli.jsonl), [before indexing](benchmark-data/before-line-index.jsonl). Memory peaks, compile-time comparisons, and an official visual-parity suite were not measured. Fixture-specific Rust/Java latency ratios and reference output-size checks are in the [Java comparison](java-benchmark-comparison.md).
