# Compare Rune with native controls

For SUR-01 at [gate R](../work.md). Reopens [S1 and S2](interfaces.md) on 18 December 2026. Keep SwiftUI and AppKit as the Mac comparator. Evaluate Rune independently of the OpenCode application. Both shells receive the same fixtures through [API-02](../contract.md). Neither owns persistence or issue behavior.

## Two repositories and a successor

P · The public GitHub repository records name Anomaly's `anomalyco` organization and the default branch `dev` on both projects. Checked HEAD, tags, releases and exact source archives. Times and labels describe snapshots. No maintenance promise follows.

| Reference | Primary evidence | Implication |
| --- | --- | --- |
| RN1 · [Rune](https://github.com/anomalyco/rune/tree/6751b5f0a1494b9456f996237a08401c044f8633), 18 Dec | MIT, copyright 2026 Anomaly. Workspace edition 2024, toolchain 1.99.1, `crates/rune` version 0.0.1. GitHub tag and release lists empty. README describes development snapshots as `rune-ui`. The sparse index at `https://index.crates.io/ru/ne/rune-ui` returned 404 here. | For trials pin the full Git revision and one source URL throughout. No verified registry artifact or stable API. Recheck the code when updating. |
| RN2 · [OpenCode Rune](https://github.com/anomalyco/opencode-rune/tree/015fd9139798e77a7f8a1de9cf5e7d4be256acb8), 16 Dec | MIT, same copyright. Repository archived. HEAD matches [v0.0.0-dev-611](https://github.com/anomalyco/opencode-rune/releases/tag/v0.0.0-dev-611). Release metadata lists Mac, Linux and Windows x64 and arm64 assets including a 203,959,301 byte arm64 DMG. `apps/desktop/src/dialogs/sunset.rs` directs users to OpenCode Dev. | Application distribution, including unrelated features. Its size and upstream speed claims provide no Rune baseline. Keep as a historical implementation reference. |
| RN3 · OpenCode | The [v2.6.3 desktop manifest](https://github.com/anomalyco/opencode/blob/af61279cc079a90a911258eea4d20790a4ad2ac7/packages/desktop/Cargo.toml) pins Rune `3e3d6b32e1c2fa48f766f497515ac61e8abeb7fa`. [Development](https://github.com/anomalyco/opencode/blob/01d3d33f3b64779b9d2ff1c669e18d41205bdcc2/packages/desktop/Cargo.toml) pins `e0f37acc7267c784780ba8839719d49ec5fa2c67`. | The desktop now provides a live reference. Neither version validates RN1. Keep machine integration independent of the desktop implementation. |

P · RN2 pins Rune `d1bc8097ac0fc9231a1e20c6ba032f9107046232`. Its root manifest patches winit, wgpu-hal, sctk-adwaita, parley_engine, naga and the allocator. `crates/session-view` is unpublished and depends on application search, runtime, UI, localization and browser policy. Learn from keyed, timed interaction sequences such as `apps/desktop/scripts/jump-latest.json`. Keep our assertions and independent clients. Avoid its storage, transcript model, binary, artwork and testing policy.

P · The RN1 root manifest now requires **zero downstream patches**. Its first-party window, GPU, text and accessibility crates have replaced much of that external graph. The README still refers to five vendored forks in its publishing section. Architecture notes still describe wgpu fallback. Follow the selected manifest, actual tree and `crates/rune-gpu/src/backend.rs`, which explicitly rejects relying on the old Apple fallback. Review the new platform code directly.

U · During the trial a [follow-up inspection](https://github.com/anomalyco/rune/compare/6751b5f0a1494b9456f996237a08401c044f8633...8c9e94d05c1f9bda9e4e8b6cfd2408638f442ade) found four more commits on dev, including changes to offscreen text work, shaders and table sizing. Keep results tied to RN1. Re-run the same checks before advancing the pin.

## Inspect what ships

X · CPython 3.12.14 `tomllib` counted all `[[package]]` entries in RN1's committed lock (316, including 175 registry and one Git) and RN2's (746, including 640 registry and 41 Git). These include other applications, development features and other targets. Instead resolve two standalone edition-2024 scratch consumers of RN1 by path from its unmodified archive. One enables defaults. The other disables them and requests exactly the following features for a headless interaction trial plus platform adapters.

```text
accessibility desktop-shell text-full virtual-list text-edit cpu-boot
macos-standard-menus metal-backend headless x11
```

X · Rust and Cargo 1.100.1. For each consumer and target run `cargo tree --prefix none --target TARGET -e normal,build`. Count distinct name and version pairs, excluding the scratch root. Inspect source identities separately. These trees had no same-name, same-version collisions. The counts include Rune. Target filtering tests resolution only.

| Target | Defaults | Narrow trial | Registry subset in both |
| --- | ---: | ---: | --- |
| aarch64-apple-darwin | 49 | 39 | bytemuck 1.25.2, raw-window-handle 0.6.2, libc 0.2.191 |
| x86_64-pc-windows-msvc | 49 | 39 | bytemuck and raw-window-handle above |
| x86_64-unknown-linux-gnu | 55 | 44 | Same as Mac |

P · On Mac the trial omits ten packages including media, preview, spelling and WGSL compilation. It still resolves `rune-devtools`, `procwatch`, platform FFI and a GPU stack. Inspect feature flags as well as crate names. `crates/rune-host/src/app/flags.rs` gates development argument handling and ambient timing behavior. Omit tooling and hot reload in shipping builds. Test environment overrides including `RUNE_PERF` and `OTEL_EXPORTER_OTLP_ENDPOINT`. Require no unintended capture, inspection socket or export under [OBS-01](../extensions.md).

I · The three registry manifests each allow MIT. Preserve licenses and copyright notices, including Rune's. Inspect the exact artifact against `THIRD_PARTY_NOTICES.md`, font licenses, cursor attribution and Win32 binding terms. Inventory shaders, linked system libraries and redistributables too. The narrow graph lacks the bundled font defaults. Prove actual face availability, fallback and complex-script coverage. A painted GPU trial also needs appropriate shader archives and the chosen backend. Remeasure that graph separately. No distribution approval follows from a small crate count.

## Isolate editing from presentation

X · Shared Linux 6.18.64 x86_64 GNU on Xeon Platinum 8573C, four CPU-equivalents, 16 GiB cgroup, concurrent compilers. Rust 1.100.1 (`20ddd0171`), Cargo 1.100.1 (`3acc79c0c`). Each scratch root had a fresh target directory, pre-resolved lock and cached dependencies. Ran `CARGO_PROFILE_DEV_DEBUG=0 cargo build --locked --offline` with GNU timeout. Unoptimized dev profile. Python `perf_counter` and child `getrusage` include launch overhead. Peak RSS is the largest observed child high-water mark including wrapper effects. No dedicated LNX or MAC target here.

**Frame trial.** Two jobs. The harness used `Runtime::new`, `text_input`, keyed rows, wheel events, keyboard and accessibility actions. Use the [shared route](comparison.md) at 380 × 680, scales 1 and 2. Include the 100 labels, edit, selection, five revealed labels, S state change, scroll to 090 with Arabic text, density and reset, dark and reduced motion. The trial targets layout and state before any platform drawing. Compile the narrow root through the public Rune API. Each resumed attempt reuses the same target directory. The timeouts can repeat in-progress compiler work, so summing them cannot predict a clean build.

| Build attempt | Wall seconds | Child CPU seconds | Largest child RSS in KiB | Result |
| --- | ---: | ---: | ---: | --- |
| Clean | 180.17 | 105.77 | 406,828 | Capped in dependencies |
| Resume | 240.10 | 307.76 | 886,348 | Capped in dependencies |
| Resume | 156.12 | 220.85 | 1,762,676 | Capped in dependencies |
| Resume | 21.97 | 33.23 | 756,392 | First full build succeeded, upstream warnings including unused imports and dead code |
| Edit | 3.17 | 6.34 | 758,180 | Corrected density and Space variant below |
| Unchanged | 0.17 | 0.17 | 40,196 | Same variant, warm cache |

X · The first pointer-driven route passed at 28 → 20 → 28 points. These heights differed from UX-09. Repeated with the intended **32 → 28 → 32** heights and keyboard assertions. For each input use `frame(0)`, `settle_all()` then `frame(1/60)`. The list contains 100 keyed elements inside a 550 point scroll area. Use the second run in each process for scale 2 and reduced motion. These two conditions are confounded and the latter benefits from warmed caches.

1. Type Draft then append a space and 2 in the focused field. With Share initially absent, Tab twice from capture reached rows 001 and 002. Enter alone left the synthetic focusable button inactive even with key release. Space selected 002 and the five labels became discoverable. RN1's `crates/rune/README.md` Key routing explains this distinction. A follow-up adding `press_on_return()` also passed with Enter. Specify the actual row role and activation policy deliberately.
2. Check the button by accessible name. Refocus capture. S entered text with no status change. Backspace restored the draft. Japanese preedit left the text intact and Commit inserted 仮. Retap 002, press S and verify the element list changes from Todo to In progress. The five tools are labels only.
3. Send 26 wheel events of −100 at (120, 300). Item 090 with مرحبا reached y = 284. Compact and reset changed and restored row height. Change the dark preference and check the environment value. A semantic Click on 090 selected it.

X · The Space variant passed at both scales, then in five further warm processes. Debug executable 104,038,976 bytes, 23,227,850 bytes with `gzip -n -9` verified by round trip, target directory 2,928,050,176 allocated bytes. ELF direct dependencies were libgcc_s, libm, libc and the loader. Dynamic platform facilities and complete installed size remain unmeasured. Python timed launch through exit across both states at median 2.93 s (2.17 to 3.72), total child CPU 14.42 s and peak 56,092 KiB. Compression overlapped part of the trial. In-process median construction through settled frames was 148 / 170 ms and S through settled frames 29 / 32 ms for scales 1 / 2. One S sample reached 201 ms. No p95 inference from five runs. These are unoptimized headless timings without pixels, event loop, GPU presentation, helper or real input devices.

**Editor trial.** One job. A separate consumer depends only on RN1's path `crates/rune-edit` with defaults off. Six normal/build packages including the editor, Rune core, motion, Unicode, text types and libc. The editor compiled after an interrupted clean attempt (180 s cap, 54.34 CPU seconds) and 42.63 s resumed build from cache (16.91 CPU seconds). An unchanged rebuild took 0.147 s. Assertions passed for this sequence.

```rust
use rune_edit::{Ime, TextEdit};
fn main() {
    let mut x = TextEdit::default();
    x.insert_user("Draft");
    x.insert_user(" 2");
    assert_eq!(x.text, "Draft 2");
    x.set_selection(6, 7);
    assert_eq!(x.selected(), "2");
    let s = "مرحبا";
    x.ime(&Ime::Enabled);
    x.ime(&Ime::Preedit(s.into(), Some((s.len(), s.len())), vec![]));
    assert_eq!(x.text, "Draft 2");
    assert_eq!(x.preedit().unwrap().0, s);
    x.ime(&Ime::Commit(s.into()));
    assert_eq!(x.text, "Draft مرحبا");
    assert!(x.preedit().is_none());
    x.undo();
    assert_eq!(x.text, "Draft 2");
    x.redo();
    assert_eq!(x.text, "Draft مرحبا");
    x.ime(&Ime::Preedit("仮".into(), None, vec![]));
    x.ime(&Ime::Disabled);
    assert_eq!(x.preedit().unwrap().0, "仮");
    x.cancel_composition();
    assert!(x.preedit().is_none());
    assert_eq!(x.text, "Draft مرحبا");
    println!("passed");
}
```

X · Initial editor executable 2,167,904 bytes, 621,446 bytes with `gzip -n -9`. ELF `NEEDED` entries were libgcc_s, libc and the system loader. Before the next edit `du -sB1` reported 190,259,200 allocated bytes in the target directory. Twenty further warm process launches through Python `check_output` returned the expected line. Launch through exit median 5.03 ms, range 3.03 to 10.07 ms, combined child CPU 0.084 s and reported peak 11,264 KiB. An added check on preedit `é` with the invalid midpoint cursor (1,1) rebuilt in 2.04 s and observed (0,0). These are disposable input-model measurements. No screen, renderer, system IME, background loop or product code participated.

I · Composition text remained separate through the Disabled signal until explicit cancellation. The adapter must distinguish preedit, commit and cancellation on blur, shortcut and window close. A host reacting to that signal as a committed edit could lose work. Replay real marked text and hardware events on the target before claiming editing parity. The low-level result alone says nothing about the complete window event path.

## Decide the Mac boundary

| Task | SwiftUI and AppKit comparator [NH1](native.md) | RN1 capability and risk | Required observation on the same Mac |
| --- | --- | --- | --- |
| Capture and edit | System text controls, with NSTextView for marked text and selection where needed | `rune-window/src/macos/view_ime.rs` implements NSTextInputClient. `rune-edit/src/input.rs` mutates the text model. The adapter must convert UTF-16 ranges, bytes and screen coordinates correctly. | Test Japanese candidate placement across displays, dead keys, Arabic selection, combining marks, emoji, undo, paste and Return while composing. Letters must not fire list commands. |
| Select and reveal | Native roles and focus, explicit semantics for custom tabs and tools | `rune-a11y/src/macos/node/text.rs` converts text ranges. `rune-host/src/a11y_host/macos.rs` installs Mac accessibility. Rune exposes roles, labels, assistive actions and incremental tree changes. | VoiceOver must traverse the list, announce the changed status once, reach previously offscreen rows and return focus after closing. Test keyboard-only traversal, modal containment and Switch Control. |
| Manage windows | AppKit windows, responder chain and menus around SwiftUI content | `rune-window/src/macos/{app,window}.rs` uses NSMenu and NSWindow. Custom views still own response routing. | Restore two compact windows, close versus quit, drag, zoom, title controls, tab detach, menu validation, quick capture collision and denied access. |
| Adapt and recover | Automatic system defaults still require testing after custom styles | `Runtime` and keyed elements support appearance changes. More ownership of layout, fallback fonts, driver failure and presentation. | Change contrast, text size, accent, reduced motion and density in place, reset and revisit. Verify scale, no clipped focus, graphics failure and draft preservation. |

P · Paths above start under RN1's `crates/`. Its Mac window tests cover IME substitution and dictation. Accessibility text tests cover selection reentry and visual lines. They were read only. Windows UI Automation, Linux AT-SPI2, platform keyboard and clipboard adapters, Android and iOS bridges and web DOM mirroring each require their own input, packaging and assistive technology evidence. Desktop target trees establish no new support. Keep semantic web controls as the browser comparator. Treat `rune bundle` as a packaging candidate subject to independent signing, helper launch and notarization checks.

D · R's Mac owner runs both implementations against the same recorded fake process, settings and [budgets](../budgets.md). Switch to Rune only if all interaction, licensing, isolation, fallback and distribution gates pass and it fixes a demonstrated baseline failure or reduces measured whole-shell cost or duplicated platform work enough to justify maintaining the bridges. Require review of direct unsafe platform bindings and an upstream path for defects. Preserve the native comparator on a tie. Block W5 if neither passes. A renderer change replaces views, platform glue and their build graph while leaving command fixtures, storage, engine process and user data intact.

U · Mac SDK, device, signed packages and assistive technology were unavailable. Cold and warm release builds, actual installed bytes, GPU behavior, memory at rest and peak under scrolling, wakeups, input-to-paint, visual scaling, theme reset fidelity and platform fallback remain open for both candidates. No result here satisfies R or the release performance claims.
