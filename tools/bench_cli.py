#!/usr/bin/env python3
"""Measure cold native CLI invocations; output JSON lines with raw samples."""
import json, os, pathlib, platform, statistics, subprocess, sys, tempfile, time
binary = pathlib.Path(sys.argv[1]).resolve()
print(json.dumps({"platform": platform.platform(), "cpu": platform.processor(), "rustc": subprocess.check_output(["rustc", "--version"], text=True).strip(), "profile": "release, thin LTO, one codegen unit", "font": "Liberation Sans Regular", "method": "30 fresh processes per case; process startup included; outputs discarded"}))
with tempfile.TemporaryDirectory(prefix="plantuml-bench-") as directory:
    for count in (10, 100, 1000):
        source = "@startuml\nparticipant A\nparticipant B\n" + "".join(f"A -> B: message {i}\n" for i in range(count)) + "@enduml\n"
        path = pathlib.Path(directory) / "input.puml"
        path.write_text(source)
        samples = []
        for _ in range(30):
            start = time.perf_counter_ns()
            subprocess.run([binary, path], stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, check=True)
            samples.append(time.perf_counter_ns() - start)
        ordered = sorted(samples)
        print(json.dumps({"case": f"sequence-{count}", "stage": "cold-cli", "input_bytes": len(source.encode()), "median_ns": int(statistics.median(samples)), "p95_ns": ordered[28], "samples_ns": samples}))
