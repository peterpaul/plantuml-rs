#!/usr/bin/env python3
"""Measure text widths using the same tables font_metrics.rs uses (temporary probe helper)."""
import re, sys

import os
SRC = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "src", "layout", "font_metrics.rs")

def load_blocks(name):
    text = open(SRC).read()
    m = re.search(rf"const {name}: &\[\(u16, \[u16; 256\]\)\] = &\[(.*?)\n\];", text, re.S)
    body = m.group(1)
    blocks = []
    for bm in re.finditer(r"\((0x[0-9A-Fa-f]{2,6}|\d+), \[(.*?)\]\)", body, re.S):
        start = int(bm.group(1), 0)
        vals = [int(v) for v in re.findall(r"\d+", bm.group(2))]
        assert len(vals) == 256, (start, len(vals))
        blocks.append((start, vals))
    return dict(blocks)

UPEM = 2048
BLOCKS = {"regular": load_blocks("REGULAR_BLOCKS"),
          "bold": load_blocks("BOLD_BLOCKS"),
          "italic": load_blocks("ITALIC_BLOCKS")}

def measure(text, size, face="regular"):
    blocks = BLOCKS[face]
    total = 0.0
    for ch in text:
        cp = ord(ch)
        row = blocks.get(cp >> 8) if cp <= 0xFFFF else None
        adv = row[cp & 0xFF] if row else 65535
        if adv == 65535:
            adv = UPEM // 2
        total += adv * size / UPEM
    return total

if __name__ == "__main__":
    # args: face size text...
    face, size = sys.argv[1], float(sys.argv[2])
    for arg in sys.argv[3:]:
        print(f"{measure(arg, size, face):.6f}  {arg!r}")