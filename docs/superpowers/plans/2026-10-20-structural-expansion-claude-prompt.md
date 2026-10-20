# Claude implementation prompt

Copy this prompt into Claude with repository access. Read the linked specification and plan in the checkout; this prompt does not replace them.

```text
Implement the structural expansion slice in /home/peterpaul/Work/plantuml-rs.

Read AGENTS.md and these documents in full:
- docs/superpowers/specs/2026-10-20-structural-expansion-design.md
- docs/superpowers/plans/2026-10-20-structural-expansion.md
- docs/graph-families.md and docs/compatibility.md

The baseline is cd3653cfe9920661f9888189c1379aba2449ac09, including the
fresh-context independent review and hardening in 7296832..cd3653c.
Inspect actual history/status and preserve unrelated work. Later planning
changes are expected. Read the recorded review and preserve its fixes;
do not repeat it or reimplement endpoint-label spacing, which is already done.

Implement the five planned tasks in order:
1. Give cyclic graphs multiple ranks using a ranking-only acyclic copy;
   never reverse semantic endpoints or decorations. Explicitly test upward
   adjacent/skip routes, all-pairs label disjointness and decoration clearance.
2. Reuse exterior lanes only for disjoint closed vertical intervals.
3. Add the bounded object family, literal fields, links and underlined headers.
4. Add the bounded use-case family, contextual actors and real ellipse ports.
5. Complete integration, examples, native benchmarks, Java reference checks,
   review and compatibility documentation.

Use focused failing-then-passing behavior tests. Report honestly when an
integration/preservation test already passed. Follow the exact grammar,
alias, budget, provenance and geometric contracts in the specification.
Keep rendering entirely native Rust, add no runtime dependencies, and
preserve typestate transitions and adapter signatures. Do not add containers,
hierarchy, ports, directions, rich text or further diagram families.
Route-label crossings remain a documented limitation, not a claimed fix.

Retain correctness checks around benchmarks. Use byte-identical reference
inputs, preserve raw samples and historical files, and record actual hashes,
versions, revisions and dirty state. Preserve failing compatibility probes
as documented deviations rather than removing them to get a green report.
If reference tools are unavailable, record the exact unverified items and
continue native work without an external fallback.

Use at least three alternating paired baseline/new native timing batches
for unchanged fixtures; the shared host is noisy. Unchanged SVG byte sizes
do not establish unchanged runtime performance. Preserve the old timing
records as historical, not fresh verification of the hardening revision.

Commit coherent tasks locally. Do not push, merge, publish or release.
Available workflow skills/agents may help, but installing them is not part
of this task. Complete routine reversible steps autonomously; ask only for
material scope changes or unauthorized external/destructive actions.

Finish with implementation scope, actual verification results, visual and
Java findings, measured performance, independent/self-review status, public
API additions and remaining compatibility gaps. Stop after this slice.
```
