# Native rendering measurements

Measured on 2026-10-20 using Rust 1.98.1, release optimization, thin LTO and one codegen unit. Host: Linux x86-64, Intel Core i7-10750H (6 cores / 12 threads), shared interactive machine. Font: bundled Liberation Sans Regular. Values are observations, not guarantees. No upstream PlantUML comparison was run.

## Warm library rendering

Five warmups precede 30 individually timed, uncached renders per case. Inputs are owned and parsed anew. Outputs are consumed with `black_box`; text/font tables may benefit from ordinary process/CPU caching. Median is sorted sample 16; p95 is sorted sample 29. Source construction is included in end-to-end timing; phase setup is outside each isolated stage timing.

| Input | Source bytes | SVG bytes | Median | p95 |
| --- | ---: | ---: | ---: | ---: |
| sequence-10 | 226 | 3681 | 0.104 ms | 0.116 ms |
| sequence-100 | 1936 | 29645 | 1.022 ms | 1.385 ms |
| sequence-1000 | 19936 | 295406 | 5.847 ms | 6.005 ms |
| cycle-100 | 3978 | 55039 | 0.984 ms | 1.034 ms |

The convenience and staged APIs use the same work. Separate records measure preprocessing, parsing, semantic validation, layout, SVG generation, and the full staged call. The small-diagram target is met for the 10-message case; larger inputs have larger costs. These fixtures are simple and do not represent broad PlantUML feature coverage.

## Cold CLI

Each sample starts a fresh process, reads a file, renders it and writes to a discarded stdout. Thirty samples per case; includes process creation and I/O, excludes compilation. Python process-launch overhead is included.

| Input | Median | p95 |
| --- | ---: | ---: |
| sequence-10 | 2.439 ms | 2.898 ms |
| sequence-100 | 4.010 ms | 4.543 ms |
| sequence-1000 | 17.687 ms | 18.947 ms |

A separate 1,000-parse batch for the actual usage-rs argument declaration took 289.67 µs median per batch (approximately 0.290 µs per parse). It includes argument struct allocations, excludes process startup and renderer work, and is not a clap comparison.

## Measured improvement

Initial source spans rescanned the complete source prefix per line. For 100 versus 1,000 messages, preprocessing grew 61.7× for 10× the lines. The new source stores a shared line-start index and finds line locations by binary search. Unicode column counting is confined to the current line. Before/after raw data are retained; these are separate runs on a variable-frequency shared host, not a controlled statistical trial.

After indexing, measured preprocessing was 51.12 µs for 100 messages and 285.39 µs for 1,000 messages, a 5.58× increase. This fixes the identified quadratic prefix scan; it does not establish a worst-case bound for every parser or layout.

## Reproduction and raw samples

```sh
cargo bench --offline --features cli --bench render > docs/benchmark-data/native.jsonl
cargo build --offline --release --features cli
python3 tools/bench_cli.py target/release/plantuml-rs > docs/benchmark-data/cold-cli.jsonl
```

The `--offline` option works when dependencies are cached; omit it otherwise. Host compiler-cache setup may need `RUSTC_WRAPPER=` in restricted sandboxes.

Raw files: [warm stages](benchmark-data/native.jsonl), [cold CLI](benchmark-data/cold-cli.jsonl), [before indexing](benchmark-data/before-line-index.jsonl). Memory peaks, compile-time comparisons, official reference images and upstream speedup ratios were not measured.
