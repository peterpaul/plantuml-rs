#!/usr/bin/env bash
# Byte-identity snapshot of native SVG output.
#
# Usage: tools/svg_snapshot.sh <cli-binary> <out-dir>
#
# Renders every examples/diagrams/*.puml and tests/reference/**/*.puml (excluding
# tests/reference/dot-engine/, dot-engine reference material) through the
# given plantuml-rs CLI (one process per input, `--output-dir`, default text diagnostics)
# and writes into <out-dir>:
#   svg/<input path without .puml>/<stem>-<n>.svg   rendered diagrams
#   manifest.sha256                                  sha256sum of every SVG, sorted (LC_ALL=C)
#   status.txt                                       "<exit code> <input path>" per input, sorted
#
# Inputs are processed from the repository root with repository-relative paths so the
# output does not depend on the checkout location. <out-dir> must not exist or be empty.
# Running twice with the same binary must produce identical manifests; compare two runs
# with: diff <run-a>/manifest.sha256 <run-b>/manifest.sha256
#
# Development tool only; it is not part of the runtime and is not a Rust test.
set -euo pipefail

if [[ $# -ne 2 ]]; then
    echo "usage: $0 <cli-binary> <out-dir>" >&2
    exit 2
fi

binary=$(realpath -- "$1")
out=$2
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)

if [[ ! -x "$binary" ]]; then
    echo "error: CLI binary is not executable: $binary" >&2
    exit 2
fi
if [[ -e "$out" && -n "$(ls -A -- "$out" 2>/dev/null)" ]]; then
    echo "error: output directory must not exist or be empty: $out" >&2
    exit 2
fi

mkdir -p -- "$out"
out=$(realpath -- "$out")
cd -- "$root"

export LC_ALL=C

mapfile -d '' inputs < <(
    find examples/diagrams tests/reference -type f -name '*.puml' \
        -not -path 'tests/reference/dot-engine/*' -print0 | sort -z
)
if [[ ${#inputs[@]} -eq 0 ]]; then
    echo "error: no .puml inputs found under $root" >&2
    exit 1
fi

status="$out/status.txt"
: > "$status"

for input in "${inputs[@]}"; do
    rel_dir=${input%.puml}
    target="$out/svg/$rel_dir"
    mkdir -p -- "$target"
    set +e
    "$binary" --output-dir "$target" "$input" >/dev/null 2>"$out/stderr.tmp"
    code=$?
    set -e
    printf '%d %s\n' "$code" "$input" >> "$status"
    if [[ $code -ne 0 ]]; then
        echo "warning: exit $code for $input" >&2
    fi
done
rm -f -- "$out/stderr.tmp"

cd -- "$out"
find svg -type f -name '*.svg' -print0 | sort -z | xargs -0 -r sha256sum > manifest.sha256
echo "wrote $(wc -l < manifest.sha256) svg hashes to $out/manifest.sha256"
