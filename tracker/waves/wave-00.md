# Wave 00 — Toolchain Bootstrap & Runnable Tauri v2 Shell

- **Wave ID:** `W0`
- **Status:** `done`
- **Depends On:** None
- **Started:** 2026-12-01
- **Completed:** 2026-12-01
- **Commit:** `dc02ddbc9aa208433e3191f6c2bba7e025e616d7`

## Goal & Scope Boundaries
- **Goal:** Install/verify the Rust stable toolchain and Tauri prerequisites, resolve `src-tauri/Cargo.lock`, confirm `src-tauri` builds and passes tests/clippy cleanly, wire the System Tray + Main Window + hidden HUD Window lifecycle, and verify end-to-end typed IPC (`health_check`) in the running Tauri v2 app.
- **Explicitly Out of Scope for This Wave:** SQLite storage (`W1`), audio capture (`W2`), native OS hotkey hooks or `tauri-nspanel` native panel bindings (`W3`), BYOK providers (`W4`), and enabling `local-whisper`/`local-parakeet` ML Cargo features (`W5`).

## Subtasks & File Touchpoints
- [x] **W0-T1:** Install/verify Rust stable toolchain & Tauri prerequisites
  - Check `rustc --version`, `cargo --version`, `rustup component list --installed` (`clippy`, `rustfmt`).
  - On Windows: install via `winget install Rustlang.Rustup` (or prompt user if elevation/shell refresh is needed) and confirm Visual Studio 2022 MSVC linker works.
  - Update `tracker/STATE.md` Host Environment Snapshot once installed.
- [x] **W0-T2:** Resolve `Cargo.lock` and verify `src-tauri` compiles with zero errors
  - Files: `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/**/*.rs`
  - Adjust crate versions if needed to match latest compatible Tauri v2 crates, verify `cargo check`, `cargo test`, and `cargo clippy --all-targets`.
- [x] **W0-T3:** Wire System Tray menu, Main Window close-to-tray behavior, and hidden HUD window bootstrap
  - Files: `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`
  - System tray items: `Open Ear`, `Toggle HUD Preview`, `Quit`.
  - Closing the Main Window hides it rather than terminating the app; Tray `Quit` exits cleanly.
- [x] **W0-T4:** Verify end-to-end typed IPC `health_check` between React UI and Rust
  - Files: `src/lib/tauri.ts`, `src/windows/main/MainApp.tsx`, `src/windows/hud/HudApp.tsx`
  - Confirm `health_check` displays real Rust backend version, OS platform, and enabled features in the Main Window status pill, while keeping mock fallback working under `bun run dev`.

## Parallelization Plan
- **Group A (coordinator, sequential):** `W0-T1` → `W0-T2` → `W0-T3`; these tasks share the Rust build and `src-tauri/src/lib.rs` lifecycle wiring.
- **Group B (safe to delegate):** `W0-T4` frontend presentation in `src/lib/tauri.ts`, `src/windows/main/MainApp.tsx`, and `src/windows/hud/HudApp.tsx`; integrate only after the backend command contract is confirmed.
- **Integration gate:** Run the complete backend and frontend verification suite together after both groups land; do not mark any task done from a compile-only result when its acceptance criteria require runtime behavior.

## Verification Commands & Exit Criteria
```bash
bun run typecheck
bun run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
bun run tracker:check
```
- Every command exits `0`; Clippy emits no warnings or errors.
- `rustc`, `cargo`, `rustfmt`, and `clippy` resolve on PATH and Cargo locates the MSVC linker.
- A debug Tauri launch creates the tray icon, visible Main window, and initially hidden HUD; `Toggle HUD Preview` changes HUD visibility, Main close hides rather than exits, and tray `Quit` terminates the process.
- The Main window displays `runtime: tauri`, backend version, OS/architecture, and enabled Cargo features; browser development continues to display the typed `browser-mock` fallback.

---

## Completion & Verification Report
- **Shipped:**
  - Installed and verified Rust stable MSVC (`rustc`/`cargo` 1.100.1), `rustfmt`, and `clippy`; resolved and committed `src-tauri/Cargo.lock` with Tauri 2.13.0.
  - Added the required `macos-private-api` Tauri feature, removed the currently unused `chrono` dependency (restored by W1 when needed), and applied `cargo fmt` to the Rust workspace.
  - Implemented the System Tray (`Open Ear`, `Toggle HUD Preview`, `Quit`), left-click reopen, Main close-to-tray, initially hidden HUD, and non-focusing `toggle_hud_preview` IPC in `src-tauri/src/lib.rs` and `src-tauri/src/commands/mod.rs`.
  - Added typed frontend HUD preview IPC and a Desktop Shell card; the Main status panel now reports backend runtime/version/platform/architecture/features. Added health command and camelCase serialization tests.
- **Verification Results:**
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` — PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml` — PASS, no warnings.
  - `cargo test --manifest-path src-tauri/Cargo.toml` — PASS (3 passed, 0 failed; doc-tests pass).
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets` — PASS, no warnings.
  - `bun run typecheck` — PASS. `bun run build` — PASS (Vite production build).
  - Windows debug runtime — PASS: tray created; Main launched visible; HUD launched hidden; typed IPC showed `tauri`, backend `0.1.0`, `windows/x86_64`, `default` features; HUD show/hide worked through both IPC and the real tray menu; Main close hid while the process stayed alive; tray icon reopened Main; tray Quit terminated the process.
  - Browser mock runtime at `http://localhost:1420` — PASS: `browser-mock`, `browser/web`, `mock-ipc` displayed, native-only control disabled gracefully, and no browser console errors.
  - `bun run tracker:check` — PASS after completion update (1/9 waves, 4/33 tasks done).
- **Decisions / Deviations:**
  - Runtime verification was performed on Windows; no macOS host was available. The W0 implementation uses Tauri's cross-platform APIs and introduces no OS-specific code.
  - Tray Quit exited the native Ear process. During outer dev-wrapper teardown, WebView2 logged `Failed to unregister class Chrome_WidgetWin_0` (1412); no Rust panic occurred, and packaged shutdown should be rechecked in W8.
  - No architecture decisions or v1 scope boundaries changed.
- **Handoff Notes for Next Wave:**
  - W0 implementation commit: `dc02ddbc9aa208433e3191f6c2bba7e025e616d7`. The runnable shell, typed health IPC, and locked dependency graph are ready for W1.
  - Create `tracker/waves/wave-01.md` from the template before starting W1. Keep Rust/TypeScript DTOs synchronized, use OS keyring only for secrets, and test storage/config/provider boundaries headlessly.
