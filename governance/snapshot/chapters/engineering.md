# Change one behavior

| ID | Obligation and rationale | Acceptance |
| --- | --- | --- |
| SE-01 B | Give the rule to the smallest module that understands it. Separate decisions over values from I/O and presentations. Keep one writer protocol per authority. This prevents drift across shells. | M rejects dependency cycles and forbidden imports. H follows one example from every entry point to the same rule. |
| SE-02 D | Start with a concrete implementation. Extract a seam when there are independent consumers, different lifetimes, failure isolation, or a demonstrated need to substitute a boundary in tests. Name the responsibility and cost. | H rejects forwarding layers with no decision or isolation. M checks a minimal consumer builds without optional services. |
| SE-03 B | Validate at trust boundaries. Bound input, work, concurrency and output. Propagate typed expected failures, keep defects visible, and close resources on every exit. Unbounded retries amplify outages. | M injects malformed input, timeout, overload and cancellation. Check maximum resource use, stable error, cleanup and retained work. |
| SE-04 B | State exactly when work commits. Separate local success from external receipt. Reconcile an unknown outcome before repeating an effect. Preserve enough identity and history to detect stale edits. | M interrupts each side of commit, replays, races writers and restores a backup. H compares copy with observed guarantees. |
| SE-05 B | Version public contracts and persistent data independently. Preserve readers or provide a tested upgrade and escape path. A downgrade cannot safely guess new meanings. | M runs old and new fixtures both ways, interrupted migration and export round trip. H approves a compatibility window and loss statement. |
| SE-06 D | Inspect actual sources and standard mechanisms before adding custom code. Prefer a small maintained boundary. A library can shift costs into builds, operations and future upgrades. | H records license, required notices, owners, release activity, tests, support, alternatives, adoption and exit cost. M locks resolved inputs, checks transitive licenses, graph and budgets. |
| SE-07 D | Organize by capability. Use established language names, narrow visibility, predictable error types and standard formatting. Keep generated files separate and reproducible. Avoid unowned shared utilities. | M checks formatting, generated diff and public surface. H can locate invariant, owner and test from an entry point. |

## Review a new dependency

Record the question, pinned package and source identity. Read implementation, license files, build scripts, default features and failure tests. Separate upstream statements from reproduced results. A license assertion in metadata alone does not clear distribution. Check generated code, bundled assets, native libraries and notices on the actual release graph. If uncertain, use as a reference pending clearance.

Compare adoption, upstream change, an adapter and replacement under the same workload. A fork needs a named maintainer role, patch inventory, upstream tracking and an exit trigger. Require an independent reviewer for a new trust boundary, persistent format, public break or mandatory runtime. Recheck decisions after material changes. Avoid unrelated refactors in the adoption patch.

## Define a failure

For a write, document the authority, precondition, atomic unit, observable result, timeout and safe next action. A lost acknowledgement can mean the write succeeded. Provide a scoped lookup or reconciliation path. Keep diagnostic context at the boundary. Do not expose raw exceptions to consumers. For destructive migrations preserve the original until recovery has been exercised from a separate location.
