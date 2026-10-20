# Implementation outcome

The approved foundation plan is implemented. The larger request for all PlantUML diagram families is still incomplete; `compatibility.md` identifies the remaining work.

Final verification: 42 integration tests and four doctests pass with CLI enabled; library-only tests and an external consumer without CLI also pass. Formatting, clippy with warnings denied, and release builds pass. Release benchmark raw samples are recorded after the final fixes.

An independent read-only review found five important issues: included-file overwrite protection, quote/comment scanning, missing include provenance, scope-insensitive family dispatch, and late element-limit enforcement. Each was reproduced by a failing regression, fixed, and followed by a green full suite. The reviewer did not re-review the changes; regression tests and verification form the evidence for fixes.

One minor test improvement remains deferred: strengthen the class-layout determinism test to compare repeated complete output and explicitly assert self-edge/label geometry. Current class tests cover semantic relationships, cycles, node separation, bounds enforcement and label existence; sequence SVG determinism has a direct assertion.

## Decisions and limitations

- The new project uses its own `native-renderer` Git branch in its requested directory. No existing repository or branch needed protection through a second worktree. If another checkout layout is preferred, the repository can be moved.
- CLI is opt-in, so the default library dependency graph excludes the argument parser. This makes `cargo run` require `--features cli`.
- The exact upstream release commit is pinned, but dispatcher source could not be fetched through available network paths. The compatibility inventory may omit auxiliary upstream generators.
- The first milestone does not satisfy all-family coverage. Remaining frontends, interpreters and exports require additional implementation; using this as a general replacement today will reject many valid inputs.
- Actor header boxes, activation overlap, complex route/label collisions and font shaping remain documented visual gaps. Complex diagrams can differ or overlap even when their semantic model is preserved.
- Bare message input selects sequences. Structural input should include a class/interface declaration.
- Output protection covers resolved includes and ordinary path/symlink/hard-link aliases. Hostile concurrent path races and rollback of an entire partially written batch are not guaranteed; callers requiring these properties need stronger delivery adapters.

No merge, push or publication was performed. This is a standalone new local repository without an upstream/base branch to integrate into. Source and documentation remain in place.

## Subsequent ordered expansion

The later [family expansion](family-expansion.md) adds mind maps, shared presentation, deeper sequence/class notation and activity control flow in that order. It also resolves the earlier deferred class-output determinism/self-edge test gap. Historical test counts and benchmark measurements above describe their recorded commits, not the expanded current feature set.

The expansion finishes with 76 integration tests plus four doctests. Review-found identifier/arrow ambiguity, activity bypass routing, cardinality spacing, activation spacing and blank-line preservation have regression coverage. A new configurable physical source-line limit bounds preserved whitespace. See the expansion report for the complete current scope.
