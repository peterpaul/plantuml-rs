#!/usr/bin/env python3
"""Compare native Rust and official PlantUML Java SVG rendering on identical sources.

Uses only development tools; Java is never added to the native renderer's runtime.
"""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]


def fixtures():
    """Default generated cases: name -> (source text, expected SVG labels)."""
    result = {}
    for count in (10, 100, 1000):
        result[f"sequence-{count}"] = ("@startuml\nparticipant A\nparticipant B\n"
            + "".join(f"A -> B: message {i}\n" for i in range(count)) + "@enduml\n",
            {f"message {i}" for i in range(count)})
    count = 100
    result["cycle-100"] = ("@startuml\n" + "".join(f"class Node{i}\n" for i in range(count))
        + "".join(f"Node{i} --> Node{(i+1)%count}: edge {i}\n" for i in range(count)) + "@enduml\n",
        {f"Node{i}" for i in range(count)} | {f"edge {i}" for i in range(count)})
    return result


def load_manifest(directory):
    """Committed cases from DIR/manifest.json: name -> (exact source bytes, expected labels).

    Only listed files are read; names must be unique, files must stay inside the directory,
    and every case needs a nonempty expected label list.
    """
    directory = Path(directory).resolve(strict=True)
    manifest = json.loads((directory / "manifest.json").read_text())
    cases = manifest.get("cases") if isinstance(manifest, dict) else None
    if not isinstance(cases, list) or not cases:
        raise ValueError("manifest needs a nonempty cases list")
    result = {}
    for case in cases:
        name, file, labels = case.get("name"), case.get("file"), case.get("expected_labels")
        if not isinstance(name, str) or not name or not isinstance(file, str):
            raise ValueError(f"manifest case needs name and file: {case!r}")
        if name in result:
            raise ValueError(f"duplicate manifest case {name}")
        if not isinstance(labels, list) or not labels or not all(isinstance(l, str) for l in labels):
            raise ValueError(f"{name}: expected_labels must be a nonempty list of strings")
        path = (directory / file).resolve()
        if path.parent != directory and directory not in path.parents:
            raise ValueError(f"{name}: fixture path escapes the fixture directory")
        if not path.is_file():
            raise ValueError(f"{name}: missing fixture file {file}")
        result[name] = (path.read_bytes().decode(), set(labels))
    return result


def validate_svg(data, name, expected):
    root = ET.fromstring(data)
    if root.tag != "{http://www.w3.org/2000/svg}svg":
        raise ValueError(f"{name}: not SVG")
    texts = {"".join(node.itertext()) for node in root.iter("{http://www.w3.org/2000/svg}text")}
    if not expected <= texts:
        raise ValueError(f"{name}: SVG is missing {len(expected - texts)} expected labels")


def summarize(samples):
    return {"samples_ns": samples, "median_ns": statistics.median(samples),
            "p95_ns": sorted(samples)[math.ceil(len(samples) * .95) - 1]}


def command_output(command, **kwargs):
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          timeout=120, **kwargs).stdout.decode().strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, required=True)
    parser.add_argument("--native", type=Path, default=ROOT / "target/release/plantuml-rs")
    parser.add_argument("--output", type=Path, default=ROOT / "docs/benchmark-data/java-comparison.jsonl")
    parser.add_argument("--samples", type=int, default=30, help="Java warm and paired cold samples; existing native warm harness uses 30")
    parser.add_argument("--java-warmups", type=int, default=50)
    parser.add_argument("--java-timeout", type=int, default=900,
                        help="seconds allowed for the whole warm Java library run")
    parser.add_argument("--fixture-dir", type=Path,
                        help="compare the cases listed in PATH/manifest.json instead of the default cases")
    args = parser.parse_args()
    if args.samples < 2 or args.java_warmups < 0:
        parser.error("samples must be >=2 and warmups >=0")
    cases = load_manifest(args.fixture_dir) if args.fixture_dir else fixtures()
    jar = args.jar.resolve(strict=True)
    native = args.native.resolve(strict=True)
    java = ["java", "-Djava.awt.headless=true", "-Xms128m", "-Xmx1g"]
    metadata = {
        "stage": "environment", "platform": platform.platform(),
        "cpu": next((line.split(":", 1)[1].strip() for line in Path("/proc/cpuinfo").read_text().splitlines()
                     if line.startswith("model name")), platform.processor()),
        "java_version": subprocess.run(["java", "-version"], capture_output=True, text=True, check=True).stderr.strip(),
        "plantuml_version": command_output(java + ["-jar", str(jar), "-version"]),
        "jar_sha256": hashlib.sha256(jar.read_bytes()).hexdigest(),
        "jar_filename": jar.name, "java_flags": java[1:],
        "graphviz": subprocess.run(["dot", "-V"], capture_output=True, text=True, check=True).stderr.strip(),
        "rustc": command_output(["rustc", "--version"]),
        "git_head": command_output(["git", "rev-parse", "HEAD"], cwd=ROOT),
        "native_binary_sha256": hashlib.sha256(native.read_bytes()).hexdigest(),
        "fontconfig_sans": command_output(["fc-match", "-f", "%{file}", "SansSerif"]),
        "samples": args.samples, "java_warmups": args.java_warmups,
        "java_warm_timeout_s": args.java_timeout,
        "git_dirty": command_output(["git", "status", "--porcelain"], cwd=ROOT) != "",
        "fixture_source": str(args.fixture_dir) if args.fixture_dir else "generated default cases",
        "cold_method": "alternating engine order, identical stdin bytes, SVG to discarded stdout; fresh process, filesystem/OS caches not flushed",
        "comparison_limits": "different SVGs/layouts/feature sets; Java full implementation 1.2026.8, native subset; not a parity or general speedup claim",
    }
    records = [metadata]
    with tempfile.TemporaryDirectory(prefix="plantuml-java-comparison-") as temp:
        directory = Path(temp)
        paths = []
        for name, (source, _) in cases.items():
            path = directory / f"{name}.puml"
            path.write_bytes(source.encode())
            paths.append(path)
            records.append({"case": name, "stage": "fixture", "input_bytes": len(source.encode()),
                            "input_sha256": hashlib.sha256(source.encode()).hexdigest()})
        subprocess.run(["javac", "-cp", str(jar), "-d", str(directory),
                        str(ROOT / "tools/java/PlantUmlBench.java")], check=True, timeout=120)
        print("Measuring warm Java library renders...", file=sys.stderr, flush=True)
        warm = subprocess.run(java + ["-cp", os.pathsep.join([str(directory), str(jar)]),
            "PlantUmlBench", str(args.java_warmups), str(args.samples), str(directory)]
            + [str(p) for p in paths], capture_output=True, text=True, check=True,
            timeout=args.java_timeout)
        for line in warm.stdout.splitlines():
            row = json.loads(line)
            validate_svg((directory / f"{row['case']}-java.svg").read_bytes(), row["case"],
                         cases[row["case"]][1])
            records.append(row)
        native_command = [str(native)]
        java_command = java + ["-jar", str(jar), "-tsvg", "-pipe", "--stop-on-error", "--no-error-image"]
        for path in paths:
            name, data = path.stem, path.read_bytes()
            commands = {"rust": native_command, "java": java_command}
            # Validate complete outputs before measuring and reject error images/truncation.
            sizes = {}
            for engine, command in commands.items():
                probe = subprocess.run(command, input=data, capture_output=True, check=True, timeout=120)
                validate_svg(probe.stdout, name, cases[name][1])
                sizes[engine] = len(probe.stdout)
            samples = {"rust": [], "java": []}
            for index in range(args.samples):
                order = ("rust", "java") if index % 2 == 0 else ("java", "rust")
                for engine in order:
                    start = time.perf_counter_ns()
                    subprocess.run(commands[engine], input=data, stdout=subprocess.DEVNULL,
                        stderr=subprocess.PIPE, check=True, timeout=120)
                    samples[engine].append(time.perf_counter_ns() - start)
                if (index+1) % 10 == 0:
                    print(f"{name}: {index+1}/{args.samples} cold pairs", file=sys.stderr, flush=True)
            for engine in commands:
                records.append({"case": name, "engine": engine, "stage": "cold-cli",
                                "output_bytes": sizes[engine], **summarize(samples[engine])})
        # Same existing Rust harness, run in this session rather than using historical results.
        print("Rerunning native warm/stage benchmark...", file=sys.stderr, flush=True)
        env = dict(os.environ, RUSTC_WRAPPER="")
        native_warm = subprocess.run(["cargo", "bench", "--offline", "--features", "cli", "--bench", "render"],
            cwd=ROOT, env=env, capture_output=True, text=True, check=True, timeout=300)
        for line in native_warm.stdout.splitlines():
            row = json.loads(line)
            if row.get("stage") == "end-to-end" and row.get("case") in cases:
                row.update(engine="rust", stage="warm-library", warmups=5,
                           **summarize(row["samples_ns"]))
                records.append(row)
    # Write only a complete successfully validated run; preserve previous report on failure.
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text("".join(json.dumps(row) + "\n" for row in records))
    print(f"Saved {len(records)} records to {args.output}", file=sys.stderr)


if __name__ == "__main__":
    main()
