# Browser transaction request order

Follow-up to the [persistent M comparison](../closure-browser.md). Two independent fresh profiles per build, in table order. Same release Wasm, seeded input, Chromium, measured calls, counts and offline restarts. Classify trials by the SHA-256 of the asset served at startup. The first planned early trial loaded the published client before the disposable change built. It is retained under Published A.

The [published client](../../../apps/web/src/database.ts) reads the registry before queuing count and tail. The disposable variant queued the same count and latest history cursor immediately after the registry request for non-create, non-verification packets. It used the same transaction, original Rust plan, generation checks and receipt conditions. This also schedules work for an absent workspace. The point-read p95 did not improve, so keep the original order.

Median / nearest-rank p95 / maximum / population standard deviation in milliseconds for the last 200 turns. Peak is the maximum sampled process-tree PSS above the blank median.

| Profile | Update | Get | First 50 | Peak MiB |
| --- | --- | --- | --- | ---: |
| Published A | 10.40 / 17.70 / 58.80 / 6.32 | 3.50 / 6.80 / 56.00 / 5.11 | 9.15 / 18.10 / 47.50 / 4.66 | 204.60 |
| Published B | 10.20 / 16.40 / 42.30 / 4.86 | 3.70 / 6.60 / 12.60 / 1.50 | 8.90 / 15.30 / 49.30 / 4.99 | 200.66 |
| Early A | 10.45 / 17.90 / 45.50 / 5.09 | 3.40 / 6.80 / 34.10 / 2.56 | 9.70 / 16.50 / 95.50 / 8.88 | 202.62 |
| Early B | 9.70 / 18.00 / 45.60 / 4.12 | 3.20 / 6.80 / 29.10 / 2.37 | 8.60 / 14.80 / 36.80 / 3.33 | 196.27 |

| Profile | Client SHA-256 | Raw trial file SHA-256 |
| --- | --- | --- |
| Published A | `e2a43d4a530048413c28b21bb5f7d00dccd43a7a9dda33c63de70b325884eec5` | `40a38cac2d8cb14b95c8ed1043adf08603609d3c49d3af95a44f16ec1257da6b` |
| Published B | `e2a43d4a530048413c28b21bb5f7d00dccd43a7a9dda33c63de70b325884eec5` | `9382833deaa9061b72b540517d9746481a9fdff41a78021f0199d7e3bd3f8c72` |
| Early A | `f8ef3f5db79d1974be41246a01a6bfefee983df0ac3330c73b31daa4aebea3e4` | `58ec66b586ecbe0c932bcf657be5689cc4e33d095c7e9dbfb8246296608a3c27` |
| Early B | `f8ef3f5db79d1974be41246a01a6bfefee983df0ac3330c73b31daa4aebea3e4` | `16d69450c27cca0ac8ab00927d6fa91246524dbaa8ea34f644df3f85aef070a1` |

Each line of the [raw observations](../closure-dispatch.jsonl) contains one full trial in the table order, with the first ten warm-ups retained. The corresponding file hash includes the terminating newline.
