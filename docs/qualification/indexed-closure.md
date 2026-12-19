# Browser query index

At `5000037`, the [browser planner](../../crates/formola-web/src/directory.rs) visited the entire issue directory for each ordinary count and built a fresh candidate vector even for the first 50 issues. Its text-count continuation could seek by ID, but a sparse filter still tested unrelated issues. Serializing one changed page also partitioned all the issues again.

## Choice and authority

The [native path](storage.md) demonstrates the useful access patterns. Persisting a cross-product of compound indexes in IndexedDB would increase the number of durable writes and introduce another layout to migrate and verify. A page cache keyed only by the previous query misses on changed filters, an edit or an interleaved consumer. The [Rust index](../../crates/formola-web/src/directory/index.rs) builds B-tree membership lists over checked directory pages. It updates changed issues, keeps the existing page encoding and has no independent authority. The generation contract includes discarding all staged structures on transaction failure. A cold open still loads the directory and builds membership. The operational cost of that choice is measured below.

The [shared Rust reader](../../crates/formola-core/src/read.rs) checks the principal, query and continuation, resolves `me`, defines status order and renders the result. The index addresses filter groups using this selection. It supplies candidate IDs and checked projection counts. Host code transports opaque records. Every actual text match must pass the shared matcher. No cursor supplies trusted subtotals.

## Work by operation

* Life and status partition each membership list. A conflicting deletion can leave a projection in both active and trash. Priority, label, assignee and cycle each have their own ordered ID sets. Null and omitted filters differ. Non-text counts for a single dimension use set lengths. A conjunction checks membership starting with its smallest restrictive set per status. A posting that fills its partition adds no restriction. Exact counts can still require visiting that smallest set. The most recent compound intersection is reused until replacement or mutation.
* Building every recency and key tree eagerly penalized cold loads and retained orders never requested. The final version builds a secondary tree for a membership list on first use, then maintains it on edit. A cold sort can visit a whole requested partition once. Grouped pages skip entire preceding statuses by cardinality. Flat pages merge at most six ordered iterators. Key order uses prefix, decimal number and ID. Recency uses descending sequence then ID.
* The last validated list continuation holds order keys for one window. This permits a seek even if the frame or result limit cut a sparse search short. Losing the hint permits a checked offset replay. Text lists inspect up to 100 candidates in a window. A smaller result set is filtered before pagination under the shared contract. The trigram mask can only rule out a match. Mask collisions and short queries still require authoritative rows.
* Text counts consume 256 candidates per step in ID order. The last exact subtotal and final order key can resume only with the same validated token. A cold continuation recomputes its preceding subtotal, releasing decoded rows between transport groups. Candidate IDs can still grow with that prefix. Advancing to a new generation discards both hints and the compound result.
* Issue keys, parent edges, restore groups and comment owners have direct lookups. Issue history uses its ordered page offsets. The changes feed uses a primary-key range. Parent paths, graph cycles, deletion descendants, complete sibling ordering and a discussion's own comment set can span many records. The adapter requests that closure in transport groups. Exceeding 1,024 keys alone no longer triggers full-workspace fallback. Named misses for indexed issues, comments and history are errors. Physical row and batch limits still apply.
* A calendar boundary change can be blocked by a non-displayed cycle assignment. A displayed assignment supplies a direct witness. Otherwise the adapter checks bounded groups of issue records in strictly increasing order until finding a witness or checking the entire population. The shared reducer still decides whether the change is legal.
* Each durable shard has its own ordered IDs. A one-issue edit updates the old and new memberships and emits just dirty shards in canonical ID order. It no longer scans unrelated issue memberships. Streamed archive inspection and ordinary snapshots build the same projection, including packed history positions.

## Falsification

[Executable checks](../../crates/formola-web/src/directory.rs) compare complete and projected frames, totals, continuation tokens and mutation receipts. The 320-issue fixture exercises grouped and flat order, positive and null cycles, person filters, labels, priorities, UTF-8 search, absent and sparse matches, interleaving, mutation and stale continuation rejection. A differential failure during development exposed an offset being subtracted from a later status after already entering the requested group. Only complete leading groups are now skipped. Another test initially repacked a history built from individual deltas. Reconstructing its actual page boundaries exposed the distinction between absolute history offsets and the physical page-end key. Packed snapshot, streamed archive and single-delta paths are checked independently. Two joined replicas produce a real competing cycle assignment. The directory path must return the same conflict as the complete state and reject duplicate rows or an incomplete witness scan.

The 1,024-issue structural control instruments membership iteration and secondary order construction separately. Single-filter and workspace counts visit zero candidates. Repeating a 50-result list visits at most 55 order keys and rebuilds no order. A two-filter count visits eight narrow candidates and a repeat visits none. A 1,100-comment discussion requests just its owner and the named comments. Long-running timing is deliberately isolated from the deterministic test lane.

## Reproduction

```sh
cargo test --locked -p formola-web --lib
ISSUES=10000 cargo test --locked -p formola-web --release --lib query_cost -- --ignored --nocapture
```

The [probe](../../crates/formola-web/src/directory/cost.rs) uses synthetic fixed-size directory rows and a checked local header. It times loading all 64 pages, then ten untimed calls and 200 individually timed preparations per query. It does not execute the IDB transaction or render responses. These native Linux x86-64 measurements use Rust 1.100.1 and Cargo release optimization. They isolate planner cost. Chromium, complete process memory, S/M/L workspace measurements and the original acceptance budgets remain separate checks.

[Raw observations](indexed-probe.jsonl) contain load microseconds, query arrays in nanoseconds and Linux process peak RSS in KiB where collected. Peak RSS includes constructing the synthetic fixture. The reference is `5000037` with only the probe added. The eager trials used the initial ordered implementation before the grouped continuation correction. The microprobe uses first pages only. The final probe uses on-demand ordering. Its timing boundary omits the calendar command and archive inspection. Some builds ran concurrently in the shared four-CPU environment. Scheduling produced visible long tails. The timings include them. Structural bounds carry more weight here than ratios between individual runs.

Each cell gives median / nearest-rank p95 / maximum / population standard deviation in microseconds for 10,000 synthetic issues. All trials for that variant are pooled.

| Query | Reference | Eager | On demand |
| --- | ---: | ---: | ---: |
| Grouped first page | 3,260.9 / 34,129.3 / 226,766.1 / 17,358.6 | 31.3 / 227.0 / 38,462.8 / 3,335.0 | 31.4 / 231.8 / 37,609.9 / 2,931.9 |
| Flat key order | 20,895.8 / 130,845.0 / 433,948.2 / 56,308.5 | 25.9 / 185.5 / 41,599.6 / 3,226.5 | 25.3 / 104.0 / 36,639.8 / 2,722.9 |
| Open status totals | 1,700.4 / 31,489.6 / 190,085.1 / 15,653.9 | 7.7 / 13.8 / 64,089.1 / 3,344.2 | 7.8 / 10.4 / 4,596.9 / 229.5 |
| Urgent list | 691.9 / 26,070.7 / 236,456.6 / 11,803.5 | 32.4 / 317.1 / 65,821.1 / 4,120.4 | 30.7 / 456.5 / 54,131.5 / 4,474.7 |
| Null assignee, red label, urgent | 477.6 / 24,578.6 / 222,902.2 / 13,486.3 | 12.8 / 40.2 / 52,366.6 / 2,316.7 | 12.8 / 48.8 / 34,724.5 / 2,028.9 |
| Sparse text, mask excludes all | 6,343.8 / 38,499.1 / 266,894.3 / 20,976.8 | 10.5 / 40.7 / 44,494.5 / 2,561.8 | 10.9 / 15.5 / 129,656.1 / 5,417.9 |
| Human key | 119.2 / 10,274.8 / 89,991.4 / 6,316.0 | 2.2 / 2.4 / 12,060.0 / 427.5 | 2.3 / 2.5 / 16,071.2 / 657.7 |

Each line below is a separate process. The last tests cardinality with 100,000 synthetic rows. That check omits real workspaces, history and browser storage.

| Process | Issue count | Cold load, ms | Peak process RSS, MiB |
| --- | ---: | ---: | ---: |
| reference 1 | 10000 | 74.9 | — |
| eager 1 | 10000 | 1,795.8 | — |
| eager 2 | 10000 | 2,098.0 | 18.1 |
| reference 2 | 10000 | 566.5 | 11.2 |
| reference 3 | 10000 | 85.3 | 11.4 |
| eager 3 | 10000 | 612.2 | 18.1 |
| eager 4 | 10000 | 2,577.4 | — |
| lazy 1 | 10000 | 900.2 | — |
| reference 4 | 10000 | 137.7 | 11.3 |
| lazy 2 | 10000 | 1,291.0 | 15.8 |
| lazy 3 | 10000 | 404.3 | 15.9 |
| reference 5 | 10000 | 100.2 | 11.3 |
| lazy 4 | 100000 | 16,091.3 | 119.9 |

At 100,000 issues the native warm grouped list, flat key list and count medians were 34.2, 26.3, 7.9 µs respectively.

At 10,000 rows median load times were 100.2 ms for the reference, 1,946.9 ms for eager ordering and 900.2 ms for on-demand ordering (marked `lazy`). Secondary sort construction in the last variant occurs during the untimed warm-up. These figures expose a higher build cost and greater peak process memory alongside the lower warm query costs. They cannot establish a cold navigation pass. The 100,000-row run is one stress observation, with no corresponding reference or tail inference.
