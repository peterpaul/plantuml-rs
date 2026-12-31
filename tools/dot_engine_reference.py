#!/usr/bin/env python3
"""Generate dot-engine reference fixtures from the pinned PlantUML jar.

Development tool only; never invoked by `cargo test`. For each input `.puml` it:

1. verifies the repo-root `plantuml.jar` SHA-256 (stops on mismatch),
2. resolves and pins the Graphviz `dot` binary through `GRAPHVIZ_DOT`,
3. compiles `tools/dot_engine_reference/ReferenceDriver.java` against the jar into a
   temporary directory outside the repository,
4. runs the driver, which emits the svek DOT string Java produced and the reference SVG
   measured with `StringBounderEmbeddedFont` (see tests/reference/dot-engine/EVIDENCE.md
   for the seam), and
5. writes `<name>.puml` (copy), `<name>.dot`, `<name>.svg` and `<name>.json` (geometry
   extracted from the reference SVG: node boxes, cluster boxes, edge splines, label
   anchors) into the output directory, and appends a generation record to EVIDENCE.md.

Usage:
    python3 tools/dot_engine_reference.py [--out-dir DIR] [--java BIN] INPUT.puml [...]
    python3 tools/dot_engine_reference.py --metrics OUT.tsv   # font-metrics cross-check data
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
JAR = ROOT / "plantuml.jar"
JAR_SHA256 = "e9bc9e6b2eb715e8c0c929f3dcb5fc1923be13f37599b09c293c66d354e88686"
DRIVER_SRC = ROOT / "tools" / "dot_engine_reference" / "ReferenceDriver.java"
DEFAULT_OUT_DIR = ROOT / "tests" / "reference" / "dot-engine"
SVG_NS = "{http://www.w3.org/2000/svg}"

# ---------------------------------------------------------------------------
# Environment pinning
# ---------------------------------------------------------------------------


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def check_jar() -> None:
    if not JAR.is_file():
        sys.exit(f"error: {JAR} not found (download the official plantuml 1.2026.10 asset)")
    actual = sha256_file(JAR)
    if actual != JAR_SHA256:
        sys.exit(f"error: plantuml.jar SHA-256 mismatch\n  expected {JAR_SHA256}\n  actual   {actual}")


def resolve_java(explicit: str | None) -> str:
    java = explicit or os.environ.get("DOT_ENGINE_JAVA") or "java"
    result = subprocess.run([java, "-version"], capture_output=True, text=True)
    if result.returncode != 0:
        sys.exit(f"error: java binary not runnable: {java}")
    return java


def java_version(java: str) -> str:
    result = subprocess.run([java, "-version"], capture_output=True, text=True)
    return result.stderr.strip()


def resolve_dot() -> tuple[str, str, str]:
    """Returns (GRAPHVIZ_DOT value, dot -V output, binary SHA-256)."""
    dot = os.environ.get("GRAPHVIZ_DOT")
    if not dot:
        dot = shutil.which("dot")
        if not dot:
            sys.exit("error: set GRAPHVIZ_DOT or put dot on PATH")
    version = subprocess.run([dot, "-V"], capture_output=True, text=True).stderr.strip()
    return dot, version, sha256_file(Path(dot))


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True).stdout.strip()


# ---------------------------------------------------------------------------
# Driver build and run
# ---------------------------------------------------------------------------


def compile_driver(classes_dir: Path, java: str) -> None:
    javac = str(Path(java).parent / "javac")
    if not Path(javac).exists():
        javac = "javac"
    result = subprocess.run(
        [javac, "-cp", str(JAR), "-d", str(classes_dir), str(DRIVER_SRC)],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        sys.exit(f"error: javac failed\n{result.stderr}")


def run_driver(java: str, classes_dir: Path, dot: str, args: list[str]) -> None:
    env = dict(os.environ, GRAPHVIZ_DOT=dot)
    result = subprocess.run(
        [java, "-Djava.awt.headless=true", "-cp", f"{JAR}:{classes_dir}", "ReferenceDriver", *args],
        capture_output=True,
        text=True,
        env=env,
        cwd=ROOT,
    )
    if result.returncode != 0:
        sys.exit(f"error: ReferenceDriver failed\n{result.stdout}\n{result.stderr}")


# ---------------------------------------------------------------------------
# Geometry extraction from the reference SVG
# ---------------------------------------------------------------------------

# Curve/arc flattening step counts: sampled every 1 degree (arcs) or 1/60 of the parameter
# span ( Beziers). Worst-case bbox error is r * (1 - cos(0.5 deg)) ~ 1e-4 px at r = 4, far
# below the 0.01-unit parity tolerance.
ARC_SAMPLES = 360
CURVE_SAMPLES = 60


def flatten_arc(x1: float, y1: float, x2: float, y2: float, rx: float, ry: float,
                fa: int, fs: int, out: list[tuple[float, float]]) -> None:
    """Append sampled points of one SVG elliptical-arc segment.

    Standard SVG implementation-notes endpoint-to-center conversion, axis-aligned only
    (PlantUML cluster outlines never rotate arcs; a rotation would be rejected by the
    caller's token check). Sampling keeps the bounding-box error below 1e-4 px.
    """
    if rx == 0 or ry == 0:
        out.append((x2, y2))
        return
    rx, ry = abs(rx), abs(ry)
    dx, dy = (x1 - x2) / 2.0, (y1 - y2) / 2.0
    lam = dx * dx / (rx * rx) + dy * dy / (ry * ry)
    if lam > 1:
        s = math.sqrt(lam)
        rx, ry = rx * s, ry * s
    # Axis-aligned: x1p = dx, y1p = dy.
    x1p, y1p = dx, dy
    numerator = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p
    denominator = rx * rx * y1p * y1p + ry * ry * x1p * x1p
    if denominator <= 0:
        out.append((x2, y2))
        return
    co = math.sqrt(max(0.0, numerator / denominator))
    if fa == fs:
        co = -co
    cxp = co * rx * y1p / ry
    cyp = -co * ry * x1p / rx
    cx = cxp + (x1 + x2) / 2.0
    cy = cyp + (y1 + y2) / 2.0

    def angle(ux: float, uy: float, vx: float, vy: float) -> float:
        dot = ux * vx + uy * vy
        length = math.hypot(ux, uy) * math.hypot(vx, vy)
        a = math.acos(max(-1.0, min(1.0, dot / length)))
        return -a if ux * vy - uy * vx < 0 else a

    theta1 = angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry)
    delta = angle((x1p - cxp) / rx, (y1p - cyp) / ry, (-dx - cxp) / rx, (-dy - cyp) / ry)
    # Sweep flag 1 = positive-angle direction; normalize delta accordingly.
    if fs == 1 and delta < 0:
        delta += 2 * math.pi
    elif fs == 0 and delta > 0:
        delta -= 2 * math.pi
    for i in range(ARC_SAMPLES + 1):
        t = theta1 + delta * i / ARC_SAMPLES
        out.append((cx + rx * math.cos(t), cy + ry * math.sin(t)))


def path_bbox(d: str) -> tuple[float, float, float, float]:
    """Bounding box of an SVG path attribute (M/L/H/V/C/S/Q/T/A/Z), curves and arcs sampled."""
    tokens = re.findall(r"[A-Za-z]|-?\d*\.?\d+(?:[eE][-+]?\d+)?", d)
    if not tokens or tokens[0] not in "Mm":
        raise ValueError(f"path does not start with M: {d[:60]!r}")
    points: list[tuple[float, float]] = []
    x = y = 0.0
    start = (0.0, 0.0)
    last_ctrl: tuple[float, float] | None = None
    i = 0

    def take(n: int) -> list[float]:
        nonlocal i
        vals = [float(t) for t in tokens[i:i + n]]
        if len(vals) != n:
            raise ValueError(f"truncated path at token {i}: {d[:60]!r}")
        i += n
        return vals

    while i < len(tokens):
        cmd = tokens[i]
        i += 1
        lower = cmd.islower()
        if cmd in "Mm":
            vals = take(2)
            if lower:
                x, y = x + vals[0], y + vals[1]
            else:
                x, y = vals[0], vals[1]
            start = (x, y)
            points.append((x, y))
            last_ctrl = None
        elif cmd in "Ll":
            vals = take(2)
            x, y = (x + vals[0], y + vals[1]) if lower else (vals[0], vals[1])
            points.append((x, y))
            last_ctrl = None
        elif cmd in "Hh":
            vals = take(1)
            x = x + vals[0] if lower else vals[0]
            points.append((x, y))
            last_ctrl = None
        elif cmd in "Vv":
            vals = take(1)
            y = y + vals[0] if lower else vals[0]
            points.append((x, y))
            last_ctrl = None
        elif cmd in "Cc":
            vals = take(6)
            if lower:
                p1, p2, p3 = (x + vals[0], y + vals[1]), (x + vals[2], y + vals[3]), \
                    (x + vals[4], y + vals[5])
            else:
                p1, p2, p3 = (vals[0], vals[1]), (vals[2], vals[3]), (vals[4], vals[5])
            for k in range(1, CURVE_SAMPLES + 1):
                t = k / CURVE_SAMPLES
                mt = 1.0 - t
                points.append((
                    mt**3 * x + 3 * mt * mt * t * p1[0] + 3 * mt * t * t * p2[0] + t**3 * p3[0],
                    mt**3 * y + 3 * mt * mt * t * p1[1] + 3 * mt * t * t * p2[1] + t**3 * p3[1],
                ))
            last_ctrl = p2
            x, y = p3
        elif cmd in "Ss":
            vals = take(4)
            p1 = (x, y) if last_ctrl is None else (2 * x - last_ctrl[0], 2 * y - last_ctrl[1])
            if lower:
                p2, p3 = (x + vals[0], y + vals[1]), (x + vals[2], y + vals[3])
            else:
                p2, p3 = (vals[0], vals[1]), (vals[2], vals[3])
            for k in range(1, CURVE_SAMPLES + 1):
                t = k / CURVE_SAMPLES
                mt = 1.0 - t
                points.append((
                    mt**3 * x + 3 * mt * mt * t * p1[0] + 3 * mt * t * t * p2[0] + t**3 * p3[0],
                    mt**3 * y + 3 * mt * mt * t * p1[1] + 3 * mt * t * t * p2[1] + t**3 * p3[1],
                ))
            last_ctrl = p2
            x, y = p3
        elif cmd in "Qq":
            vals = take(4)
            if lower:
                p1, p3 = (x + vals[0], y + vals[1]), (x + vals[2], y + vals[3])
            else:
                p1, p3 = (vals[0], vals[1]), (vals[2], vals[3])
            for k in range(1, CURVE_SAMPLES + 1):
                t = k / CURVE_SAMPLES
                mt = 1.0 - t
                points.append((
                    mt * mt * x + 2 * mt * t * p1[0] + t * t * p3[0],
                    mt * mt * y + 2 * mt * t * p1[1] + t * t * p3[1],
                ))
            last_ctrl = p1
            x, y = p3
        elif cmd in "Tt":
            vals = take(2)
            p1 = (x, y) if last_ctrl is None else (2 * x - last_ctrl[0], 2 * y - last_ctrl[1])
            p3 = (x + vals[0], y + vals[1]) if lower else (vals[0], vals[1])
            for k in range(1, CURVE_SAMPLES + 1):
                t = k / CURVE_SAMPLES
                mt = 1.0 - t
                points.append((
                    mt * mt * x + 2 * mt * t * p1[0] + t * t * p3[0],
                    mt * mt * y + 2 * mt * t * p1[1] + t * t * p3[1],
                ))
            last_ctrl = p1
            x, y = p3
        elif cmd in "Aa":
            vals = take(7)
            rx, ry, rot, fa, fs, ex, ey = vals
            if rot != 0:
                raise ValueError(f"rotated arcs are not supported: {d[:60]!r}")
            if lower:
                ex, ey = x + ex, y + ey
            flatten_arc(x, y, ex, ey, rx, ry, int(fa), int(fs), points)
            last_ctrl = None
            x, y = ex, ey
        elif cmd in "Zz":
            points.append(start)
            x, y = start
            last_ctrl = None
        else:
            raise ValueError(f"unsupported path command {cmd!r} in {d[:60]!r}")
    if not points:
        raise ValueError(f"empty path: {d[:60]!r}")
    xs = [p[0] for p in points]
    ys = [p[1] for p in points]
    return min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys)


def parse_spline(d: str) -> dict:
    """Parse `M x,y C x1,y1 x2,y2 x3,y3 [C ...]` into a start point and C control triples."""
    tokens = re.findall(r"[MC]|-?\d*\.?\d+", d)
    if not tokens or tokens[0] != "M":
        raise ValueError(f"spline path does not start with M: {d[:60]!r}")
    i = 1
    sx, sy = float(tokens[i]), float(tokens[i + 1])
    i += 2
    segments: list[list[float]] = []
    while i < len(tokens):
        cmd = tokens[i]
        i += 1
        if cmd != "C":
            raise ValueError(f"unexpected spline command {cmd!r} in {d[:60]!r}")
        segments.append([float(tokens[i + k]) for k in range(6)])
        i += 6
    if not segments:
        raise ValueError(f"spline path has no C segment: {d[:60]!r}")
    return {"start": [sx, sy], "segments": segments}


def shape_bbox(el: ET.Element) -> tuple[float, float, float, float] | None:
    """Bounding box (x, y, w, h) of a direct shape child, or None for non-shapes."""
    tag = el.tag
    if tag == f"{SVG_NS}rect":
        return (float(el.get("x")), float(el.get("y")),
                float(el.get("width")), float(el.get("height")))
    if tag == f"{SVG_NS}line":
        x1, y1 = float(el.get("x1")), float(el.get("y1"))
        x2, y2 = float(el.get("x2")), float(el.get("y2"))
        return (min(x1, x2), min(y1, y2), abs(x2 - x1), abs(y2 - y1))
    if tag == f"{SVG_NS}ellipse":
        cx, cy = float(el.get("cx")), float(el.get("cy"))
        rx, ry = float(el.get("rx")), float(el.get("ry"))
        return (cx - rx, cy - ry, 2 * rx, 2 * ry)
    if tag == f"{SVG_NS}polygon":
        pts = [tuple(map(float, p.split(","))) for p in el.get("points").split()]
        xs = [p[0] for p in pts]
        ys = [p[1] for p in pts]
        return (min(xs), min(ys), max(xs) - min(xs), max(ys) - min(ys))
    if tag == f"{SVG_NS}path":
        d = el.get("d")
        if d is None:
            return None
        x, y, w, h = path_bbox(d)
        return (x, y, w, h)
    return None


def group_bbox(g: ET.Element) -> tuple[float, float, float, float] | None:
    """Bounding box of a group's frame shape.

    Entities draw their frame first (rect, polygon, or ellipse). Clusters draw
    a header band path plus a separate frame rect in state diagrams, so the
    frame rect wins; class clusters have no rect and fall back to the outline
    path (whose bbox is the full bounds). Text is never part of the frame.
    """
    for child in g:
        if child.tag in (f"{SVG_NS}rect", f"{SVG_NS}polygon", f"{SVG_NS}ellipse"):
            return shape_bbox(child)
    for child in g:
        if child.tag == f"{SVG_NS}path":
            return shape_bbox(child)
    return None


def extract_geometry(svg_path: Path) -> dict:
    """Node boxes, cluster boxes, edge splines and label anchors from a reference SVG."""
    root = ET.parse(svg_path).getroot()
    nodes: list[dict] = []
    clusters: list[dict] = []
    edges: list[dict] = []
    labels: list[dict] = []

    def walk(element: ET.Element, owner: str | None) -> None:
        tag = element.tag
        if tag == f"{SVG_NS}g":
            cls = element.get("class")
            if cls in ("entity", "cluster", "link"):
                owner = element.get("id")
        if tag == f"{SVG_NS}text":
            x, y = element.get("x"), element.get("y")
            if x is not None and y is not None:
                labels.append({
                    "text": "".join(element.itertext()).strip(),
                    "x": float(x),
                    "y": float(y),
                    "font_size": float(element.get("font-size") or 14),
                    "owner": owner,
                })
        for child in element:
            walk(child, owner)

    # Node boxes and cluster boxes need group-level context; collect per group.
    for g in root.iter(f"{SVG_NS}g"):
        cls = g.get("class")
        if cls in ("entity", "start_entity", "end_entity"):
            name = g.get("data-qualified-name")
            bbox = group_bbox(g)
            if bbox is None:
                raise ValueError(f"entity {name} has no shape box")
            shape = next(c.tag.replace(SVG_NS, "") for c in g if shape_bbox(c) is not None)
            nodes.append({
                "id": g.get("id"),
                "name": name,
                "kind": cls,
                "shape": shape,
                "x": bbox[0],
                "y": bbox[1],
                "width": bbox[2],
                "height": bbox[3],
            })
        elif cls == "cluster":
            name = g.get("data-qualified-name")
            # State clusters draw a header band plus a separate frame rect; the
            # union of the direct shapes is the cluster bounds (a single path
            # bbox is wrong for those, right for class clusters whose only
            # shape is the full-outline path).
            bbox = group_bbox(g)
            if bbox is None:
                raise ValueError(f"cluster {name} has no outline shapes")
            clusters.append({
                "id": g.get("id"), "name": name,
                "x": bbox[0], "y": bbox[1], "width": bbox[2], "height": bbox[3],
            })
        elif cls == "link":
            splines = []
            for path in g.iter(f"{SVG_NS}path"):
                d = path.get("d")
                if d is not None:
                    splines.append(parse_spline(d))
            edges.append({
                "id": g.get("id"),
                "from": g.get("data-entity-1"),
                "to": g.get("data-entity-2"),
                "type": g.get("data-link-type"),
                "splines": splines,
            })

    walk(root, None)
    return {"nodes": nodes, "clusters": clusters, "edges": edges, "labels": labels}


# ---------------------------------------------------------------------------
# Fixtures
# ---------------------------------------------------------------------------


def generate(input_path: Path, out_dir: Path, java: str, classes_dir: Path, dot: str) -> None:
    stem = input_path.stem
    with tempfile.TemporaryDirectory(prefix="dot-engine-ref-") as tmp:
        driver_out = Path(tmp)
        run_driver(java, classes_dir, dot, [str(input_path), str(driver_out)])
        dot_file = driver_out / f"{stem}.dot"
        svg_file = driver_out / f"{stem}.svg"
        if not dot_file.is_file() or not svg_file.is_file():
            sys.exit(f"error: driver did not produce DOT/SVG for {input_path}")
        dot_text = dot_file.read_text(encoding="utf-8")
        if not dot_text.startswith("digraph"):
            sys.exit(f"error: {stem}: captured svek DOT does not start with 'digraph': {dot_text[:80]!r}")
        svg_text = svg_file.read_text(encoding="utf-8")
        if "<svg" not in svg_text:
            sys.exit(f"error: {stem}: driver SVG output is not SVG")

        out_dir.mkdir(parents=True, exist_ok=True)
        puml_copy = out_dir / f"{stem}.puml"
        if input_path.resolve() != puml_copy.resolve():
            # Regenerating from a fixture in the output directory itself is a no-op copy.
            shutil.copyfile(input_path, puml_copy)
        (out_dir / f"{stem}.dot").write_text(dot_text, encoding="utf-8")
        shutil.copyfile(svg_file, out_dir / f"{stem}.svg")

        geometry = extract_geometry(svg_file)
        payload = {
            "source": input_path.name,
            "source_sha256": sha256_file(input_path),
            **geometry,
        }
        (out_dir / f"{stem}.json").write_text(
            json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"wrote {stem}.puml/.dot/.svg/.json to {out_dir}")


def _input_label(path: Path) -> str:
    try:
        return str(path.relative_to(ROOT))
    except ValueError:
        return str(path)  # input outside the repository; the SHA-256 below pins it


def append_evidence(out_dir: Path, inputs: list[Path], java: str, dot: str, dot_version: str,
                    dot_sha: str) -> None:
    evidence = out_dir / "EVIDENCE.md"
    now = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M UTC")
    head = git("rev-parse", "HEAD")
    dirty = "yes" if git("status", "--porcelain") else "no"
    java_out = java_version(java)
    lines = [
        "",
        f"## Generation record — {now}",
        "",
        f"- Inputs: {', '.join(_input_label(p) for p in inputs)}",
        "- Input SHA-256: "
        + ", ".join(f"`{p.name}` = `{sha256_file(p)}`" for p in inputs),
        f"- plantuml.jar SHA-256: `{sha256_file(JAR)}` (verified before run)",
        f"- GRAPHVIZ_DOT: `{dot}` — {dot_version} — SHA-256 `{dot_sha}`",
        f"- JDK: `{java}` — {java_out.splitlines()[0] if java_out else 'unknown'}",
        "- Bounder mechanism: driver-forced `StringBounderEmbeddedFont(FileFormat.SVG)` "
        "(see the seam section above)",
        f"- Driver revision: `{DRIVER_SRC.relative_to(ROOT)}` at git `{head}` "
        f"(dirty: {dirty}), SHA-256 `{sha256_file(DRIVER_SRC)}`",
        f"- Generated by `tools/dot_engine_reference.py` on {now}",
        "",
    ]
    with evidence.open("a", encoding="utf-8") as f:
        f.write("\n".join(lines))
    print(f"appended generation record to {evidence}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inputs", nargs="*", type=Path, help=".puml inputs to turn into fixtures")
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT_DIR)
    parser.add_argument("--java", help="java binary (default: $DOT_ENGINE_JAVA or PATH 'java')")
    parser.add_argument("--metrics", type=Path, metavar="OUT.tsv",
                        help="run the driver's font-metrics probe and exit")
    parser.add_argument("--no-evidence", action="store_true",
                        help="do not append to EVIDENCE.md (scratch runs)")
    args = parser.parse_args()

    check_jar()
    java = resolve_java(args.java)
    dot, dot_version, dot_sha = resolve_dot()

    with tempfile.TemporaryDirectory(prefix="dot-engine-classes-") as tmp:
        classes_dir = Path(tmp)
        compile_driver(classes_dir, java)

        if args.metrics:
            run_driver(java, classes_dir, dot, ["--metrics", str(args.metrics.resolve())])
            print(f"wrote {args.metrics}")
            return

        if not args.inputs:
            parser.error("no inputs given (or use --metrics)")
        for input_path in args.inputs:
            input_path = input_path.resolve()
            if not input_path.is_file():
                sys.exit(f"error: input not found: {input_path}")
            generate(input_path, args.out_dir, java, classes_dir, dot)

    if not args.no_evidence:
        append_evidence(args.out_dir, args.inputs, java, dot, dot_version, dot_sha)


if __name__ == "__main__":
    main()