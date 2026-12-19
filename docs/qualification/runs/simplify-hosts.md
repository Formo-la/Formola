# Native helper simplification

Baseline `af33b6b7de923be8a8c6e313f5ac2ca1070dbd2e`. This isolated comparison used CLI source tree `d32066ddb6908ae499e22bc5d4a94d63af876f55` and Swift source tree `a9e21ace29a4cbe1a654bd81f77ddd04d34be923`. Scope covers the [Swift host](../../../apps/mac/README.md) and [offline executable](../../../apps/cli/README.md). The [public schema](../../../contracts/local/v2/schema.json), default dependency graph and on-disk formats stay unchanged.

## Operation paths

- Setup, import, restore and verification stay explicit one-shot registry operations. The registry checks local file ownership and resolves a workspace ID. File transfers keep their own deadlines. Streaming export still takes a snapshot, reads bounded chunks in order and closes on failure.
- After hello, create, edit and organize use local v2 through the same `Workspace::call`. Rust validates intent, authority and revision, commits SQLite and returns a receipt. Swift checks that receipt. List, search, filter, count and history use Rust query projections, preserve opaque cursors and never hydrate a second workspace in Swift. Reopen checks identity before receipt reconciliation. Optional replication keeps its own custody worker outside these pipes.
- Input, preview, Undo preparation and recovery now share the existing [session](../../../apps/cli/src/session.rs). The prior helper reopened the registry and SQLite for every one. A warm input → Enter → preview → draft read previously required five additional processes including submission and acknowledgment. Now it starts zero. Cross-process clients keep all three standalone trusted commands.
- Swift submits only the issue, incarnation, reviewed generation and op for a commit. [Rust](../../../crates/formola-store/src/draft.rs) reads the exact intent, holds the private lease through the authority transaction and checks the receipt against the intent. The previous separate read and resend could race a replacement. A confirmed rejection can clear only a still-matching pending intent with no matching receipt. A failed acknowledgment after commit reports an unknown outcome. Swift preserves the generated operation ID even if the private file was replaced before the directory sync failed. Preserve the op and reconcile, including after a lost reply.

The cost is a separate four-action packet parser, a launch option and shared session frame accounting. Net production change was +121 lines. The Linux release executable grew from 5,174,200 to 5,182,416 bytes, or 2,123,620 to 2,127,060 gzip bytes at level 9. The compiled Swift probe grew from 984,280 to 994,064 bytes. `cargo tree --locked -p formola-cli -e normal,build` matched after normalizing the checkout prefix. [Ordinary v2](../../../apps/cli/README.md#connect-a-private-child) never opts in via input. The verified parent owns both pipes. Local OS access retains the same authority as the one-shot CLI. No listener, copied draft cache or second transaction engine was added.

## Matched consumer

Shared x86_64 Linux, Xeon Platinum 8573C, four-CPU quota, Swift 6.2.3, Rust 1.100.1. Use only disposable private directories. From each checkout build `cargo build --locked --release -p formola-cli -p formola-store --bin formola --example store_perf`. Use [the seed-41 harness](../../../tools/runtime.py) once to populate an empty private directory with `run(home, "M", 1)`. The 10,000 issue fixture SHA-256 is `6d7987f17f011b28fa6ff7e06b9511c0dc1f75fca4f9a477cd4abf41413cd7fe`. With `FORMOLA_HOME` set to this directory run `formola workspace backup "$SYNTHETIC_BACKUP" --json` to a new absolute path. Compile the same [consumer](../../../apps/mac/Benchmarks/Drafts.swift) against each checkout's host.

```sh
swiftc -j1 -O -swift-version 6 apps/mac/Sources/FormolaProcess/*.swift "$PROBE_SOURCE" -o "$PROBE"
"$PROBE" "$HELPER" "$SYNTHETIC_BACKUP" > "$OUTPUT"
```

Each run restores a fresh identity, adds one issue, warms ten edits and measures 200. The timer includes Swift encode, transport, Rust, applicable durable writes and Swift decode. Commit includes arm, authority receipt and private acknowledgment. Status sampling before Markdown preview is excluded. Each step checks content, then a new session checks the final revision, text and settled recovery generation. Restore and initial connection are outside these warm samples.

The early single-issue debug-helper probe saw lower median latency on all four paths. Maximum input and read times worsened from 29,397 and 34,063 µs to 60,286 and 43,558 µs. The release pairs below use the M fixture with actual SQLite and checkpoint sync on the shared Linux overlay. The harness seeded on temporary memory-backed storage before the backup.

Nearest-rank microseconds for p50 / p95 / maximum. A used the baseline. B used the changed adapter. Runs alternated AB, BA and AB.

| Pair and build | Input | Enter | Preview | Read |
| --- | --- | --- | --- | --- |
| 1 A | 23,954 / 71,050 / 138,656 | 63,957 / 185,839 / 317,077 | 14,823 / 37,962 / 101,719 | 13,486 / 56,230 / 94,523 |
| 1 B | 11,334 / 39,808 / 172,424 | 37,039 / 99,476 / 208,011 | 1,460 / 8,140 / 189,448 | 2,110 / 8,755 / 80,554 |
| 2 A | 19,403 / 41,012 / 161,521 | 48,866 / 89,093 / 149,547 | 11,763 / 26,159 / 64,603 | 12,300 / 23,526 / 45,998 |
| 2 B | 11,065 / 26,635 / 45,887 | 32,779 / 77,605 / 110,980 | 2,234 / 8,867 / 35,761 | 2,111 / 9,509 / 22,090 |
| 3 A | 29,544 / 100,125 / 284,833 | 76,187 / 238,532 / 398,656 | 17,914 / 61,644 / 139,760 | 17,278 / 61,675 / 173,465 |
| 3 B | 14,768 / 41,580 / 86,230 | 41,193 / 124,921 / 199,823 | 2,313 / 12,957 / 25,658 | 2,397 / 11,742 / 28,703 |
| All A | 23,421 / 73,277 / 284,833 | 59,844 / 186,160 / 398,656 | 13,982 / 47,951 / 139,760 | 13,807 / 51,158 / 173,465 |
| All B | 12,358 / 34,601 / 172,424 | 36,831 / 95,310 / 208,011 | 2,064 / 9,731 / 189,448 | 2,231 / 10,398 / 80,554 |

All four p95s fell in each pair. Median CPU consumed by the probe and reaped children per run including restore fell from 27.06 s to 14.51 s. Peak preview time worsened and pair 1 also had a slower maximum input. Enter p95 in pair 3 exceeded 100 ms before rendering. Variation exceeded 10% on this busy host. Keep the visible receipt gate open until repeated on isolated reference hardware with the complete client. The decision rests on removing repeated process launches and the dispatch race, supported by lower matched costs.

## Checks

Build the debug fixtures with `cargo build --locked -p formola-cli -p formola-store --bin formola --example independent`. All eight `cargo test --locked -p formola-cli` cases passed, along with CLI rustfmt, Clippy on all CLI targets with warnings denied, `python3 tools/check.py`, `python3 tests/headless.py`, `python3 tests/qualification.py` and all 30 Swift tests with the real disposable worker and relay. The baseline Swift run passed 26 and skipped the optional worker until attached. The first added error fixture needed an explicit Swift `try` around its rethrowing assertion. The complete rerun skipped zero.

An unchanged baseline Swift client completed 210 edits and verified recovery against the revised release helper over ordinary stdio and standalone commands. The old executable rejected the new launch option with status 2. Always bundle matching builds.

The [driver](../../../tests/native.py) checks ordinary-session denial, pre-hello and mixed-envelope refusal, no new advertised method, explicit launch, malformed fields and standalone agreement. [Real sessions and fault peers](../../../apps/mac/Tests/SessionTests/HostTests.swift) cover stale generations, unchanged rejection, racing receipts, later input surviving acknowledgment, composition, grouped history and a mismatched commit revision. Independent review caught two recovery regressions. The corrected tests require both private phases to retain a generated op on `storage/unknown`, preserve the ordinary v2 typed error and clear a rejected `op_reused` intent without changing the head, original local text or base after another writer committed a different patch. Run the driver with `TEST_SYNC_WORKER` and `TEST_SYNC_RELAY` set to the disposable worker and isolated local relay to include custody.

Linux headless evidence cannot qualify the signed macOS helper, Keychain, power loss, display latency or installed-device budgets. [Original limits](../../genesis/budgets.md) still apply.
