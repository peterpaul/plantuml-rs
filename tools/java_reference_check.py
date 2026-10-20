#!/usr/bin/env python3
"""Run small positive fixtures through official Java PlantUML and the native renderer.

Development-only reference check: verifies that both engines accept identical source bytes,
emit well-formed SVG and contain selected expected labels. It is not a semantic or visual
equivalence test.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
SVG_NS = "{http://www.w3.org/2000/svg}"


def labels(data):
    root = ET.fromstring(data)
    if root.tag != f"{SVG_NS}svg":
        raise ValueError("not SVG")
    return {"".join(node.itertext()) for node in root.iter(f"{SVG_NS}text")}


def run(command, data):
    result = subprocess.run(command, input=data, capture_output=True, timeout=120)
    return result.returncode, result.stdout, result.stderr.decode(errors="replace").strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jar", type=Path, required=True)
    parser.add_argument("--native", type=Path, default=ROOT / "target/release/plantuml-rs")
    parser.add_argument("--fixtures", type=Path, default=ROOT / "tests/reference/graph-families")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    jar = args.jar.resolve(strict=True)
    native = args.native.resolve(strict=True)
    expected = json.loads((args.fixtures / "expected.json").read_text())
    java = ["java", "-Djava.awt.headless=true", "-jar", str(jar)]
    git = lambda *a: subprocess.run(["git", *a], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()
    records = [{
        "stage": "environment",
        "plantuml_version": run(java + ["-version"], b"")[1].decode().splitlines()[0],
        "jar_filename": jar.name, "jar_sha256": hashlib.sha256(jar.read_bytes()).hexdigest(),
        "java_version": subprocess.run(["java", "-version"], capture_output=True, text=True).stderr.strip(),
        "graphviz": subprocess.run(["dot", "-V"], capture_output=True, text=True).stderr.strip(),
        "git_head": git("rev-parse", "HEAD"), "git_dirty": git("status", "--porcelain") != "",
        "native_binary_sha256": hashlib.sha256(native.read_bytes()).hexdigest(),
        "method": "identical stdin bytes; java -tsvg -pipe --stop-on-error --no-error-image; XML parse; expected <text> labels",
        "limits": "acceptance and label presence only; no semantic, coordinate or image equivalence",
    }]
    failures = 0
    for path in sorted(args.fixtures.glob("*.puml")):
        name, data = path.stem, path.read_bytes()
        wanted = set(expected[name])
        row = {"case": name, "input_sha256": hashlib.sha256(data).hexdigest(),
               "source_bytes": len(data), "expected_labels": sorted(wanted)}
        for engine, command in (("java", java + ["-tsvg", "-pipe", "--stop-on-error", "--no-error-image"]),
                                ("native", [str(native)])):
            code, out, err = run(command, data)
            row[f"{engine}_exit"] = code
            row[f"{engine}_svg_bytes"] = len(out)
            try:
                found = labels(out)
                row[f"{engine}_svg_valid"] = True
                row[f"{engine}_missing_labels"] = sorted(wanted - found)
            except (ET.ParseError, ValueError) as error:
                row[f"{engine}_svg_valid"] = False
                row[f"{engine}_error"] = str(error) or err
            if code != 0 and err:
                row[f"{engine}_stderr"] = err[:500]
            ok = code == 0 and row[f"{engine}_svg_valid"] and not row.get(f"{engine}_missing_labels")
            row[f"{engine}_accepted"] = ok
            failures += not ok
        records.append(row)
        print(json.dumps(row))
    args.output.write_text("".join(json.dumps(r) + "\n" for r in records))
    raise SystemExit(1 if failures else 0)


if __name__ == "__main__":
    main()
