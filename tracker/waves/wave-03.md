# Wave 03 — Platform Layer: Hotkeys, Non-Activating HUD, Context & Auto-Paste

- **Wave ID:** `W3`
- **Status:** `done`
- **Depends On:** `W2`
- **Started:** 2026-12-01
- **Completed:** 2026-12-01
- **Commit:** `67a427b0218dd6467ae77c42bb4964404e15f895`

## Goal & Scope Boundaries
- **Goal:** Implement Windows/macOS native hybrid hotkeys, a non-focus-stealing positioned HUD, bounded active-app/selected-text capture, clipboard-preserving paste, and permission checks with headless state-machine tests.
- **Explicitly Out of Scope for This Wave:** Cloud/local STT or LLM work and end-to-end dictation orchestration (`W4`), local models (`W5`), Mode rule editors/auto-activation (`W6`), History (`W7`), complete onboarding/hotkey recorder/settings UI and installers (`W8`), and all Deferred/Skipped PRD features.

## Subtasks & File Touchpoints
- [x] **W3-T1:** Implement OS-native raw-key hooks and a pure hybrid hotkey state machine
  - Files: `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/hotkeys.rs`, `src-tauri/src/platform/windows.rs`, `src-tauri/src/platform/macos.rs`
  - Windows uses a dedicated `WH_KEYBOARD_LL` thread/message pump; macOS uses a dedicated `CGEventTap` run loop with raw key codes/flags only and tap re-enable handling. Callbacks send compact raw events without blocking.
  - Parse record/cancel/cycle/paste chords, deduplicate key-down repeat, consume only exact configured chords, and never swallow unrelated modifier usage.
  - Pure timestamped transitions cover Toggle, Push-to-Talk, Hybrid tap/hold threshold, repeated down/up, cancel, cycle, and paste actions without an OS hook.
- [x] **W3-T2:** Implement native non-activating overlay control and complete the recording HUD view
  - Files: `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/overlay.rs`, `src-tauri/src/platform/windows.rs`, `src-tauri/src/platform/macos.rs`, `src-tauri/src/pipeline/mod.rs`, `src-tauri/src/commands/platform.rs`, `src-tauri/src/lib.rs`, `src-tauri/tauri.conf.json`, `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/stores/appStore.ts`, `src/windows/hud/HudApp.tsx`, `src/windows/main/MainApp.tsx`
  - Apply `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` and no-activate show/position flags on Windows; configure a floating non-activating `NSPanel` with all-spaces/full-screen behavior on macOS.
  - Track HUD positions per monitor, apply mini/full native sizing, and retain the existing no-focus preview path.
  - HUD renders live bars, elapsed recording time, active Mode switch action, processing/error states, stop/cancel controls, and the second-Escape confirmation above five seconds. Pipeline changes are limited to presentation/state primitives needed by W4.
- [x] **W3-T3:** Implement native active-app and bounded selected-text readers
  - Files: `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/windows.rs`, `src-tauri/src/platform/macos.rs`, `src-tauri/src/platform/clipboard.rs`, `src-tauri/src/domain/mod.rs`
  - Windows reads foreground process/window metadata and UIA `TextPattern` selection; macOS reads frontmost bundle metadata and AX selected text.
  - Clipboard-copy fallback is bounded by 120ms (80ms clipboard-change wait), uses a sentinel/change check, and restores the original snapshot on every exit path. Never log selected text or clipboard contents.
  - Headless tests cover timeout/sentinel/restore decisions and app-ID normalization; explicit native smoke checks require no asserted or recorded user text.
- [x] **W3-T4:** Implement clipboard-preserving paste and native permission services
  - Files: `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/clipboard.rs`, `src-tauri/src/platform/windows.rs`, `src-tauri/src/platform/macos.rs`, `src-tauri/src/domain/mod.rs`, `src-tauri/src/commands/platform.rs`, `src-tauri/src/lib.rs`, `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/windows/main/MainApp.tsx`
  - Snapshot clipboard text/image state, write final output, wait 20ms, send Ctrl+V/Cmd+V to a valid foreground target, then conditionally restore only if the clipboard still contains that output after the configured delay.
  - Expose typed `get_permissions_status` and `request_permission`; Windows reports no Accessibility requirement, while macOS checks/requests Microphone and Accessibility and opens only constant System Settings deep links.
  - Mock-backed tests verify conditional restoration and error cleanup without clipboard hardware; ignored native tests exercise disposable text only.

## Parallelization Plan
- **Group A (pure/shared):** `W3-T1` hotkey parser/state machine and pipeline cancel/timer primitives are independently testable.
- **Group B (native modules):** Windows and macOS implementations can be developed in their respective files behind the same traits; coordinator owns shared trait/DTO edits and integrates both.
- **Group C (UI/integration):** Overlay controller contracts first, then HUD/typed IPC/browser mocks. Context/paste clipboard logic shares snapshot code but no frontend editors.
- **Integration gate:** Coordinator reviews every unsafe/native boundary and runs all tests/gates together. macOS runtime verification remains host-dependent, not a reason to omit matching implementations.

## Verification Commands & Exit Criteria
```bash
bun run typecheck
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
bun run tracker:check
```
- Every command exits `0`; Clippy emits no warnings. Default tests require no global-key capture, focused target app, clipboard, microphone, network, or live credentials.
- Pure tests prove Tap/PTT/Hybrid/Cancel transitions and per-operation clipboard restore decisions. No selected text, clipboard content, or dictation is logged.
- Windows native smoke verifies HUD non-activation/styles, active-app metadata, permission IPC, and disposable clipboard restoration; macOS uses matching cfg-gated implementations but needs a macOS host for runtime verification.
- TypeScript and Rust DTOs remain synchronized in camelCase, browser mocks remain functional, and W2 audio tests continue passing.

---

## Completion & Verification Report
- **Shipped:**
  - Pure `HotkeyEngine` with exact chord parsing/modifiers, left/right tracking, repeat dedupe, Hybrid tap/hold, PTT/Toggle, single-modifier support, idle-Escape pass-through, and synchronized five-second/two-step cancel state.
  - Windows `WH_KEYBOARD_LL` and macOS active `CGEventTap` managers on dedicated threads with bounded action queues, injected-event filtering, no callback mutex/Tauri work, panic containment, clean start/stop/reinstall, and tap timeout recovery.
  - Native HUD controllers: Windows `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` plus no-activate show/topmost calls; macOS `EarHudPanel` with Status level, NonactivatingPanel, all-spaces/full-screen behavior, and main-thread `orderFrontRegardless` lifecycle.
  - Full HUD view with 30Hz bars, elapsed time, active Mode cycling, processing/error states, stop/cancel controls, second-Escape message, and mini/full native sizing. Physical-pixel per-monitor positions are clamped and atomically persisted on hide/resize/shutdown.
  - Windows foreground exe/window metadata and MTA UIA selection with timeouts; macOS NSWorkspace/AX metadata and bounded AX selection. Shared clipboard fallback uses a unique sentinel, 120ms total budget, 80ms poll limit, and guaranteed restoration without logging selected text.
  - Serialized arboard text/image snapshots, conditional delayed restoration, process-wide clipboard locking, macOS main-queue AppKit dispatch, and Windows history/cloud exclusion for Ear-written text. Native Ctrl+V/Cmd+V paste validates external foreground targets and leaves output available on failure.
  - Trait-based AppState hotkey/context/paste/permission ownership, typed permission and HUD/pipeline IPC, browser mocks, permission readiness UI, and macOS microphone permission request/deep links plus `Info.plist` usage description.
  - Implementation commit: `67a427b0218dd6467ae77c42bb4964404e15f895`.
- **Verification Results:**
  - `cargo fmt --check`, `cargo check`, and `cargo clippy --all-targets` — PASS, no warnings.
  - `cargo test` — PASS: 57 passed, 0 failed, 5 ignored; doc-tests pass. Hotkey tests cover all trigger/cancel/consumption paths and overlay tests cover negative-origin/tiny work areas.
  - Explicit real clipboard round trip — PASS; the user's original clipboard was restored. Windows global hook install/unhook/reinstall and active-app shape tests — PASS.
  - Windows native Tauri runtime — PASS: permissions displayed correctly, HUD opened at 640×104, mini/full resizing and Mode cycling persisted through real IPC, and final startup with persisted positions succeeded. HUD live style was `0x8000198` (NOACTIVATE/TOOLWINDOW present).
  - Browser main/HUD mocks — PASS: permissions, Mode cycling, mini/full state, and zero console errors.
  - `bun run typecheck`, `bun run build`, and `git diff --check` — PASS.
  - Apple `aarch64-apple-darwin` type-check of the real `macos.rs`, `hotkeys.rs`, `overlay.rs`, and `clipboard.rs` — PASS with no warnings using a temporary dependency-light crate and `DOCS_RS=1` to skip unrelated native-C build helpers.
  - `bun run tracker:check` — PASS after completion update (4/9 waves, 16/33 tasks done; next W4).
- **Decisions / Deviations:**
  - W3 implements and tests native hotkey managers but deliberately does not activate global hotkeys until W4 has dictation side effects; no recording can be started into an unhandled/no-op pipeline.
  - Full Apple cross-build reaches unrelated native-C prerequisites (Objective-C helpers and bundled SQLite) on Windows. The real Apple source files were instead type-checked in isolation; macOS runtime, TCC prompts, NSPanel behavior, AX/NSPasteboard, and CGEvent delivery still require a macOS host.
  - Native Windows non-activation is implemented and style-verified. Programmatic UIA Invoke moved focus to the HUD during testing, while global-pointer testing is disabled in this environment; physical-click focus behavior is therefore an explicit UI verification boundary, not claimed as fully tested.
  - A brittle WinForms/Notepad paste-injection fixture was removed after desktop focus/readback failures; no production failure was observed, but actual text arrival is not listed as a passing W3 test. Clipboard restoration, SendInput construction, and target validation are implemented and will be exercised by the W4 end-to-end pipeline.
  - Clipboard preservation uses canonical arboard text/image payloads rather than exact multi-format binary fidelity. macOS executes these operations on the main queue. Startup checks permission status before arming the microphone, avoiding an unsolicited TCC prompt.
  - No Deferred/Skipped PRD scope was implemented; provider/network orchestration remains entirely in W4.
- **Handoff Notes for Next Wave:**
  - W4 is unblocked. `AppState` owns all required native traits. Activate hotkeys through `HotkeyActionSink`, persist WAV and pending history before STT, reuse HUD/pipeline events, and keep keyring secrets write-only.
  - Use local HTTP mock servers for every provider and full-loop test; no live API key is required. Preserve the existing permission/HUD APIs and run the complete Rust/frontend/tracker gates before W5.
