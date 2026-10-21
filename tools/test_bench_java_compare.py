#!/usr/bin/env python3
"""Checks for the Java comparison tool's fixture loading and SVG validation (no Java needed)."""
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import bench_java_compare as tool  # noqa: E402

SVG = b'<svg xmlns="http://www.w3.org/2000/svg"><text>S0</text><text>e0</text></svg>'


class ManifestTests(unittest.TestCase):
    def write(self, directory, cases, files=("a.puml",)):
        for name in files:
            (directory / name).write_bytes(b"@startuml\nstate S0\n@enduml\n")
        (directory / "manifest.json").write_text(json.dumps({"cases": cases}))

    def test_committed_manifest_lists_only_100_node_cases(self):
        root = Path(__file__).resolve().parents[1] / "benches/fixtures/graph-families"
        cases = tool.load_manifest(root)
        self.assertEqual(list(cases), ["state-100", "component-100"])
        source, labels = cases["state-100"]
        self.assertEqual(source.encode(), (root / "state-100.puml").read_bytes())
        self.assertIn("S99", labels)
        self.assertIn("b90", labels)

    def test_structural_manifest_lists_four_cases_with_exact_copies(self):
        root = Path(__file__).resolve().parents[1] / "benches/fixtures"
        cases = tool.load_manifest(root / "structural-expansion")
        self.assertEqual(list(cases), ["state-100", "component-100", "object-100", "usecase-100"])
        for name in ("state-100", "component-100"):
            self.assertEqual((root / "structural-expansion" / f"{name}.puml").read_bytes(),
                             (root / "graph-families" / f"{name}.puml").read_bytes())
        self.assertIn("id = 99", cases["object-100"][1])
        self.assertIn("A1", cases["usecase-100"][1])
        self.assertIn("b90", cases["usecase-100"][1])

    def test_c4_manifest_lists_the_100_element_case(self):
        root = Path(__file__).resolve().parents[1] / "benches/fixtures/c4"
        cases = tool.load_manifest(root)
        self.assertEqual(list(cases), ["c4-100"])
        source, labels = cases["c4-100"]
        self.assertEqual(source.encode(), (root / "c4-100.puml").read_bytes())
        self.assertTrue(source.startswith("@startuml\n!include <C4/C4_Container>\n"))
        for label in ("C0", "C99", "S9", "E1", "e98", "b90", "g80"):
            self.assertIn(label, labels)
        self.assertEqual(len(labels), 224)

    def test_invalid_manifests_are_rejected(self):
        bad = [
            [{"name": "a", "file": "a.puml", "expected_labels": ["S0"]},
             {"name": "a", "file": "a.puml", "expected_labels": ["S0"]}],
            [{"name": "a", "file": "missing.puml", "expected_labels": ["S0"]}],
            [{"name": "a", "file": "../outside.puml", "expected_labels": ["S0"]}],
            [{"name": "a", "file": "a.puml", "expected_labels": []}],
            [],
        ]
        for cases in bad:
            with tempfile.TemporaryDirectory() as temp:
                directory = Path(temp) / "fixtures"
                directory.mkdir()
                (Path(temp) / "outside.puml").write_text("@startuml\n@enduml\n")
                self.write(directory, cases)
                with self.assertRaises(ValueError, msg=cases):
                    tool.load_manifest(directory)

    def test_svg_validation_requires_every_label(self):
        tool.validate_svg(SVG, "ok", {"S0", "e0"})
        with self.assertRaises(ValueError):
            tool.validate_svg(SVG, "missing", {"S0", "S1"})
        with self.assertRaises(Exception):
            tool.validate_svg(b"<html/>", "not-svg", {"S0"})

    def test_default_cases_are_unchanged(self):
        cases = tool.fixtures()
        self.assertEqual(list(cases), ["sequence-10", "sequence-100", "sequence-1000", "cycle-100"])
        self.assertEqual(len(cases["cycle-100"][1]), 200)
        self.assertTrue(cases["sequence-10"][0].startswith("@startuml\nparticipant A\n"))


if __name__ == "__main__":
    unittest.main()
