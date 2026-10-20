# Claude implementation handoff

Copy the prompt below into Claude with access to this repository. The specification and plan must travel with the repository; this prompt alone does not contain the complete grammar.

```text
Implement the next slice of /home/peterpaul/Work/plantuml-rs.

Read applicable AGENTS.md instructions, then these documents in full:
1. docs/superpowers/specs/2026-10-20-graph-families-design.md
2. docs/superpowers/plans/2026-10-20-graph-families.md
3. docs/family-expansion.md and docs/compatibility.md for current coverage.

The spec and plan are the implementation brief. Proceed with implementation;
do not restart feature brainstorming or ask me to approve routine steps.
If actual repository evidence contradicts the brief, explain the conflict
and choose the smallest compatible adjustment. Ask only for a material
scope change or an external/destructive action that is not authorized.

Implement in order:
1. Extract reusable measured graph geometry from the class renderer.
2. Improve node-avoiding class routes, self/parallel edges, and label placement.
3. Add the specified flat state diagram subset with its own semantic model.
4. Add the specified component subset with its own semantic model.
5. Finish adapter/CLI integration, examples, native benchmarks, and official
   Java reference checks/comparisons; document remaining compatibility gaps.

Keep rendering entirely native Rust. Add no runtime dependencies or external
rendering fallback. Preserve typestate transitions and adapter signatures.
Do not add hierarchical states, containers, ports, interfaces, rich text,
direction syntax, or other excluded features. Reuse geometry, not family models.

Inspect git status and preserve unrelated work. The brief was authored
against fa91a05652e08898d220b0fbeb3c64cee262218b; later documentation commits
are expected. Use focused failing-then-passing tests for new behavior and
keep all existing regressions. Commit coherent tasks locally; do not push,
merge, publish, or release. Use available workflow skills if compatible;
their absence does not require installing tools or abandoning the plan.

On this machine Cargo may need RUSTC_WRAPPER= and --offline. The existing
reference JAR is /home/peterpaul/Downloads/plantuml-gplv2-1.2026.8.jar;
verify availability/version/hash. Java and Graphviz are development-only.
Record actual measurements with source/fixture/binary hashes. Do not reuse
historical speedup ratios as current results. If reference tools are missing,
record the exact unverified items and complete native work without a fallback.

Finish with a concise report: implemented scope, tests/checks, example links,
Java acceptance/comparison findings, measured performance, and remaining
deviations from PlantUML. Do not claim full PlantUML or pixel parity.
```
