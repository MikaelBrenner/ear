# Wave 00 — Toolchain Bootstrap & Runnable Tauri v2 Shell

- **Wave ID:** `W0`
- **Status:** `pending`
- **Depends On:** None
- **Started:** —
- **Completed:** —
- **Commit:** —

## Goal & Scope Boundaries
- **Goal:** Install/verify the Rust stable toolchain and Tauri prerequisites, resolve `src-tauri/Cargo.lock`, confirm `src-tauri` builds and passes tests/clippy cleanly, wire the System Tray + Main Window + hidden HUD Window lifecycle, and verify end-to-end typed IPC (`health_check`) in the running Tauri v2 app.
- **Explicitly Out of Scope for This Wave:** SQLite storage (`W1`), audio capture (`W2`), native OS hotkey hooks or `tauri-nspanel` native panel bindings (`W3`), BYOK providers (`W4`), and enabling `local-whisper`/`local-parakeet` ML Cargo features (`W5`).

## Subtasks & File Touchpoints
- [ ] **W0-T1:** Install/verify Rust stable toolchain & Tauri prerequisites
  - Check `rustc --version`, `cargo --version`, `rustup component list --installed` (`clippy`, `rustfmt`).
  - On Windows: install via `winget install Rustlang.Rustup` (or prompt user if elevation/shell refresh is needed) and confirm Visual Studio 2022 MSVC linker works.
  - Update `tracker/STATE.md` Host Environment Snapshot once installed.
- [ ] **W0-T2:** Resolve `Cargo.lock` and verify `src-tauri` compiles with zero errors
  - Files: `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/**/*.rs`
  - Adjust crate versions if needed to match latest compatible Tauri v2 crates, verify `cargo check`, `cargo test`, and `cargo clippy --all-targets`.
- [ ] **W0-T3:** Wire System Tray menu, Main Window close-to-tray behavior, and hidden HUD window bootstrap
  - Files: `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`
  - System tray items: `Open Ear`, `Toggle HUD Preview`, `Quit`.
  - Closing the Main Window hides it rather than terminating the app; Tray `Quit` exits cleanly.
- [ ] **W0-T4:** Verify end-to-end typed IPC `health_check` between React UI and Rust
  - Files: `src/lib/tauri.ts`, `src/windows/main/MainApp.tsx`, `src/windows/hud/HudApp.tsx`
  - Confirm `health_check` displays real Rust backend version, OS platform, and enabled features in the Main Window status pill, while keeping mock fallback working under `bun run dev`.

## Verification Commands
```bash
bun run typecheck
bun run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
bun run tracker:check
```

---

## Completion & Verification Report *(Fill in Phase 4 — `update state`)*
- **Shipped:**
- **Verification Results:**
- **Decisions / Deviations:**
- **Handoff Notes for Next Wave:**
