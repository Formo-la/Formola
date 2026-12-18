# Systems qualification

**Hold the systems layer for production interface implementation.** A local, synthetic client can use the [integration contract](handoff.md). The initial resource failure has a demonstrated structural fix and the first long trace completed. Remaining engineering work includes the high browser memory and latency, enrolled replication and key lifecycle, incomplete client bridges, cold OpenCode discovery, cross-host compatibility and release measurements. Do not ask an interface owner to implement those semantics. No public service, provider connection, real enrollment, distribution or deployment is approved.

## Evidence map

The starting private revision was [fd4e1fc](https://github.com/Formo-la/Formola/commit/fd4e1fcf1cb9074270fff9e1212dea0a56473bf3). Keep the [Genesis 3.0.0 profile](../genesis/README.md), [Bible 4.0.0 lock](../../governance/bible.lock), [work assignments](../genesis/work.md), [original budgets](../genesis/budgets.md) and [claim register](../genesis/claims.md). The [previous implementation results](../systems/results.md) and archived samples describe earlier builds. They are useful controls. No original sample has been replaced.

| Question | Review and falsification |
| --- | --- |
| Which requirements apply and what can be claimed? | [Status by requirement, parity decision and release claim](trace.md) |
| What can a future client actually call? | [Build, fixtures, contracts, observation, cancellation, recovery and disabled actions](handoff.md) |
| Can independent clients reach consistent decisions? | [Domain review and Rust examples](domain.md), [independent process oracle](../../tests/qualification.py), [local storage](storage.md) |
| What happened at 100, 10,000 and 100,000 issues? | [Performance record](performance.md), [workload](../../tests/capacity.py), [concurrency](../../tests/stress.py) |
| What crosses a host boundary? | [Swift, browser, Effect and generated bindings](hosts.md), [host observations](host-runs.json) |
| What is actually encrypted and replay-safe? | [Replica contract](../../crates/formola-sync/README.md), [device trials](../../crates/formola-sync/src/e2e.rs) |
| Which external effects are possible? | [Grant, provider and OpenCode review](machines.md), [client samples](machine-samples.json), [relay, account and publication review](services.md) |
| Can expensive or unsafe regressions pass a green summary? | [Build and CI review](ci.md), [aggregate verifier](../../tools/required.py), [negative controls](../../tools/ci_test.py) |

## Trust and verification

The independent domain, client, service, machine, replication and build reviews used separate source trees. A second storage review checked the new schema and incomplete scans, with small independent SQL cases. All used synthetic inputs. Tests sharing the same reducer can agree on the same mistake. Cross-checks therefore included fixed expected keys, priorities, status totals, causality, exact operation sets, an independently written Python caller, the Swift codec, Chromium and independent client and protocol controls. Local simulator success cannot establish provider authorization, hardware behavior, billing or cryptographic certification.

* A forged pending payload could preserve its op ID. Sending and full verification now require the accepted event and its actor, device and workspace. Deletion, reordering and out-of-band delegation or enrollment changes trip a separate non-repairable dirty state. Touched checksum faults stop further writes on that handle. Preserve the original database on damage. Only a trusted backup or a verified authority may reestablish state.
* Privilege boundaries are explicit. The local OS user has file and process rights outside the broker. Stop cuts off new mediated effects. It cannot undo completed side effects, independent credentials or retained output. Keep irreversible provider operations in an uncertain state after ambiguous responses and verify before replay. Published material can outlive withdrawal.
* The [dependency graph](ci.md) retains the optional network and cryptography stacks outside the 55-package default CLI closure. RustSec, lock integrity, duplicate versions, licenses and dependency-change controls were checked independently. A supplemental local scan compared the five npm locks, 209 names and 233 version pairs against the [GitHub-reviewed advisory snapshot](https://github.com/github/advisory-database/commit/0d2b908f502cd2bdf95aff69a68a116fdc3d9b9d). The archive SHA-256 was `e47d3808c67653970d1b150e10202b5c80569c4db07c3e7806f310b0f04cada7`. No match appeared in 11,126 non-withdrawn npm affected records using explicit versions and introduced, fixed, last-affected and limit boundaries. The supplemental Python version comparison is approximate for npm prereleases. It is a bounded snapshot screen. Recheck current advisories, including unreviewed reports and platform tools, before distribution.
* Remaining **external** prerequisites include dedicated LNX and MAC hardware, Safari, Apple signing and notarization, provider scopes and authentic accounts, a separately authorized pilot with operator and billing evidence, and independent security and rights review. Treat incomplete code, failed measurements, missing clocks and unavailable host adapters as engineering holds even if provider access later becomes available.
