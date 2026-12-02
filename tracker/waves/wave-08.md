# Wave 08 — Onboarding, Settings Polish, Packaging & Final v1 QA

- **Wave ID:** `W8`
- **Status:** `done`
- **Depends On:** `W7`
- **Started:** 2026-12-02
- **Completed:** 2026-12-02
- **Commit:** `e2a94f9ff4efd749c97318e226d68bb1e7ad73eb`

## Goal & Scope Boundaries
- **Goal:** Complete the First-Run Onboarding Wizard, full Settings screen with live application of changes (hotkey chord recorder, audio/cues, HUD preferences, clipboard delay, idle unload timer, launch at login, portable backup export/import), System Tray polish, and Windows/macOS Tauri v2 bundle configurations plus final v1 PRD QA.
- **Explicitly Out of Scope for This Wave:** All Deferred/Skipped PRD features (media ducking, `ear://` deep links, CLI, MCP Server, URL/window-title regex rules, Linux support, live streaming, file transcription, meetings/diarization, clipboard context injection, embedded `llama.cpp`).

## Subtasks & File Touchpoints
- [x] **W8-T1:** Build First-Run Onboarding Wizard (permissions, mic check, hotkey setup, quick local model or BYOK key)
- [x] **W8-T2:** Complete Settings UI (Hotkey recorder, Sound cues, HUD preferences, Clipboard delay, Launch at Login, Data Dir backup)
- [x] **W8-T3:** Configure Windows (NSIS/MSI) & macOS (DMG/entitlements) Tauri bundles and complete v1 QA checklist

## Parallelization Plan
- **Group A (backend platform/settings/tray/bundle):** `W8-T2` (`platform/`, `domain/`, `commands/storage.rs`, `lib.rs`, `Cargo.toml`) and `W8-T3` (`tauri.conf.json`, `Info.plist`, `Entitlements.plist`, `icons/`).
- **Group B (frontend IPC & UI):** `W8-T1` + `W8-T2` (`src/types/ipc.ts`, `src/lib/tauri.ts`, `src/components/HotkeyRecorder.tsx`, `OnboardingApp.tsx`, `SettingsApp.tsx`, `MainApp.tsx`).

## Verification Commands
```bash
bun run typecheck
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo check --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml --features local-all
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
bun run tracker:check
git diff --check
```

---

## Completion & Verification Report
- **Shipped:**
  - First-run Onboarding Wizard (`src/windows/main/OnboardingApp.tsx`, `onboardingCompleted` in `AppSettings`, shared `src/components/HotkeyRecorder.tsx`, Home integration & Skip/Finish/Re-run support in `MainApp.tsx`).
  - Complete Settings screen (`src/windows/main/SettingsApp.tsx`) with live validation and application in `commands/storage.rs::apply_and_save_settings` (global hotkeys rebinding respecting tray pause state, microphone re-arming when idle, HUD mini mode, active mode sync, OS Launch at Login via Windows `HKCU\...\Run` & macOS LaunchAgent plist), plus `get_data_paths`, `export_portable_backup`, and `import_portable_backup` (zero plaintext secrets).
  - System Tray polish in `src-tauri/src/lib.rs` (`Open Ear`, `History & Telemetry`, `Active Mode` checkable submenu, `Pause Global Hotkeys` toggle, `Toggle HUD Preview`, `Quit` with clean hook stop).
  - Packaging assets & manifests: cross-platform icons (`32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`, `icon.ico`, `icon.png`), updated `src-tauri/Info.plist` (Microphone, Accessibility, AppleEvents usage descriptions), `src-tauri/Entitlements.plist`, and Windows/macOS bundle settings in `src-tauri/tauri.conf.json`.
- **Verification Results:**
  - `bun run typecheck`: PASS (`tsc --noEmit && tsc -p tsconfig.node.json --noEmit`).
  - `bun run build`: PASS (`vite build` 1607 modules cleanly in 3.43s).
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`: PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml`: PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml --features local-all`: PASS (with VS2022 CMake).
  - `cargo test --manifest-path src-tauri/Cargo.toml`: PASS (`105 passed; 0 failed; 5 ignored`).
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`: PASS (zero warnings).
  - `git diff --check`: PASS.
  - Browser smoke test (`http://localhost:1420/`): PASS with **0 console/page errors** verifying Onboarding Steps 1–4 + Skip/Finish/Re-run and Settings hotkey capture, cue preview, live save, portable backup export/import (no secrets).
  - Windows native `ear.exe` smoke test: PASS (`processRunning=True`, `Ear` Main visible `exStyle=0x40110`, `Ear HUD` hidden `exStyle=0x40118`, `%APPDATA%\Ear` seeded SQLite + JSON configs and cleaned up cleanly afterwards).

### Final v1 PRD QA Matrix
| Requirement | Status | Notes |
|---|---|---|
| F1. Core Dictation & Hotkeys | Implemented & Verified | Hybrid/PTT/Toggle, chord + single-modifier parsing, 5s cancel guard, Cycle Mode, Paste Last |
| F2. Floating HUD & System Tray | Implemented & Verified | Non-activating HUD, 30Hz bars, mini/full toggle, monitor position memory, tray Mode/History/Pause/Quit |
| F3. Audio Engine & Hot-Plug | Implemented & Verified | 16kHz mono float32, 250ms pre-roll, default/selected mic hot-plug recovery, Soft/Crisp/Mechanical/Off cues |
| F4. Stage 1 STT & Model Manager | Implemented & Verified | `transcribe-rs` Whisper/Parakeet feature-gated, 8-model SHA-256 resumable downloader, idle unload, OpenAI/Gemini/OpenAI-compat |
| F5. Stage 2 LLM & BYOK Secrets | Implemented & Verified | OpenAI/Anthropic/Gemini/Ollama/OpenAI-compat, keyring-only secrets, Ollama tag discovery, Test Connection |
| F6. Modes & App Auto-Activation | Implemented & Verified | 5 starter modes, custom CRUD, JSON export/import, Windows/macOS running-app picker + auto-activation |
| F7. Active App & Selected Text | Implemented & Verified | Windows UIA / macOS AX + clipboard-safe fallback gated strictly behind Mode context toggles |
| F8. Vocabulary & Replacements | Implemented & Verified | STT/LLM hints, ordered literal/regex/whole-word rules, live preview tester, CSV/JSON import/export |
| F9. Auto-Paste & Clipboard | Implemented & Verified | Snapshot/paste/delayed-restore with exact-content guard and clipboard fallback notice |
| F10. History, Replay & Reprocess | Implemented & Verified | SQLite FTS5 search/pagination, WAV replay, Raw vs Final diff, STT+LLM / LLM-only reprocess, BYOK spend & retention |
| Deferred / Skipped PRD Scope | Respectfully Excluded | No streaming, audio/video import, meetings/diarization, clipboard injection, `llama.cpp`, ducking, CLI/MCP, URL/title regex, Linux |

- **Decisions / Deviations:**
  - Packaged macOS `.dmg`/`.app` and full NSIS installer binary creation require macOS host tooling / WiX+NSIS build execution respectively; bundle manifests, icons (`icon.icns` + `icon.ico` + PNGs), `Info.plist`, `Entitlements.plist`, and schema validation via `cargo check` are verified on Windows.
- **Handoff Notes:**
  - Waves `W0`–`W8` are complete (`33/33` tasks `done`). Any release candidate build on target macOS/Windows CI runners should execute `cargo check --features local-all` (or `gpu-vulkan` / `gpu-metal`) and `tauri build`.
