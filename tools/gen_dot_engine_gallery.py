#!/usr/bin/env python3
"""Generate a self-contained HTML overview of all dot-engine test fixtures.

Columns: PlantUML reference (pinned jar, tests/reference/dot-engine/*.svg),
Standard (plantuml-rs --layout orthogonal), Dot (plantuml-rs --layout dot).

Preview tooling only; never invoked by `cargo test`. Renders each fixture
with the release CLI into a temporary staging directory, then writes one
self-contained HTML file with all SVGs embedded as data URIs.

Usage:
    cargo build --release --features cli,dot-engine
    python3 tools/gen_dot_engine_gallery.py [--out PATH] [--cli PATH]
"""
from __future__ import annotations

import argparse
import base64
import pathlib
import re
import subprocess
import sys
import tempfile

REPO = pathlib.Path(__file__).resolve().parent.parent
REF = REPO / "tests/reference/dot-engine"

FAMILIES = [
    ("class", "Class diagrams"),
    ("state", "State diagrams"),
    ("component", "Component diagrams"),
    ("object", "Object diagrams"),
    ("usecase", "Use case diagrams"),
    ("c4", "C4 diagrams"),
]

# Intentional invalid-input probes, not renderable diagrams.
EXCLUDE = {"probe-class"}


def dims(svg: bytes) -> str:
    m = re.search(rb'width="([0-9.]+)" height="([0-9.]+)"', svg)
    return f"{m.group(1).decode()}×{m.group(2).decode()} px" if m else "?"


def img(path: pathlib.Path) -> str:
    data = base64.b64encode(path.read_bytes()).decode()
    return f'<img src="data:image/svg+xml;base64,{data}" alt="" loading="lazy">'


def panel(label: str, path: pathlib.Path) -> str:
    if not path.exists():
        return f'<div class="panel missing"><div class="panel-label">{label}</div><div class="missing-note">not rendered</div></div>'
    return (
        f'<div class="panel"><div class="panel-label">{label} '
        f'<span class="dims">{dims(path.read_bytes())}</span></div>'
        f'<div class="frame">{img(path)}</div></div>'
    )


def render(cli: pathlib.Path, layout: str, puml: pathlib.Path, out: pathlib.Path) -> bool:
    result = subprocess.run(
        [str(cli), "--layout", layout, "-o", str(out), str(puml)],
        capture_output=True,
    )
    return result.returncode == 0 and out.exists()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=pathlib.Path, default=REPO / "docs" / "dot-engine-gallery.html")
    parser.add_argument("--cli", type=pathlib.Path, default=REPO / "target" / "release" / "plantuml-rs")
    args = parser.parse_args()

    if not args.cli.exists():
        print(f"error: CLI binary not found at {args.cli}", file=sys.stderr)
        print("run: cargo build --release --features cli,dot-engine", file=sys.stderr)
        return 1

    fixtures = sorted(p for p in REF.glob("*.puml") if p.stem not in EXCLUDE)
    failures: list[str] = []

    with tempfile.TemporaryDirectory(prefix="dot-gallery-") as tmp:
        stage = pathlib.Path(tmp)
        for layout in ("orthogonal", "dot"):
            (stage / layout).mkdir(parents=True)
            for puml in fixtures:
                if not render(args.cli, layout, puml, stage / layout / f"{puml.stem}.svg"):
                    failures.append(f"{layout}: {puml.stem}")

        cards = []
        for prefix, title in FAMILIES:
            rows = []
            for puml in sorted(REF.glob(f"{prefix}-*.puml")):
                if puml.stem in EXCLUDE:
                    continue
                name = puml.stem
                rows.append(
                    f'<div class="fixture">\n'
                    f'  <h3>{name}</h3>\n'
                    f'  <div class="panels">\n'
                    f'    {panel("PlantUML 1.2026.10", REF / f"{name}.svg")}\n'
                    f'    {panel("Standard (orthogonal)", stage / "orthogonal" / f"{name}.svg")}\n'
                    f'    {panel("Dot (--layout dot)", stage / "dot" / f"{name}.svg")}\n'
                    f'  </div>\n'
                    f'</div>'
                )
            cards.append(f'<section>\n<h2>{title} <span class="count">({len(rows)})</span></h2>\n' + "\n".join(rows) + "\n</section>")

        html = f"""<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>plantuml-rs — dot-engine fixture overview</title>
<style>
  body {{ font-family: system-ui, sans-serif; margin: 0; padding: 1.5rem 2rem 3rem; color: #1f2937; background: #f8fafc; }}
  header {{ max-width: 1400px; margin: 0 auto 2rem; }}
  h1 {{ margin-bottom: .25rem; }}
  .sub {{ color: #64748b; margin-top: 0; }}
  .legend {{ display: flex; gap: 1.5rem; flex-wrap: wrap; margin-top: 1rem; }}
  .legend div {{ background: #fff; border: 1px solid #e2e8f0; border-left: 4px solid #2563eb; padding: .5rem .75rem; border-radius: 4px; font-size: .9rem; }}
  section {{ max-width: 1400px; margin: 0 auto 3rem; }}
  h2 {{ border-bottom: 2px solid #cbd5e1; padding-bottom: .35rem; }}
  .count {{ color: #64748b; font-size: .85em; }}
  .fixture {{ background: #fff; border: 1px solid #e2e8f0; border-radius: 8px; padding: 1rem 1rem .75rem; margin-bottom: 1.25rem; }}
  .fixture h3 {{ margin: 0 0 .75rem; font-size: 1rem; font-family: ui-monospace, monospace; }}
  .panels {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 1rem; }}
  .panel-label {{ font-size: .8rem; font-weight: 600; color: #334155; margin-bottom: .4rem; }}
  .dims {{ font-weight: 400; color: #94a3b8; }}
  .frame {{ border: 1px solid #e2e8f0; border-radius: 4px; background: #fff; padding: .5rem; overflow: auto; display: flex; justify-content: center; }}
  .frame img {{ max-width: 100%; height: auto; }}
  .missing {{ border: 1px dashed #cbd5e1; border-radius: 4px; padding: 1rem; color: #94a3b8; }}
  footer {{ max-width: 1400px; margin: 0 auto; color: #64748b; font-size: .85rem; border-top: 1px solid #e2e8f0; padding-top: 1rem; }}
  footer p {{ margin: .4rem 0; }}
</style>
</head>
<body>
<header>
  <h1>plantuml-rs — dot-engine fixture overview</h1>
  <p class="sub">{len(fixtures)} test fixtures, rendered three ways. Left: the pinned PlantUML 1.2026.10 reference.
  Middle: plantuml-rs standard layout (orthogonal, the default). Right: plantuml-rs dot layout
  (<code>--layout dot</code>, graphviz-pure 1.2.0, native Rust — no Java, no Graphviz process).</p>
  <div class="legend">
    <div><strong>PlantUML 1.2026.10</strong> — reference SVG, pinned jar, <code>StringBounderEmbeddedFont</code> bounder</div>
    <div><strong>Standard</strong> — <code>plantuml-rs --layout orthogonal</code> (default)</div>
    <div><strong>Dot</strong> — <code>plantuml-rs --layout dot</code> (opt-in dot-engine backend)</div>
  </div>
</header>
{chr(10).join(cards)}
<footer>
  <p>Parity bar: DOT equality plus geometry equality (0.02 general, 0.01 cardinality/title) against the pinned references.
  Known documented exceptions: C4 spline/arrowhead routing on <code>c4-context</code> and <code>c4-container-example</code>
  (engine-level difference, same DOT); multi-note chains diverge in x-placement/connector splines by rank ordering;
  single-note fixtures reproduce the reference exactly.</p>
  <p>Generated from <code>tests/reference/dot-engine/*.puml</code> with the release CLI.
  <code>probe-class.puml</code> is an intentional invalid-input probe and is excluded.</p>
</footer>
</body>
</html>
"""
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(html)

    print(f"wrote {args.out} ({len(fixtures)} fixtures, {len(html) / 1024:.0f} KiB)")
    if failures:
        print(f"warning: {len(failures)} render(s) failed: {', '.join(failures)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
