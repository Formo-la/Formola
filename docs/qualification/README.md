# Systems qualification

**Keep production interface work and release gated.** The [continuation](continuation.md) records the new implementation and measurements. Use the [current dispositions](reassessment.md) with the [integration contract](handoff.md) for synthetic offline clients. The browser, Swift host, private recovery and enrolled replica internals have changed. Remaining risks include cold and tail costs, full maintenance operations, live enrollment and custody, provider grants and installed host evidence. The systems owner retains those gaps.

## Evidence map

The starting private revision was [fd4e1fc](https://github.com/Formo-la/Formola/commit/fd4e1fcf1cb9074270fff9e1212dea0a56473bf3). Keep the [Genesis 3.0.0 profile](../genesis/README.md), [Bible 4.0.0 lock](../../governance/bible.lock), [work assignments](../genesis/work.md), [original budgets](../genesis/budgets.md) and [claim register](../genesis/claims.md). The [previous implementation results](../systems/results.md) and archived samples describe earlier builds. They are useful controls. No original sample has been replaced.

| Question | Review and falsification |
| --- | --- |
| Which requirements apply and what can be claimed? | [Historical status](trace.md) and [updated decisions by requirement, parity and claim](reassessment.md) |
| What can a future client actually call? | [Build, fixtures, contracts, observation, cancellation, recovery and disabled actions](handoff.md) |
| Can independent clients reach consistent decisions? | [Domain review and Rust examples](domain.md), [independent process oracle](../../tests/qualification.py), [local storage](storage.md) |
| What happened at 100, 10,000 and 100,000 issues? | [Performance record](performance.md), [workload](../../tests/capacity.py), [concurrency](../../tests/stress.py) |
| What crosses a host boundary? | [Swift, browser, Effect and generated bindings](hosts.md), [host observations](host-runs.json) |
| What is actually encrypted and replay-safe? | [Measured transfers and negative controls](sync.md), [replica contract](../../crates/formola-sync/README.md), [device trials](../../crates/formola-sync/src/e2e.rs) |
| Which external effects are possible? | [Grant, provider and OpenCode review](machines.md), [client samples](machine-samples.json), [relay, account and publication review](services.md) |
| Can expensive or unsafe regressions pass a green summary? | [Build and CI review](ci.md), [aggregate verifier](../../tools/required.py), [negative controls](../../tools/ci_test.py) |

## Trust and verification

The independent domain, client, service, machine, replication and build reviews used separate source trees. A second storage review checked the new schema and incomplete scans, with small independent SQL cases. All used synthetic inputs. Tests sharing the same reducer can agree on the same mistake. Cross-checks therefore included fixed expected keys, priorities, status totals, causality, exact operation sets, an independently written Python caller, the Swift codec, Chromium and independent client and protocol controls. Local simulator success cannot establish provider authorization, hardware behavior, billing or cryptographic certification.

* A forged pending payload could preserve its op ID. Sending and full verification now require the accepted event and its actor, device and workspace. Deletion, reordering and out-of-band delegation or enrollment changes trip a separate non-repairable dirty state. Touched checksum faults stop further writes on that handle. Preserve the original database on damage. Only a trusted backup or a verified authority may reestablish state.
* Privilege boundaries are explicit. The local OS user has file and process rights outside the broker. Stop cuts off new mediated effects. It cannot undo completed side effects, independent credentials or retained output. Keep irreversible provider operations in an uncertain state after ambiguous responses and verify before replay. Published material can outlive withdrawal.
* The [dependency graph](ci.md) retains the optional network and cryptography stacks outside the 55-package default CLI closure. RustSec, lock integrity, duplicate versions, licenses and dependency-change controls were checked independently. A supplemental local scan compared the five npm locks, 209 names and 233 version pairs against the [GitHub-reviewed advisory snapshot](https://github.com/github/advisory-database/commit/0d2b908f502cd2bdf95aff69a68a116fdc3d9b9d). The archive SHA-256 was `e47d3808c67653970d1b150e10202b5c80569c4db07c3e7806f310b0f04cada7`. No match appeared in 11,126 non-withdrawn npm affected records using explicit versions and introduced, fixed, last-affected and limit boundaries. The supplemental Python version comparison is approximate for npm prereleases. It is a bounded snapshot screen. Recheck current advisories, including unreviewed reports and platform tools, before distribution.
* Remaining **external** prerequisites include dedicated LNX and MAC hardware, Safari, Apple signing and notarization, provider scopes and authentic accounts, a separately authorized pilot with operator and billing evidence, and independent security and rights review. Treat incomplete code, failed measurements, missing clocks and unavailable host adapters as engineering holds even if provider access later becomes available.

## First qualification through `22c7b4d`

This section preserves the initial evidence and its decision. The [continuation](continuation.md) supersedes affected findings.

| Revision | Independently checked scope |
| --- | --- |
| [First integrated candidate](https://github.com/Formo-la/Formola/commit/a16856cfd7b321a6666f3f07382a163b0b0ad2df) | [Full miss](https://github.com/Formo-la/Formola/actions/runs/50396689575), all nine lanes, five archives, ten receipts and local sample comparisons. |
| [Final implementation](https://github.com/Formo-la/Formola/commit/6ef54945563507f6fa312b31ec4f9ca4d33f319e) | Compact verification and typed historical links. Compared the old and new replay behavior. Exact sources exercised by locked release and browser probes. |
| [Implementation plus evidence](https://github.com/Formo-la/Formola/commit/604bbbe8609c6a954cfc4c53b60f33e7a1cbf368) | [Full hit](https://github.com/Formo-la/Formola/actions/runs/50399054624) on identical executable inputs. Reverified the plans and digests in an independent checkout. Further documentation records the results. |

The [register](trace.md) separates 80 systems decisions, 122 parity rows, six groups of governing rules and 28 claims. Its 236 assessments include 43 verified slices, 119 partial, eight inadequately verified, five incorrect, two missing, nine externally blocked and 50 outside the non-visual scope. No whole row was graded simulation-only. Local provider simulations are identified as such and receive no production credit. The five incorrect entries include one compatibility criterion and four claim decisions. The two missing entries concern public source and install channels. This distribution is not a readiness score.

The first qualification assigned the following holds to the systems owners.

* **Data and performance.** Use the checked SQLite paths for durable native work. Do not infer complete workspace memory from the helper. The filtered page, distant search, warm launch and build observations vary beyond budget. Full in-memory states, replication checkpoints, large graphs and browser hydration remain costly. Keep [the raw timing series](runs/native.md) and [CI findings](ci.md) attached to further changes.
* **Browser and native hosts.** The real Chromium exercise works without a reachable server. Opening and editing are too expensive at M. Unsupported cross-host drafts, key storage, replica lifecycle, enrollment, durable observation and client bridges remain systems concerns. Do not start the shell to conceal gaps or ask it to implement missing policies.
* **Agents and providers.** Vendor-independent MCP works within the exercised grant. Disable named OpenCode readiness. The same cold failure occurred with a separate control before the server launched. Keep managed remote access, provider authority, recovery and publishing closed beyond the isolated fixtures. Actor, device and OS authority do not substitute for one another.
* **Release.** No current claim, distribution, license grant, account, operational deployment or security certification follows from this review. Keep the reference profiles, renderer and terminal gates, signed platform checks, rights and independent reviews intact. There is no new release or change to Bible or Genesis.
