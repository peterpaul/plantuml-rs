# Official Java PlantUML comparison

Measured on 2026-10-20 against the same four source fixtures as the native benchmark. The Rust renderer code was unchanged; both native timings and upstream timings were rerun during this comparison. These are latency observations for a small implemented subset, not a general replacement or visual-equivalence claim.

## Reference implementation and environment

- Upstream: local `plantuml-gplv2-1.2026.8.jar`, self-reported **PlantUML 1.2026.8**, commit `149874a`, GPLv2 source distribution.
- JAR SHA-256: `b9cb75509d9048c9832e48b678cef7b4fec3367151c42043f21d1769128886ff`.
- JVM: OpenJDK 27, build 27+35-2325, 64-bit Server VM. Flags: `-Djava.awt.headless=true -Xms128m -Xmx1g`.
- Graphviz: 16.1.0, used by upstream default class layout; its work/process cost is included. Sequence diagrams do not require it.
- Rust: rustc 1.98.1 (48a229cea 2026-09-01); release optimization, thin LTO, one codegen unit.
- Native source commit: `e35672d241c549044e2a4778f15cc9c5185708e9`; binary SHA-256: `65c84a6f72d2e088138cb682e4402dba3fe511a8a4e899e1276089eec648df18`.
- Host: Intel(R) Core(TM) i7-10750H CPU @ 2.60GHz; Linux-7.2.8-9-omarchy-x86_64-with-glibc2.44. Shared interactive machine, CPU frequency and affinity not pinned.
- Native metrics use bundled Liberation Sans Regular. Upstream uses its default logical sans-serif settings; host fontconfig maps SansSerif to Liberation Sans, but styles, sizes and layout differ.

The compatibility target remains v1.2026.9. Only v1.2026.8 was locally available. Downloading v1.2026.9 failed because shell DNS could not resolve GitHub. The local JAR runs the official PlantUML Java classes; its version and digest are recorded, but a release checksum was not independently fetched. The JAR is not vendored or required by the Rust renderer.

## Warm library rendering

The [official Java API](https://plantuml.com/api) is exercised through `SourceStringReader` and `outputImage(..., FileFormat.SVG)`. Every render creates a fresh reader/model and output buffer, materializes SVG bytes, and consumes the result. No rendered reader/model is reused across samples. Java performs 50 warmups per case and then 30 samples in one JVM; Rust uses the existing harness with five warmups and 30 samples, regenerating its owned source/model/output each time. Java gets additional warmup for JIT compilation. JVM/OS/font caches remain enabled; warm results are not cold-start measurements.

Source file loading and Java source compilation are outside these timings. Rust source ownership and Java reader creation are inside them. Garbage collection during measured calls is included; no explicit GC is requested. The custom Java harness is not JMH, and there are no repeated independent JVM forks for the warm run. Case order and the larger implementation affect JIT/cache behavior. Median averages the two central samples; p95 is nearest-rank sample 29 of 30.

| Fixture | Rust median | Java median | Java / Rust | Rust p95 | Java p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| sequence-10 | 0.077 ms | 5.430 ms | 70.6× | 0.087 ms | 7.934 ms |
| sequence-100 | 0.645 ms | 12.242 ms | 19.0× | 0.675 ms | 15.298 ms |
| sequence-1000 | 5.865 ms | 66.410 ms | 11.3× | 6.030 ms | 69.990 ms |
| cycle-100 | 1.007 ms | 55.444 ms | 55.1× | 1.044 ms | 59.038 ms |

These ratios describe exactly these fixtures and implementations. Rust implements far fewer language/layout features. SVG structure, routing, labels, metadata and dimensions differ, so equal source does not imply equal rendering work or quality. The large ratio for small sequences is not a promise for arbitrary PlantUML input.

## Fresh-process CLI rendering

Both engines receive byte-identical UTF-8 source on stdin and produce SVG on stdout, which is discarded during timing. Each sample starts a fresh native process or JVM. There are 30 paired rounds per fixture, alternating engine order on each round. Process creation, pipe I/O, initialization, layout and SVG generation are included; compilation is excluded. This is process-cold, not machine-cold: filesystem/page/font caches are not flushed. Python process-launch overhead is included for both engines. These stdin measurements differ from the older file-input native-only CLI table.

| Fixture | Rust median | Java median | Java / Rust | Rust p95 | Java p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| sequence-10 | 1.216 ms | 747.142 ms | 614.5× | 1.389 ms | 844.858 ms |
| sequence-100 | 1.932 ms | 881.199 ms | 456.1× | 2.066 ms | 909.614 ms |
| sequence-1000 | 8.488 ms | 1268.512 ms | 149.5× | 19.550 ms | 1415.202 ms |
| cycle-100 | 2.504 ms | 1380.826 ms | 551.5× | 2.955 ms | 1452.931 ms |

The cold ratios include substantial JVM startup and initialization. They should not be used as estimates for an already-running Java service; use the warm table for that comparison.

## Input and output checks

The fixture generator matches the original native benchmark: 10/100/1,000 simple sequence messages, plus 100 class nodes connected in a directed cycle. For every case, complete probe SVGs from both CLIs are parsed as XML and checked for every expected message, node and edge label. Warm Java output is checked the same way. A failed command, error diagram, missing label or truncated output prevents a successful report. Input hashes, raw samples and output sizes are recorded. These checks establish basic content preservation, not full diagram semantics, image equivalence or pixel parity.

| Fixture | Source bytes | Rust SVG bytes | Java SVG bytes |
| --- | ---: | ---: | ---: |
| sequence-10 | 226 | 3681 | 5322 |
| sequence-100 | 1936 | 29645 | 38859 |
| sequence-1000 | 19936 | 295406 | 381183 |
| cycle-100 | 3978 | 55039 | 195822 |

Rust stage timings remain available in the native harness, but upstream internals do not map directly to those stages. This comparison measures full rendering only; it does not invent equivalent Java parsing/layout phase numbers. No peak-memory, binary-size, startup-profile or energy comparison was performed.

## Reproduce

Requirements: Rust/Cargo with project dependencies, Python 3, a JDK with `java`/`javac`, Graphviz, fontconfig, and a caller-supplied official PlantUML JAR. The JAR is development-only.

```sh
cargo build --release --features cli
python3 tools/bench_java_compare.py --jar /path/to/plantuml-gplv2-1.2026.8.jar
```

The harness compiles `tools/java/PlantUmlBench.java` in a temporary directory, runs all paired cases, reruns the existing native warm benchmark, validates outputs, and writes `docs/benchmark-data/java-comparison.jsonl`. The native warm rerun uses Cargo offline mode; cache dependencies first. `--samples` adjusts Java warm and paired cold sample counts; the existing Rust warm harness remains fixed at 30 samples. `--java-warmups` defaults to 50. This recorded run uses 30 samples everywhere.

[Raw comparison data](benchmark-data/java-comparison.jsonl) includes the full version output, JVM flags, hashes and sample arrays. [Earlier native measurements](benchmarks.md) are retained separately.

A later run at the graph-families implementation revision, with additional state and component cases, is recorded separately in [graph families](graph-families.md#java-comparison-at-the-implementation-revision). The results above remain tied to their recorded revision.
