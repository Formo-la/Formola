# Can a key survive disconnection?

A number enters branch names as soon as someone starts work. Deferring allocation until upload would leave the first offline branch without a stable key. The decisions below inform [DATA-06 and DATA-02](../storage.md). All behavior remains subject to implementation tests.

## Compare allocators

| Candidate | Consequences | Decision |
| --- | --- | --- |
| One increasing counter per local database | Small keys and easy transaction recovery within one authority. Two uncoordinated copies can both commit the same next number. | Adopt until first enrollment only. |
| Reserve a finite block on pairing | Cheap contiguous keys until exhaustion. The owner can be unavailable for the entire disconnection. Reuse after apparent expiry risks colliding with pending work. | Reject temporal leases and mandatory online renewal. |
| Increment by eight from a device slot | Cheap arithmetic. Eight limits simultaneous admissions. A ninth installation can still reuse a removed device's lane. | Reject slot reuse and any allocator that derives identity from the current roster index. |
| Assign each new writer a permanent sequence of disjoint blocks | The owner allocates one serial at admission. Clients derive further blocks offline. Numbers grow, with gaps and no global ordering. | Adopt provisionally. Test restoration, client precision, key width and branch names before accepting enrollment. |
| Show a random short suffix on every creation | Avoids an allocator but changes the designed everyday identifier. Short random draws can collide even with honest clients. | Retain a UUID for identity and a visibly separate prefix only on a new fork. |

I. A finite numeric alphabet cannot support unlimited offline creations. Permanent disjoint grants trade density for independence. For diagonal `t`, consecutive block indices run from `t(t+1)/2` through `t(t+1)/2 + t`. The next diagonal starts exactly one higher. Within a diagonal the writer serial selects one position, which also determines the writer's block number. Multiplying by 100 and adding a one-based offset preserves disjointness. This argument requires one uninterrupted allocation history for each serial. An old database with copied writer state defeats that premise.

## Exercise the boundary

X · 2026-12-18. Can writers cross block boundaries without another allocation? How quickly does a key widen? Can copying a counter reproduce a key? The following arithmetic check ran via `python3 -` in isolation.

```python
L = (1<<63)-1
def key(h,d,q):
    b,r = divmod(q,100)
    t = d+b
    n = h + 100*(t*(t+1)//2 + d) + r + 1
    if n>L:
        raise OverflowError
    return n
v = [key(128,d,q) for d in range(16) for q in range(10001)]
print(len(v), len(set(v)), min(v), max(v))
assert all(key(128,d,q)<key(128,d,q+1) for d in range(16) for q in range(10000))
print([key(128,d,q) for d,q in [(0,0),(0,99),(0,100),(1,0),(2,0),(0,99999)]])
print(key(L-1,0,0),key(128,0,0)==key(128,0,0))
try: key(L-1,0,1)
except OverflowError: print("exhausted")
else: raise AssertionError
```

Observed 160,016 distinct values from 160,016 allocations over 16 successive writer identities, range 129 to 668,629. Monotonicity held within each serial. The sample vector was `[129,228,229,329,629,49950228]`. The near-limit result was 9223372036854775807, copying the inputs repeated the key and the next allocation raised overflow. The 100,000th owner key already needs eight digits here. Include those widths in the UI study. Python uses arbitrary precision. This is no evidence of crash safety, native overflow checks, cross-device integration, fork prevention or actual clock behavior.

## Check the primitives

P. Retrieved on 2026-12-18 with `curl -fsSL`. Inspect named sections, with SHA-256 prefixes identifying mutable source snapshots. These sources establish individual behaviors. The allocator, limits, dates and policy are Formola decisions.

| ID | Source and inspected section | Implication |
| --- | --- | --- |
| MD1 | [SQLite 3.55.0 VDBE](https://raw.githubusercontent.com/sqlite/sqlite/version-3.55.0/src/vdbe.c) `b4823464696e07`, OP_NewRowid and AUTOINCREMENT. [PostgreSQL 18 CREATE SEQUENCE](https://raw.githubusercontent.com/postgres/postgres/REL_18_STABLE/doc/src/sgml/ref/create_sequence.sgml) `f3376aad492278`, INCREMENT, NO CYCLE and cache examples | SQLite row allocation has local exhaustion behavior. PostgreSQL documents gaps, reservation and noncycling sequences. Neither coordinates disconnected databases. Use an explicit counter and a separate unique constraint. |
| MD2 | [Rust 1.100.1 checked integers](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/core/src/num/int_macros.rs) `0aa8988a810b21`, checked_add and checked_mul. [ECMAScript](https://raw.githubusercontent.com/tc39/ecma262/main/spec.html) `0c9227807bab4e`, Number.MAX_SAFE_INTEGER | Rust exposes checked arithmetic. ECMAScript Number cannot distinguish all signed 64-bit integers. Reject overflow in Rust and round trip decimal text across clients. |
| MD3 | [IndexedDB](https://raw.githubusercontent.com/w3c/IndexedDB/main/index.bs) `98ca68a462e3ae`, key types and transaction scheduling | Overlapping readwrite scopes serialize. Include allocator metadata in every create. Test actual browser eviction, tab suspension and stale backup separately. |
| MD4 | [HTML](https://raw.githubusercontent.com/whatwg/html/main/source) `103359a96ef8d8`, dates, number of days in month, date inputs | Gregorian calendar components and valid date strings support a date-only value. Use four-digit years and validate again in Rust. Reject 2026-02-29, accept 2028-02-29 and round trip in UTC-12 and UTC+14. |

U and F. Require paired restart and deliberate stale-copy tests before accepting DATA-06 for synchronized writers. Existing [SQLite and IndexedDB research](platform.md) supports the transaction choice. It does not verify the new allocator or guarantee detection of complete device rollback.
