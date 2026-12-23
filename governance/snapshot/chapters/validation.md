# Verify a change

Start with the behavior at risk and the fastest way to disprove the claim. Keep the check near the owning package. Use [Rust](rust.md) or [TypeScript](typescript.md) checks only where applicable. All gates here are specifications. B means binding and D a default. M identifies machine evidence and H review evidence.

| ID and scope | Requirement and reason | Evidence needed to merge |
| --- | --- | --- |
| QA-01 B, integration owner | Determine affected consumers transitively. A selective run must never conceal untested shared behavior. | M expected jobs and actual results for the integration revision. H inspect trigger and exception changes. |
| QA-02 B, behavior owner | For features and workflows under UI-04, exercise the [same journey](interaction.md#journey-before-implementation) before construction and on the integrated product. Test outcomes and failure boundaries. Preserve failed cases so another contributor can reproduce them. | M named tests, inputs, seeds, exit status and sanitized failure trace. H compare the steps, including any help from the test, with the original requirement. |
| QA-03 B, dependency owner | Pin the build environment and inspect source, license obligations and maintenance before adding or upgrading dependencies. Avoid hidden distribution and support obligations. | M lock and graph diff, policy checks and shipped inventory. H review rights, notices, maintenance risk and exit cost. |
| QA-04 D, CI owner | Make clean runs reproducible. Cache only replaceable inputs so a hit cannot certify correctness. | M matched key, tool versions, restore cost and clean rerun evidence. H inspect isolation and invalidation. |
| QA-05 B, interface owner | Check published behavior in both directions before changing a contract. A compatible shape can still change meaning. | M prior and current fixtures, consumer and migration tests. H contract diff and transition or rollback plan. |
| QA-06 B, performance owner | Price the whole user journey and ordinary development. Compare equivalent runs and separate proposals from measurements to avoid fictitious improvements. | M raw samples and environment manifest against active budgets. H review tradeoffs, regression diagnosis and changes to thresholds. |
| QA-07 B, boundary owners | Before adopting a host or automation boundary, prove conformance through independent consumers and a deliberately failing case. Graph checks alone cannot detect copied behavior. | M demonstrate the intended failure on an invalid edge and a divergent outcome, then rerun the valid cases. H trace both implementations to the semantic authority and compare equivalent user journeys. |

## Prove a boundary

Use data fixtures with stable version, initial state, principal, intent, expected decision, observable effects and forbidden effects. Cover the supported compatibility window, competing updates, expiry, denial, cancellation and missing receipts. Include one consumer outside the primary shell. Require an invalid example to fail for the intended reason. Verify the failure reaches the aggregate result. Inspect resolved build and runtime closures separately, including conditional and generated edges. A clean dependency graph cannot prove a second policy is absent inside a permitted module. Review the implementation of each decision and the provenance of each result. Recheck the affected path when extending an existing consumer. For a consequential boundary change, have an independent reviewer trace the combined result and try a counterexample.

For recovery, give different failures identical display text or change the language while holding the response fixed. Assert the next action, retained intent and effect count. A refusal and a lost reply can both say "Save failed" yet only one rules out a commit. Prefer an existing journey with a controlled peer over a list of forbidden words in source.

For a new presentation foundation, compare the same task, build mode, workload, host and measurement endpoints. Record tooling, samples and failures. A simulated renderer cannot prove platform input behavior or assistive access. Require direct host checks before support claims. Keep an unavailable target pending rather than ranking unlike evidence.

## Route feedback

| Lane | Entry and required outcome |
| --- | --- |
| Local | Run formatter check, type or compile check, scoped lint and affected behavior tests first. Reproduce a reported failure before the fix where feasible. Record absent services, skips and platform limits. |
| Pull request | Require policy and graph checks, formatting, lint, types, build and targeted tests across the affected closure. Include public examples, relevant license and lock checks, deterministic size gates and interface fixtures. Include human review of changed language, accessibility, authority, privacy or irreversible effects. |
| Integration | Before merging, run dependent packages against the merged candidate. Require real target builds, inter-process, migration, recovery, performance and user journey checks when those boundaries change. Use disposable local services with synthetic data. Test an intended release package on each promised platform before shipping. |
| Scheduled and release | Run a full clean matrix, updated advisory data, deeper load and failure tests, and a baseline comparison. Track resource drift on a reference runner. A material failure blocks affected releases and goes to an owner. Move reproducible regressions into the fastest suitable lane. |

Derive changed inputs from the merge base. Use both old and new dependency graphs to cover removals and moves. Traverse reverse dependencies, including generators, schema consumers, fixtures, runtime clients and platform packaging outside the language package graph. Map generated outputs back to inputs. Check both minimal and enabled builds. A change to a shared contract triggers every supported producer and consumer even if the changed file has no imports.

Treat a shared lockfile, root manifest, compiler pin, shared configuration, workflow, dependency map or rule revision as a full affected ecosystem check. Unknown ownership, missing merge base or a broken selector requires the full matrix. Pure prose can take a documented fast path after verifying that contracts, generated inputs and examples are untouched. Always check links and editorial policy for changed documents. Require one aggregate result that compares the planned job set with successes for the same revision. Failure, cancellation, missing jobs or unexplained skips cannot satisfy it. Test the selector with deleted modules, changed contracts, platform files and independent leaves.

## Design checks that fail usefully

- Ask whether the check could pass while the promised route is missing. Keep required work inside the exercise. For example, a test that presses Send now can deliver a report even if scheduling is broken. To verify scheduled delivery, use the ordinary scheduling controls, advance a controlled clock and check receipt without sending manually. State what the fixture supplied and limit the claim to what ran.
- Start with an observable postcondition. For example, replay a request after losing its response and assert the recorded result and number of durable changes. Avoid tests that only restate a wrapper's implementation.
- Use independent oracles. A serialization round trip can preserve a shared bug. Add hand-reviewed fixtures from another consumer. Check old readers with new writers, new readers with old writers, defaults, unknown fields, unsupported required versions and ordering. Exercise downgrade refusal before writes.
- Use generated sequences where ordering matters. Give a seed, a shrinking strategy and an invariant. Inject failures on each side of a commit or remote acknowledgement. Test cancellation while queued and after partial progress. Force concurrency with barriers instead of sleeps. Exercise permission loss during work and check for retained drafts and unintended effects.
- Replay migrations from immutable, representative prior data. Interrupt the upgrade, reopen and compare counts and semantic checksums. Restore backups into a clean target. Stress with bounded clients, queue sizes, memory and duration. Stop on resource limits or broken invariants. Keep the smallest failing trace.
- Treat intermittent failures as unresolved evidence. Save the first failure and record subsequent attempts separately. A disruptive flaky case needs an owner, deadline, risk review and replacement signal before any temporary isolation.

No percentage or test count substitutes for a credible failure case. Agents must never remove a failing test, lower a gate, inflate a budget or redefine acceptance to turn a check green. A legitimate change requires the original failure, updated rationale and evidence, a reviewed rule or parameter change and approval by the responsible owner. Keep comparable history.

## Pin inputs and review outputs

Pin compiler and tool versions, target SDKs, package manager, lockfiles, CI image digest or recorded provider image revision and third-party actions by reviewed commit. Include dependency checksums or immutable source revisions. Verify locked installs. Flag new executable install scripts, native libraries, duplicate major versions and feature changes. Reject unknown sources or licensing until resolved. For releases, compare actual binaries, static dependencies, bundled assets and fonts against a license inventory. Keep required license texts, attribution, notices, source offers and modifications with distributions as applicable. A license scanner cannot establish rights alone.

Use a reviewed license allowlist and current advisory snapshot with a recorded revision and freshness limit. Refresh independently of dependency changes. A failed refresh beyond the limit leaves the gate incomplete. Document any exception by package, version, rationale, owner and expiry. Keep development tools out of runtime distributions.

Cache verified public dependency downloads first. Include cache schema, trust domain, OS, architecture, tool and lock digests in keys. Include target, profile, feature set, SDK, linker, build flags, generator and relevant source hashes in any compiled-output key. Recompute on changes. Do not restore private material into untrusted jobs. Never cache secrets or user data. Separate trusted writers and release builds. Prefer a cold restart to accepting an ambiguous compiled match. On any restore verify the inputs again, execute checks and compare costs with a miss. Do not treat an exact key as a passing test.

## Apply checks to Rust

These commands are proposals. Run from a future workspace root with a named member, the tools below installed and a reviewed policy file. Use a locally available immutable baseline revision for a published library. Omit the baseline comparison until one exists. Test supported features explicitly. A blanket all-features run can combine unsupported choices.

```sh
cargo fmt --all -- --check
cargo check --locked -p "$package" --all-targets
cargo clippy --locked -p "$package" --all-targets -- -D warnings
cargo test --locked -p "$package"
cargo deny check
cargo semver-checks --package "$package" --baseline-rev "$baseline" --default-features
```

Apply the graph checks in RS-03 separately. Repeat tests on the declared minimum toolchain and run release tests for arithmetic and optimization-sensitive behavior. Library examples must compile. Run each environment-dependent example on its supported target. Use fixture consumers as the authoritative compatibility check alongside API diagnostics. Apply the TypeScript chapter's strict checks and Effect review to every first-party TypeScript package, including tools.

## Measure comparable work

Each profile names a reference machine, build, dataset, cache state, workload, start and end signals, sample count, statistic, tolerance and failure response. Record clock source, OS image, free disk, dependencies, features, job count, power mode, background load and raw observations. Use monotonic elapsed time on one clock. Measure end-to-end work at the initiating observer. Account for failed or timed-out trials. Pair changes against a known baseline, alternate order and isolate cold starts. Report medians and tails for enough repeated trials. Report ranges for expensive small samples.

Count transferred, installed and required runtime bytes separately. Measure memory across child processes, CPU during idle and sustained work, wakeups, redraws and energy where available. Distinguish package downloads, compilation, linking, checking, tests, waiting for runners and critical path. Sum parallel jobs for resource consumption. Measure elapsed time along the critical path. A changed device, workload or toolchain needs a bridge run before declaring an improvement.

Example for a changed boundary. Trace one ordinary edit through invalidation, recompilation, regeneration and jobs. Include indirect consumers, repeated work across triggers and machine time spent on canceled attempts. A faster wall clock can hide an expensive fan-out. Consider a negative fixture in an existing check before adding a gate. For example, change a source default without updating its binding, then prove the affected lane runs and rejects it. Share a result only across equivalent inputs and trust boundaries. Compare counts of calls, rows or bytes for repeated work alongside timings.

## Evidence register

Primary sources inspected 2026-12-13. These inform tool selection. Project profiles specify thresholds within the obligations above.

| ID | Source and finding | Decision |
| --- | --- | --- |
| V1 | Cargo 0.101.0 [CI workflow](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/.github/workflows/main.yml) runs on pull requests and merge groups, separating style, targets, MSRV and an aggregate job that checks its dependencies. [Test command](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/commands/cargo-test.md) distinguishes test threads, build jobs and doctests. | Reuse the aggregate pattern. Add explicit selector verification. Use the standard test harness until measured scheduling overhead justifies a different runner. |
| V2 | Rust 1.100.1 [rustfmt CI example](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/src/tools/rustfmt/README.md), [Clippy CI example](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/src/tools/clippy/README.md) specify formatter checks and lint severity. | Adopt the pinned components. Review newly introduced lints on upgrade. |
| V3 | [cargo-deny 0.22.3](https://static.crates.io/crates/cargo-deny/cargo-deny-0.22.3.crate), [registry](https://index.crates.io/ca/rg/cargo-deny), Dec 3, Rust 1.95 minimum. Inspected manifest, both license files, template, license gathering and configuration tests. License matching uses declared terms or text evidence with configurable confidence. | Adopt as a separate Rust development tool for licenses, source policy, advisories and bans. Keep manual notice review and a dated advisory database. |
| V4 | [cargo-semver-checks 0.52.0](https://static.crates.io/crates/cargo-semver-checks/cargo-semver-checks-0.52.0.crate), [registry](https://index.crates.io/ca/rg/cargo-semver-checks), Dec 2, Rust 1.93 minimum. Inspected manifest, both licenses, README, release checks and test module. Its default feature selection skips some features. Rustdoc JSON can change. | Use alongside consumers for released Rust APIs. Pin with the compiler and validate the pair on upgrade. It cannot decide semantic compatibility. |
| V5 | GitHub [cache action v6.1.0](https://raw.githubusercontent.com/actions/cache/v6.1.0/README.md), [restore implementation](https://raw.githubusercontent.com/actions/cache/v6.1.0/src/restoreImpl.ts), [tests](https://raw.githubusercontent.com/actions/cache/v6.1.0/__tests__/restoreImpl.test.ts), [MIT license](https://raw.githubusercontent.com/actions/cache/v6.1.0/LICENSE), [cache scopes](https://raw.githubusercontent.com/github/docs/main/content/actions/reference/workflows-and-actions/dependency-caching.md) snapshot SHA-256 prefix 2b3c4ea0. Prefix restores differ from exact hits. Pull request workflows can read base caches. | Reference for CI systems with scoped caches. Use only if the CI provider and restore economics justify it. |

V3 and V4 are MIT or Apache-2.0 tools. Their development use requires no application linkage. Check their dependency notices before redistributing binaries. Inspected archives downloaded with `curl -sSL` and unpacked with `tar -xzf`. Ran `sha256sum deny semver` against the local archives and matched registry checksums. No upstream tests or proposed CI jobs ran for this chapter.
