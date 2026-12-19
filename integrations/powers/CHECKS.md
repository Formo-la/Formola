# Verification of optional access

Run at the repository root with Rust 1.100.1, Linux, Git 2.47.3, Python 3.12 and Node 24. The live SDK and TLS tests are opt-in because they launch an installed consumer and create a loopback test listener. The foreground terminal test uses a disposable pseudo-terminal. No account, customer data, public endpoints or model calls are needed.

```sh
cargo test --locked -p formola-powers
cargo clippy --locked -p formola-powers --all-features --all-targets -- -D warnings
cargo build --locked -p formola-powers --features remote --example discovery
export FORMOLA_TEST_BRIDGE="$PWD/target/debug/examples/discovery"
probe="$PWD/contracts/extensions/probes"
tmp=$(mktemp -d)
uv venv --python 3.12 "$tmp/sdk"
uv pip install --python "$tmp/sdk/bin/python" -r "$probe/python-3.12.txt"
export PATH="$tmp/sdk/bin:$PATH"
python contracts/machine/v1/check.py
cargo test --locked -p formola-powers --features remote -- --include-ignored
python contracts/extensions/check_mcp.py "$FORMOLA_TEST_BRIDGE"
status=0
python contracts/extensions/check_mcp.py "$FORMOLA_TEST_BRIDGE" --broken || status=$?
test "$status" = 42
cp "$probe"/package*.json "$probe/check_mcp.mjs" "$tmp/"
(cd "$tmp" && npm ci --ignore-scripts --no-audit --no-fund)
node "$tmp/check_mcp.mjs" "$FORMOLA_TEST_BRIDGE"
python "$probe/measure.py" "$FORMOLA_TEST_BRIDGE"
cargo build --locked -p formola-cli --features powers
python "$probe/controller.py" "$PWD/target/debug/formola"
```

Run `bash contracts/extensions/check_opencode.sh "$FORMOLA_TEST_BRIDGE" "$verified_opencode"` separately with Bubblewrap and the pinned OpenCode Linux 2.6.3 binary. The script verifies the digest before launching and compares a Python control with the actual bridge in separate network namespaces. It exits 42 on an empty required listing. Keep OpenCode disabled when this check fails. Stop and remove the private profile after testing. The script cleans up its own temporary home. Remove only the disposable SDK directory created above when done.

For the separate private readiness check run `bash contracts/extensions/check_opencode.sh "$FORMOLA_TEST_BRIDGE" "$verified_opencode" --lease`. Both legs keep one fresh standalone process alive through authenticated listing and then check teardown. A negative run with `/usr/bin/false` in the bridge position must exit 42. The original one-shot gate still applies. See [observed results and limitations](../../docs/qualification/machines.md).

## Recorded checks

The isolated build used the actual Rust protocol, domain, SQLite writer and broker. Fresh synthetic workspaces were used for each case. Test scripts and locks are under [contracts/extensions](../../contracts/extensions/). The raw machine schema SHA-256 is `4130ca9972f8cb5b7d90aa7ed9531d3b1b7e604588283517e639b62c0bbaa2cf`. The response schema is checked independently. Recompute the input digest after intentional changes.

| Evidence | Observation | Scope |
| --- | --- | --- |
| Rust package, remote feature and both opt-in tests | 14 passed in 23.19 s. The incremental build took 52.36 s on the shared VM | Linux debug only |
| Full CLI under a pseudo-terminal | Created a disposable workspace. Approved a named peer, checked machine responses against the schema, moved to In review once, verified replay and a stale read, stopped, read the durable receipt and inspected the persisted issue independently. Applied a separate plugin suggestion after approval and ran a selection-only command in a fresh checkout | `formola-cli --features powers`, development build in 9 min 50 s with a warm Cargo cache under high contention |
| Python mcp 1.26.0 | Catalog, denied fields, approved read, suggestion, explicit independent application, replay and stale read checked against the actual writer | Disposable SDK and supervised socket |
| Node MCP client 2.4.0 and Python mcp 1.26.0 | Both discovery and unauthorized-call probes exited 0 on the full CLI and isolated bridge. A Python consumer ignoring denial triggered the expected failure 42 | Public stdio bridge |
| Pinned OpenCode 2.6.3 | All cold probes empty. Two of three delayed shared listings connected, including the full CLI probe | Readiness unresolved, no model run |
| TLS and synthetic certificate fixtures | Current matching pair exchanged hello and a narrow read. Wrong DNS, revoked client, expired CRL, key substitution and a second trusted leaf failed admission or exchange. Stop ended access. Listener closed after admission | Rustls 0.23.49, TLS 1.3 loopback only |
| Broker and process checks | Duplicate JSON keys, malformed frames, quota exhaustion, replay, stale revisions, denied target, cancellation, expiry, revoked grant, persistent debits, a staged transaction cancelled at the final precommit checkpoint, changed binary, extra plugin messages, diagnostic overflow, worktree collision and Stop tested | Disposable Git repository and executable fixtures |

An initial end-to-end SDK test stalled on local interactive pipes while the no-grant discovery tests passed. A minimal pipe test reproduced the blocked lifecycle. Explicit bounded reads, writes and flushes replaced generic stream copying. The SDK then completed against a temporary store, with exactly one approved edit. Keep that SDK test in the release gate.

## Measurements and limits

In a shared four-CPU VM, one debug discovery build occupied 50,335,528 bytes. Ten process starts to catalog had p50 96.595 ms and p95 152.887 ms. Two hundred warm denied calls had p50 1.745 ms, p95 13.467 ms and maximum 32.738 ms. Peak child RSS was 9,472 KiB. These historical probes used a fresh ungranted profile and nearest-rank percentiles. The [current benchmark](../../contracts/extensions/probes/measure.py) alternates warm launches when supplied two binaries. These observations cover discovery and denial on a contended development host only. They exclude network and tool inference. Recheck release binaries and installed target footprints at W11.

With the full development CLI and Powers enabled, the same ten launch and two hundred denial checks observed a 43,470,848-byte binary and peak child RSS of 9,344 KiB. Catalog p50 and p95 were 35.110 and 170.488 ms. Denial p50 and p95 were 0.934 and 23.905 ms, with a 175.267 ms maximum. This second build omitted the remote feature. These runs cannot isolate binary or latency changes attributable to any individual feature.

Counting unique names and versions with `cargo tree --edges normal --prefix none --format '{p}'` in the isolated Linux package yielded 46 entries including the package itself and 54 with the remote feature. This count excludes build dependencies and other platforms. The optional Node SDK probe installed 13 packages from its separate lock. Consumer dependencies are for verification only. Never redistribute OpenCode or SDK binaries based on these measurements.

Ordinary local use has no network listener. The endpoint cannot ship on managed networks until trust-store integration, revocation operations, isolated device packaging and multi-device ownership verification are demonstrated. Do not claim power-loss recovery, OS-level containment, real suspend behavior, guaranteed termination of detached descendants, reliable cold OpenCode operation or remote credential support from the Linux checks. A command may have independent Git and network credentials. Validate the GitHub callback and external effect reconciliation separately before enabling draft creation.

For a paired quiet-grant diagnostic on Linux, pass 600 as a second argument to [the controller driver](../../contracts/extensions/probes/controller.py). This mode settles for 60 seconds, samples 10 minutes of idle supervision, revokes and inspects the durable receipt. Run the normal driver separately for plugin and command checks. See [the new qualification](../../docs/qualification/machines.md) for scope and results.
