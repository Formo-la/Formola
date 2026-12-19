# Integration checks on private main

[Implementation 1fb2de387b572aa6f80f662cdb008b9f12e8be4b](https://github.com/Formo-la/Formola/commit/1fb2de387b572aa6f80f662cdb008b9f12e8be4b) has tree `df7d72b6463b43cd2a2380679d51db6715712a2c`. These observations supplement the [systems decision](../closure.md). The inclusion of an older series preserves its failures. No acceptance threshold changed.

## Two-device verification after explicit unlock

Repeat [the shaped fixture](../closure.md#shaped-catch-up) against this archive with one isolated participant test process per trial. Each trial completed six delta exchanges with HTTP 200, compared 200 bodies, verified local and accepted stores and matched generation and position. Each pair of encrypted totals agreed with the sum of the corresponding simulated HTTP payloads. Times in µs are cumulative. The last append trial overlapped a browser experiment. No TLS, packet loss, production grants, visible feedback or installed native timing is represented.

| 100 edits | First applied | Both applied | Both compared | Encrypted each way, B | Framed out / back, B | HTTP out / back, B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Replace 1 | 467415 | 956928 | 1112617 | 44894 | 46445 / 46848 | 47863 / 47704 |
| Replace 2 | 417432 | 824469 | 945577 | 44894 | 46445 / 46848 | 47863 / 47704 |
| Replace 3 | 407041 | 896365 | 1041563 | 44893 | 46444 / 46847 | 47862 / 47703 |
| Append 1 | 551552 | 1049498 | 1320741 | 96204 | 97755 / 98158 | 99173 / 99014 |
| Append 2 | 518841 | 1060340 | 1203094 | 96207 | 97758 / 98161 | 99176 / 99017 |
| Append 3 | 587389 | 1431329 | 1633657 | 96203 | 97754 / 98157 | 99172 / 99013 |

Replace median / maximum / population SD were 1.042 / 1.113 / 0.068 s. Append recorded 1.321 / 1.634 / 0.182 s. The nearest-rank p95 equals the maximum for both. The 96 KiB ceiling covers the encrypted data column. The earlier slower [concurrent runs](../encrypted-closure.md) stand.

| Development artifact | SHA-256 |
| --- | --- |
| Test process | `9d8ecb3ce356d24548467c5a68a03603fc6f006c23ea60d75a01e27a2f2629aa` |
| Local relay | `e97e536fecc7caca210b1560d49d52fc602d2be6f5c19eae7dc74ddf9ed74e81` |
| Fixture | `2db577e4dfca969e5f430d0ee227ca42fe3c632852e1604691d45e6da714481d` |
| Test module with simulator | `68004c481974000eb7bf530b69e3ddab9fc260e673d4dedbf5ba16a6a72ef52c` |

An independent reader followed all 20 acquisition sites and the Unix regression. A named guard survives to each operation's scope exit. If explicit unlock fails, closing the original descriptor is still the fallback. An inherited descriptor can then delay the next acquisition. The runner trace cannot attribute the original failure to a particular descriptor.

## Browser follow-up

Same seed, on-disk profiles, client boundary and 200 measured turns as the [six uninstrumented M trials](../closure-browser.md#published-build-across-six-profiles). One diagnostic each. Keep these outside that series. The smaller page import overlapped part of the relay test. Runtime changes affect code size and lifetime. Shared-host variation and one observation per variant preclude a causal claim.

| Trial | Update, ms | Get, ms | List, ms | Import / interaction / export peaks, MiB |
| --- | --- | --- | --- | --- |
| 64-row writer | 10.80 / 16.90 / 113.10 / 9.24 | 3.90 / 6.80 / 11.80 / 1.38 | 10.00 / 15.00 / 21.30 / 2.26 | 132.02 / 205.25 / 180.16 |
| Published client with event timing | 10.25 / 18.60 / 40.50 / 4.79 | 3.60 / 7.50 / 49.60 / 3.67 | 10.10 / 16.20 / 37.60 / 3.56 | 131.78 / 203.41 / 190.03 |
| One managed runtime per open client | 15.55 / 36.90 / 238.50 / 18.00 | 5.30 / 13.80 / 72.90 / 6.05 | 13.90 / 30.70 / 52.90 / 7.84 | 130.06 / 197.50 / 161.65 |

Cells give median / p95 / maximum / population SD. Peaks use process-tree PSS above the blank median. Limiting only new base writes in `pack` to 64 rows increased import additions from 345 to 429. Reusing the platform and logger layers with `ManagedRuntime.make` across regular calls and disposing on client close added 1,106 compressed JS bytes. Neither change resolved get latency. Retain the existing layout and per-call scopes.

For the middle run, record monotonic marks around `issue.get` in the synthetic capacity consumer. Add one-shot observers at transaction creation and completion and each get, count, cursor and getAll success. Across 200 warmed calls, 31 exceeded 5 ms. The interval from the registry success event to the count success event measured 1.5 ms median and 2.6 ms p95. It includes callback work and browser scheduling. On the 31 slower calls the same interval had a 2.3 ms median. The largest individual gap, 47 ms, came between the selected record event and transaction completion. Moving count earlier [already failed](dispatch.md). Do not remove cardinality validation or acknowledge a transaction early.

| Trial | Client SHA-256 |
| --- | --- |
| 64 rows | `a0f6e5686fb08171394544d8ed36b3c79eb4f60e704addd21a9de2e602752c2c` |
| Event timing | `e2a43d4a530048413c28b21bb5f7d00dccd43a7a9dda33c63de70b325884eec5` |
| Managed | `0b84564c89efe336e3d139fb53a8022acaf7f5287307ae3cebece9f7e867c022` |

## Fresh CLI check

Use [the feedback probe](../../../tools/feedback.py) with Rust 1.100.1, four jobs, no overrides or compiler wrappers, verified local Cargo downloads, and a separate unmodified Git archive and empty output directory on tmpfs for each pair. Run `cargo check --locked --offline -p formola-cli --timings --message-format=json-render-diagnostics` twice. The archive SHA-256 was `98bfc953b83c331b0b3f55585822723eed40c219739b7b952b7a30e2821d1499`. A workspace interruption stopped the initial fifth attempt during dependency compilation. It supplied no completed duration. The last row uses a fresh extraction and target after recovery.

| Pair | Fresh s | Child CPU s | Sampled tree RSS bytes | Repeat s |
| --- | ---: | ---: | ---: | ---: |
| 1 | 19.477 | 58.89 | 896987136 | 0.121 |
| 2 | 19.598 | 56.35 | 905887744 | 0.238 |
| 3 | 18.075 | 51.14 | 892096512 | 0.126 |
| 4 | 21.091 | 60.97 | 883425280 | 0.207 |
| 5 | 19.074 | 54.15 | 917008384 | 0.149 |

Fresh median / maximum / population SD were 19.477 / 21.091 / 0.974 s. Repeat values were 0.149 / 0.238 / 0.046 s. The maximum equals nearest-rank p95 here. Each first check built 76 artifacts, each repeat rebuilt zero. All pairs passed [the CLI cost checks](../../../tools/cost.py). The earlier 53.745 s median and variable CPU loads preclude inferring a speedup solely from code changes. These samples meet 35 s on shared Linux. The original LNX test and separate clean build, private edit and release checks have their own budgets.

## Hosted replay

[Systems 50433193575](https://github.com/Formo-la/Formola/actions/runs/50433193575) passed all nine lanes on attempt 1 against parent `cb1e6365995dc394eddae7b6b1a9c5420f3cf7f6`. All four groups reported exact download cache hits. First feedback took 27 s, elapsed time 321 s and total allocation 784 s. Peak sampled process-tree RSS was 2,645,266,432 bytes. [Timing checks](../../../tools/cost.py) returned no findings. Keep this single run separate from a matched 30-run distribution.

| Group | Commands | Allocation s | ZIP artifact ID | SHA-256 |
| --- | ---: | ---: | --- | --- |
| Mac | 4 | 76 | 17286558494 | `344a427ccca38bc3f7ba146a0249890158e63d80b2b191ead27a7a7e1158ca5b` |
| Rust | 24 | 192 | 17286738643 | `fa20975a4ad4976b9bfb89f5c1719e4b8bcbe7f03d17ff3832cadd08a68225f9` |
| Web | 10 | 201 | 17287576047 | `86d8ea8c202086dbbc556efeacff8d92f95e5e8fe169f25643e25a2f20dd7be5` |
| Services | 37 | 279 | 17287581309 | `80cae53633027b932855dc1be963cf2d668dee2ef0ed90a796268975af48318d` |
| Unsigned Linux outputs | — | included in Web | 17286528193 | `2d023c6f3c1c6924a5f5d440bc55cb731180c56ac9607ece90a79a69249d1ce5` |

Contracts and aggregate jobs account for the remaining 36 s. Independent replay compared each downloaded ZIP with GitHub's digest, checked all content-addressed JSON filenames, matched input hashes against the exact Git blobs and ran [the aggregate verifier](../../../tools/required.py) on 75 command records. Both unsigned packages matched their producer receipts and all 110 CLI and 116 self-host checksums verified. The remote tree matched 444 local files and 2,035 relative Markdown destinations at the implementation revision. This verifies private source and CI evidence only. It confers no distribution rights.
