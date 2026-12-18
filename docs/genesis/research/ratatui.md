# Rust terminal candidate

**D · Gate R.** Keep Ratatui and Crossterm as the provisional [SUR-02](interfaces.md) pair for the Linux x86_64 and macOS arm64 trials. Keep drawing, editing buffers and event translation in the terminal shell. Only an ordinary command can request a domain transition. The terminal owner must compare editing and accessibility with OpenTUI before W4. A working pseudo-terminal cannot settle the choice.

## Check the libraries

**P · 18 December 2026.** Read upstream manifests and READMEs, release records, the published source and license files. GitHub `commits/HEAD` and `releases/latest` describe different things. Pin the registry artifacts. The package revisions below come from their `.cargo_vcs_info.json`. SHA-256 prefixes identify locally checked downloads. Each full digest matched its crates.io sparse index entry.

| Upstream | Registry pins and checks | Public surface |
| --- | --- | --- |
| [ratatui/ratatui](https://github.com/ratatui/ratatui/tree/87dd4e3b853bd2edc622112243c00deae1f47590), head 16 December. [Latest release](https://github.com/ratatui/ratatui/releases/tag/ratatui-v0.30.2) 19 June 2026. | [0.30.2](https://index.crates.io/ra/ta/ratatui) `3274ba0a2c5e`, [core 0.1.2](https://index.crates.io/ra/ta/ratatui-core) `cbb175c433c8`, [widgets 0.3.2](https://index.crates.io/ra/ta/ratatui-widgets) `66e3d19bcc91`, [Crossterm backend 0.1.2](https://index.crates.io/ra/ta/ratatui-crossterm) `567584a3b0e6`. [Published revision](https://github.com/ratatui/ratatui/tree/e665c36cb14752a61cd777fbd06dbef8474f2add), MIT, Rust 1.88+. | `ratatui/src/init.rs` exposes fallible setup and restoration. `ratatui-core/src/terminal/render.rs` draws through a Frame, diffs cells, flushes and returns a CompletedFrame. List and Paragraph render text. TestBackend exercises buffers. CrosstermBackend emits terminal commands. |
| [crossterm-rs/crossterm](https://github.com/crossterm-rs/crossterm/tree/cbffe2e24f67fef57c2a2ac4f876a9527a30a0bd), head 11 December. [GitHub release lookup](https://github.com/crossterm-rs/crossterm/releases/tag/0.28) returns 0.28. | [Published 0.29.0](https://index.crates.io/cr/os/crossterm) `d8b9f2e4c67f`, 5 April 2025. [Package revision](https://github.com/crossterm-rs/crossterm/tree/36d95b26a26e64b0f8c12edfe11f410a6d56a812), MIT, Rust 1.63+. Head already declares 1.85 despite the same version field. | `src/event.rs` requires one thread for read and poll, exclusive of EventStream. Use raw mode, opt in to bracketed paste and restore on exit. Upstream lists tested Linux emulators, macOS on Intel and Apple Silicon, Windows Terminal and Console Host. Our Windows x64 target stays deferred. |

**X · Resolve only what builds.** Disposable edition 2024 binary, package `trial` 0.0.0. Both direct dependencies had defaults disabled. Ratatui enabled `crossterm_0_29`, Crossterm enabled `events`, `bracketed-paste` and `windows`. Cargo.lock SHA-256 `ca2038113938bd496ee1a51300e7e09adce00feff8e7367fbc3723bf98acae07` resolved 89 external entries. Compare active graphs separately.

```sh
cargo fetch
cargo tree --frozen -e features -i crossterm
cargo tree --frozen --target x86_64-unknown-linux-gnu -e normal,build \
  --prefix none --no-dedupe --format '{p}::{l}' | grep -v '^trial ' | sort -u
cargo build --release --frozen --jobs 2
```

Unique dependency versions including build tools and procedural macros were 63 for Linux, 62 for `aarch64-apple-darwin` and 57 for `x86_64-pc-windows-msvc`. Only Linux was built. The adapter still activates Crossterm defaults, including derive-more. Unix brings Mio, signal-hook and Rustix. The Windows graph brings crossterm_winapi and winapi. Two Syn majors help compile macros. Transitive notices include Unicode-3.0 for unicode-ident and Zlib for foldhash. Preserve complete MIT copyright and permission notices and review each resolved license, including target and toolchain dependencies, under SUR-04 before distribution.

## Exercise a disposable view

**X.** Shared Linux x86_64 container, Debian 13, kernel 6.18.64, glibc 2.41, Xeon Platinum 8573C, four CPU equivalents and 16 GiB cgroup ceiling. Concurrent builds, no cache flush or CPU isolation. Installed Rust 1.100.1 `20ddd0171` and Cargo 1.100.1 `3acc79c0c` in scratch. Verified rustc, rust-std and cargo xz hashes against the [official distribution manifest](https://static.rust-lang.org/dist/channel-rust-stable.toml) dated 27 November 2026, SHA-256 prefix `5b7037aed743`. Used Python 3.12.14, GNU binutils 2.44 and gzip 1.13.

One process waited in `event::read` and drew the visible rows through List on each event. A Python driver created an 80 × 24 PTY with `TERM=xterm-256color` and C.UTF-8. Check the completed cell rows on a separate pipe after each key. No account, issue logic, storage, subprocess, JavaScript engine or animation.

1. Generate Item 001 to Item 100. Show the Arabic sample “اختبار” separately. Enter Draft one ASCII character at a time in a focused field, append a space and 2. Check Draft 2. Press Return, Down and Space. Require focus, selection and Status, Priority, Start work, Agent, Share in that order.
2. Press lowercase `s` per [UX-05](../design.md). Substitute In progress for Todo on Item 002 in the display only. Press Down 88 times and check each active row through 090 with tools dismissed.
3. Substitute blue for cyan and reset using two test keys. Check footer text and style. Change the PTY dimensions to 40 × 12 then back, signaling SIGWINCH and retaining row 090. Quit. Compare terminal attributes and check the alternate-screen exit sequence. Repeat the path with `NO_COLOR=1` using explicit plain markers.

### Read the observations

**X.** Release profile, default optimization. One discarded warm-up preceded five fresh processes with warm caches and one plain fallback run. Every path passed the checks on 104 reported frames, with 22,682 PTY output bytes per color path and 17,086 plain. The plain run used dash markers, no status glyphs and only reset styles. These are synthetic observations under contention, outside the [budget reference](../budgets.md).

| Measurement | Observed result and limit |
| --- | --- |
| Build before warm-up | Empty target, dependencies present, one release build 273.778 s elapsed. Identical repeat 0.697 s. Python child resource high-water 336,436 KiB is the maximum child, excluding aggregate concurrency. Target tree 122,790,390 apparent bytes after both builds. |
| Linux runtime | ELF 880,064 bytes. A copy with `strip -s` measured 664,224 bytes and 308,867 after `gzip -n -9`. `readelf -d` listed libgcc_s.so.1, libc.so.6 and ld-linux-x86-64.so.2. Highest observed glibc version reference 2.39. No installer or notices counted. Timings used the original ELF. |
| Startup | From just before Popen through seeing Item and 001 in PTY output, including cursor escapes between them, median 30.084 ms, range 17.686 to 38.612 ms. Median to first completed-frame report 30.940 ms. |
| Idle and active | First color process after 1 s settle, then 3 s idle. VmRSS 1,572 KiB at both ends, no pending output and no observable process tick increase. Across five color processes maximum pre-quit VmHWM 1,652 KiB. Through the route each used 1 to 6 combined user and system ticks at 100 Hz. Linux `/proc` samples can miss peaks or sub-tick work. |
| Input | Across 440 individually paced Down keys, Python monotonic write-to-received-buffer-report median 0.199 ms, nearest-rank p95 7.325 ms, max 39.344 ms. Includes PTY, draw, flush, row inspection, scheduling and report pipe. In five additional processes, sending all 88 Down keys in one write reached 090 with every intermediate report verified in median 101.203 ms, range 57.787 to 111.278 ms. |

Disposable evidence SHA-256 prefixes, identifying runs only. Rust source `3e57eb12ebcb`, original ELF `4198ae382a50`, driver `ce76de3b1cdf`, first results `434dde8e20ea`, burst driver `9000630bb1e4`, burst results `a5613f08c9bd`. The source, binaries and traces stay outside the repository. Recreate the workload above and freeze a common harness only for the authorized comparison.

### Test an existing editing primitive

**P and X.** The main probe exercises ASCII append only. In a separate scratch binary, [tui-input 0.15.6](https://github.com/sayanarijit/tui-input/tree/40280e8b891f61c5c1da0dad75b6ca2a667028da) by sayanarijit, MIT, [registry](https://index.crates.io/tu/i-/tui-input) SHA-256 prefix `da8d027d6299`, with defaults off, resolved only unicode-segmentation 1.14.0 and unicode-width 0.2.3, both already present in the trial graph. Used `cargo run --release --frozen -j1` after fetch.

For each of U+0065 plus U+0301, 👩‍💻, 漢 and شَ, start with “Draft ”, insert its code points via `Input::handle`, check `visual_cursor`, move back then forward by one grapheme and delete once. Observed widths were 1, 2, 2 and 1. All four returned to the prefix, then accepted 2. This checks buffer behavior only. For multiline editing, [ratatui-textarea 0.9.5](https://github.com/ratatui/ratatui-textarea/tree/cc146889009bb27d3daa74d328c343b80224adb9) is a separate MIT candidate. Its inspected README and manifest describe selection and undo with compatible Ratatui component ranges. Verify its editing behavior and size before considering it. No editor is selected here.

## Decide at the terminal gate

**I.** A Rust client can wait for input without an animation timer and reuse a grapheme-aware editor. A glyph in a buffer proves little about what someone can read or hear. The test accent proves a controlled state change only. The OpenTUI trials differ in editing, frame scheduling, rendering, output and host load. Do not rank speed, memory or total installation cost from these samples.

**U and F.** Before W4, the terminal owner and independent reviewer must rerun gate R with equal workloads and dependencies disclosed. Require emulator paint, terminal font scaling, bidirectional text, cursor navigation, long paste, composition, screen reader speech, text alternatives, alternate-screen recovery on interruption, actual theme changes and reset. Test both proposed operating systems, all UX-05 layouts and the complete packaged runtime. Prefer OpenTUI if it resolves a demonstrated interaction gap with acceptable distribution, maintenance and accessibility evidence. Otherwise retain this pair only on passing targets. If neither passes, hold that shell and preserve CLI access.
