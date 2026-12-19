# Optional access and publication

Compare `af33b6b7de923be8a8c6e313f5ac2ca1070dbd2e` with this change on Linux. Use [the original scoped writer](../access-closure.md), [machine v1](../../../contracts/machine/v1/README.md) and [publication](../../../integrations/publication/README.md). No public shape, stored data, dependency or default capability changed. Keep the [GitHub intent ledger](../../../integrations/github/README.md) separate. A local receipt cannot prove a remote effect.

1. **Fix the consent limit first.** A plugin had its own packet writer. Two valid 256 KiB replies filled the disclosed 512 KiB budget before charging the outbound hello and selection. The [process fixture](../../../integrations/powers/src/scenarios.rs) accepted this exchange on the baseline. Shared [transport accounting](../../../integrations/powers/src/transport.rs) now rejects it. The [profile](../../../integrations/powers/src/broker.rs) determines frame, aggregate and lifetime limits for disclosure and enforcement. Plugin process supervision and per-edit confirmation remain separate.
2. **Keep one read per decision.** Selection approval keeps the exact row it checked. A concurrent edit outside the selected range returns stale. The writer still checks revision, eligibility and cancellation in the transaction. Successful replies move their content. The broker tracks committed operation IDs instead of a second receipt cache. SQLite owns effects and receipts. An uncertain write still requires confirmed absence and the same intent before one retry.
3. **Count once per refresh.** The [client](../../../integrations/publication/src/client.rs) uses the same generation-bound view for count, provenance and badge intent. This removes the target dispatch enum and repeated settings, journal and count queries without a cache. A permit can overlap an edit or revocation. Dispatch still verifies the workspace generation, independent journal, grant and clock. In the [workflow fixture](../../../integrations/publication/tests/workflow.rs) a second controller stopped refresh during permit acquisition. Only the initial count was published, with no unresolved send.

## Matched checks

For each tree, instrument entry to `broker::target` and `publication::read` with one counter per method. Run the named Rust tests separately with `--nocapture` and remove instrumentation before timing. No issue or grant text is needed. These are whole-scenario call counts.

| Scenario | Read | Baseline | Revised |
| --- | --- | ---: | ---: |
| `selection_edits_retain_hidden_text_and_expired_sessions_cannot_write` | target | 5 | 4 |
| `badge_is_separate_counts_plan_and_coalesces_at_verified_sync` | issue.count | 5 | 4 |
| Same workflow | workspace.settings | 10 | 9 |
| Same workflow | changes.list | 1 | 1 |

Follow [Powers checks](../../../integrations/powers/CHECKS.md) and run `cargo test --locked -p formola-github -p formola-publication --features https`. With Rust 1.100.1, the remote-enabled Powers suite passed 27 tests including loopback TLS and the approved Python SDK. GitHub passed 27 synthetic tests and publication passed 20. The independent PTY controller, machine schema and locked Python MCP 1.26 and Node client 2.4.0 probes passed. The deliberately incorrect consumer exited 42. Copy the updated `scenarios.rs` into a disposable baseline checkout to repeat the failing aggregate plugin control with `cargo test --locked -p formola-powers --lib plugin_rechecks_binary_and_never_infers_write_access`.

## Cost checks

Build both CLIs with `cargo build --locked -p formola-cli --features powers` and the fixture with `cargo build --locked -p formola-store --example store_perf`. Use one job, `CARGO_INCREMENTAL=0` and `CARGO_PROFILE_DEV_DEBUG=0`. The shared four-core quota, warm OS cache, debug executables and synthetic tmpfs stores are diagnostic conditions. The optional binary grew from 11,145,632 to 11,160,520 bytes. Release distribution, charged process-group memory, real providers and [disabled paths](../machines.md) retain their existing gates.

Run [grant_cost.py](../../../contracts/extensions/probes/grant_cost.py) with the revised CLI, generator, `S 6` and baseline CLI. Alternate the CLI arguments over four fresh 100-issue stores. All 28 granted reviews returned inside five seconds with matching receipts. Per binary, 14 elapsed times in ms give minimum, median and maximum of 3.643, 19.041, 37.191 before and 3.721, 10.911, 19.235 after. Peak supervisor high-water marks were 8360 and 8340 KiB. The small sample and varying contention preclude a speed claim.

[measure.py](../../../contracts/extensions/probes/measure.py) alternated both binaries in three runs, reversing the starting order in run two. Each column pools 300 warm launches and 600 denied calls. The sensitivity check repeated this with `taskset -c 1` on both processes. Values are median / nearest-rank p95 / maximum in ms.

| Linux check | Baseline | Revised |
| --- | --- | --- |
| Launch to catalog | 4.563 / 19.378 / 203.537 | 4.308 / 19.104 / 31.904 |
| Denied read | 0.094 / 0.503 / 27.024 | 0.093 / 0.688 / 131.109 |
| Denied read on one CPU | 0.052 / 0.364 / 24.871 | 0.051 / 0.502 / 20.840 |

The higher denied-read tail warrants a target-host repeat. To distinguish computation from delay, use the same single-CPU trial with 16 measured calls following 10 warmups and bracket each exchange with Linux process CPU clocks for client and peer. In 1,600 calls per binary, peer p95 CPU was 126 → 124 µs while elapsed p95 rose from 263 to 418 µs. The longest revised exchange used 197 µs combined CPU in 24.94 ms elapsed. Waiting dominated that sample. Attribution of the tail remains uncertain. Keep the original release tests.
