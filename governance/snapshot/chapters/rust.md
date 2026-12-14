# Keep Rust boundaries small

Use this chapter for Rust changes. Apply [validation](validation.md) to the actual target and supported feature sets. B means binding, D a default. M denotes proposed machine evidence and H human review. The package owner supplies both at integration.

| ID and scope | Requirement and reason | Acceptance evidence |
| --- | --- | --- |
| RS-01 B, libraries | Keep invariants behind constructors and operations. Expose the smallest useful API so callers cannot construct invalid state or inherit a particular shell. | M compile an external consumer against documented entry points and run examples. H inspect the public diff for leaked adapter types, callbacks and accidental mutability. |
| RS-02 B, fallible and unsafe code | Return typed failures for expected input, storage, cancellation and transport errors. Bound allocations, arithmetic and waiting. Isolate and justify any unsafe boundary so a caller can reason about failure and ownership. | M boundary values, malformed input, drop and failure tests in debug and release. H trace error conversion, lifetime and safety obligations at each boundary. |
| RS-03 B, dependency graph | Build each promised minimal consumer independently. Isolate optional costs so another member's dependencies cannot become hidden requirements. | M direct edge policy, resolved graph, locked minimal build, artifact inventory and forbidden dependency report. H justify new build and runtime cost. |
| RS-04 D, toolchain | Pin a tested stable Rust release. Declare the minimum supported Rust version (MSRV) and targets to prevent unannounced compiler upgrades. | M compare effective versions to pin, run minimum and shipping configurations. H approve support and lockfile changes with migration notes. |
| RS-05 D, compile loop | Keep local checks incremental and release tuning separate. Locate the limiting stage before adding compiler flags, caches or an alternative linker. | M report clean, repeated and edited builds with timings and memory. H compare the same target, features and hardware before changing defaults. |

## Design the API

Use lowercase hyphenated package names, snake_case modules, files and functions, UpperCamelCase types and SCREAMING_SNAKE_CASE constants. Let `lib.rs` define the public entry points. Prefer `name.rs` with `name/` for children. Use private modules, then the narrowest useful visibility. Export deliberately, with a reason to stabilize any public trait. Start with functions and concrete types. Add a trait for a real consumer seam with a documented behavioral contract. Split crates at independently consumable APIs, platform dependencies or measured rebuild boundaries. Keep most changes within modules.

Represent distinct identifiers with distinct types. Accept references when borrowing, own data when storing it. Keep parsers and version conversion at the edge. Derive useful traits selectively. Debug output can disclose data. Specify ordering, exhaustiveness, thread safety and feature availability where callers depend on them. Document errors, panic conditions, cancellation, side effects and a compiling example. Explain invariants and surprising constraints in comments. Use the pinned toolchain's rustfmt and Clippy. A local lint exception needs a narrow scope, reason and regression check.

Preserve the original cause where safe through `Error::source`. Map variants to stable external codes at the adapter. A diagnostic string is unsuitable as a machine contract. Treat a broken internal invariant as a defect. Explain why any production `expect` is unreachable for external input. Make cleanup explicit if failure matters, since a destructor cannot return an error. Never block an executor thread on unbounded synchronous work.

Start first-party safe crates with `forbid(unsafe_code)`. If foreign calls require unsafe code, isolate them behind a small safe adapter. Record ownership, alignment, lifetime, threading, ABI and panic boundaries. Review the preconditions at each call and test resource release on all exits. Keep mutable shared state behind a documented synchronization strategy. Reject designs that hold locks across arbitrary callbacks.

## Select builds deliberately

For new virtual workspaces use edition 2024 in members, explicit `resolver = "3"` at the root and a small `default-members` set. Put profiles at the workspace root. Share version constraints where compatible. Keep common dependency features minimal and optional features additive. Maintain a reviewed workspace lockfile. A downstream library consumer will resolve its own graph, so test an independent consumer too. Resolver fallback favors compiler-compatible releases but cannot guarantee a working minimum.

Use `rust-toolchain.toml` with a complete release number, minimal profile, rustfmt, Clippy and the required targets. Inspect `rustc -Vv` and `cargo -V` since a local override can win. Test new stable releases in a separate lane, update the pin with a reviewed lock diff, and rebaseline before accepting a size or timing change. Use nightly diagnostics only in a separate experiment with a dated pin. Keep stable builds reproducible without them.

Proposed shell probes from the future workspace root, with `package` set to a real member and `target` to a supported triple. Repeat with defaults and each shipping feature set, in separate invocations.

```sh
cargo metadata --locked --format-version 1 --filter-platform "$target"
cargo tree --locked -p "$package" --target "$target" --no-default-features -e normal,build
cargo check --locked -p "$package" --target "$target" --no-default-features
cargo build --locked -p "$package" --target "$target" --no-default-features --timings --message-format=json
```

Inspect declared edges including optional, development and build edges with metadata. Inspect activated features with `cargo tree -e features`. A tree approximates a build. Features can unify across members or tests. Verify emitted package IDs, targets and features through Cargo's JSON artifact messages from isolated builds. Separately inspect linked libraries, runtime prerequisites and shipped files. A lockfile contains packages outside the particular executable.

## Reduce iteration time

| Observed cost | First response and stopping condition |
| --- | --- |
| Broad rebuild after one edit | Use package checks for feedback. Keep generated files stable. Give build scripts explicit file and environment inputs via `cargo::rerun-if-changed` and `cargo::rerun-if-env-changed`. Write only generated outputs under `OUT_DIR`. Confirm an unrelated edit avoids regeneration and a real input change triggers it. |
| Long host compilation | Inspect timings, duplicate versions, C builds and procedural macro dependencies. Compare a smaller feature set before replacing a derive. Build scripts and macros run on the host and require the same source review as other executable dependencies. Avoid network or undeclared machine inputs. |
| Many copies of generic code | Keep a typed wrapper and move substantial common work into a concrete function if instance growth dominates. Measure compile time, bytes and throughput before paying for indirection. |
| Slow links or memory pressure | Start with target defaults. Current x86_64 GNU Linux Rust tries LLD through the linker driver. Preserve platform linker, SDK and signing compatibility elsewhere. Lower Cargo jobs and test threads independently before switching tools. Count native child processes too. |
| Size or release speed misses | Begin with dev and release defaults. Compare line tables for dev only if debug information dominates. Preserve a full debug option. Compare release stripping with separate symbols, size optimization and thin LTO one at a time. Fewer codegen units trade parallelism for optimization opportunities. Retain a change only with runtime, build, crash diagnosis and package evidence. |

Prefer local incremental compilation and verified download caches first. Leave shared compiler caching off until repeated uncached units dominate. A compiler cache cannot remove the final system link. Measure restored bytes, invalidation, missed work and a clean comparison before adding infrastructure.

## Evidence register

Primary sources accessed 2026-12-13. Branch snapshots use SHA-256 prefixes of the retrieved files. The rules above are design decisions based on these findings. Tool performance and target compatibility in any adopting project remain unmeasured.

| ID | Source and inspected scope | Finding and consequence |
| --- | --- | --- |
| R1 | [Stable channel](https://raw.githubusercontent.com/rust-lang/rust/stable/src/version), [1.100.1 release notes](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/RELEASES.md), [target table](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/src/doc/rustc/src/platform-support.md), [codegen options](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/src/doc/rustc/src/codegen-options/index.md), [copyright](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/COPYRIGHT) | Stable snapshot 1.100.1, patch dated Nov 27. Tier 1 host tools include x86_64 GNU Linux, arm64 macOS and x64 MSVC. wasm32-unknown-unknown is tier 2 without host tools. LLD defaults are target-specific. MIT or Apache-2.0 with separate third-party terms. |
| R2 | [Cargo source 0.101.0](https://codeload.github.com/rust-lang/cargo/tar.gz/refs/tags/0.101.0), Cargo 1.100 changelog, [profile selection](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/src/workspace/profiles.rs), [profiles](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/profiles.md), [timings](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/timings.md) | Source confirms dev inheritance for tests, incremental disabled in detected CI absent overrides. Release defaults to optimization 3, without cross-crate LTO. Timings show compilation units and concurrency. The internal build layout changed in 1.100. |
| R3 | Same Cargo tag, [workspace](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/workspaces.md), [resolver](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/resolver.md), [features](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/features.md), [build scripts](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/build-scripts.md), [MSRV](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/rust-version.md) | Package selection, version fallback, feature union and rebuild inputs are separate mechanisms. [rustup overrides](https://raw.githubusercontent.com/rust-lang/rustup/main/doc/user-guide/src/overrides.md) ff7de5d3 documents pin precedence. |
| R4 | Cargo 0.101.0 [metadata](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/commands/cargo-metadata.md), [tree](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/commands/cargo-tree.md), [check](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/commands/cargo-check.md), [build](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/commands/cargo-build.md), [external tools](https://raw.githubusercontent.com/rust-lang/cargo/0.101.0/doc/book/src/reference/external-tools.md) | Selection flags, approximate graphs and build messages support separate probes. Check omits final code generation. |
| R5 | [Rust API guidelines](https://raw.githubusercontent.com/rust-lang/api-guidelines/master/src/naming.md) 36b3fcb3, [trait evolution](https://raw.githubusercontent.com/rust-lang/api-guidelines/master/src/future-proofing.md) 467184d9, [core error trait](https://raw.githubusercontent.com/rust-lang/rust/1.100.1/library/core/src/error.rs), [Rust Book generics](https://raw.githubusercontent.com/rust-lang/book/main/src/ch10-01-syntax.md) c88e9d94 | Case conventions, compatibility cost of downstream implementations, source chaining, and monomorphization. Additional build cost depends on actual instantiations. |
| R6 | [sccache 0.21.0](https://static.crates.io/crates/sccache/sccache-0.21.0.crate), Apache-2.0 license, src/compiler/rust.rs argument parsing and tests, [Rust limitations](https://raw.githubusercontent.com/mozilla/sccache/v0.21.0/docs/Rust.md) | Files read by procedural macros, incremental cache behavior and system-link exclusions limit applicability. Defer, with no runtime dependency. |

Research used `curl -sSL`, archive inspection and text searches. Example from a scratch directory with the R2 tarball saved as `cargo`.

```sh
tar -xzf cargo
sed -n '67,97p' cargo-0.101.0/src/workspace/profiles.rs
```

The Rust and Cargo CLIs were absent during inspection. No build, lint, timing or upstream test result is asserted.
