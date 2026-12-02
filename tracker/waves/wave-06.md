# Wave 06 — Modes Studio, App Auto-Activation & Vocabulary/Replacements UI

- **Wave ID:** `W6`
- **Status:** `done`
- **Depends On:** `W4`
- **Started:** 2026-12-02
- **Completed:** 2026-12-02
- **Commit:** `408302f527306a700ba4552ae7cb290b91114c11`

## Goal & Scope Boundaries
- **Goal:** Build the complete customization studio for Modes (built-in + custom + JSON import/export), App Auto-Activation rules (backend resolution + running-app picker), Custom Vocabulary, and Deterministic Text Replacements with live regex testing and CSV/JSON import/export.
- **Explicitly Out of Scope for This Wave:** History Explorer / audio playback / reprocessing / telemetry UI (`W7`), full onboarding/settings/packaging (`W8`), and all Deferred/Skipped PRD features (no URL/window-title regex auto-activation).

## Subtasks & File Touchpoints
- [x] **W6-T1:** Build Modes Studio UI (list, create, edit, duplicate, delete, JSON import/export)
  - Files: `src-tauri/src/commands/storage.rs`, `src-tauri/src/lib.rs`, `src/lib/tauri.ts`, `src/windows/main/ModesApp.tsx`, `src/windows/main/MainApp.tsx`
  - Add `export_mode_json` and `import_mode_json` Tauri IPC commands + browser mocks.
  - Render `ModesApp` when `activeSection === "modes"`: browse built-in and custom Modes, create/duplicate/edit/delete custom Modes, configure Voice Model (local Whisper/Parakeet or configured STT provider + language + translate), LLM Model or None, system prompt, email tone, context toggles (`useActiveApp`, `useSelectedText`), and JSON import/export.
- [x] **W6-T2:** Wire App-Based Auto-Activation rules into PipelineOrchestrator and build rule picker UI
  - Files: `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/windows.rs`, `src-tauri/src/platform/macos.rs`, `src-tauri/src/commands/platform.rs`, `src-tauri/src/pipeline/mod.rs`, `src-tauri/src/commands/dictation.rs`, `src-tauri/src/lib.rs`, `src/lib/tauri.ts`, `src/windows/main/ModesApp.tsx`
  - Implement `ContextReader::running_apps()` on Windows (`EnumWindows` + process stem) and macOS (`NSWorkspace.runningApplications` Regular apps + bundle ID) and expose `list_running_apps`.
  - Resolve matching Mode by `activation_rules` (`app_id` case-insensitive match against `ActiveAppInfo.app_id`) in `PipelineOrchestrator` / `start_recording_impl` when recording starts (unless user pinned/overrode Mode mid-recording).
  - Add running-app picker + manual app-ID rule add/remove inside `ModesApp`.
- [x] **W6-T3:** Build Custom Vocabulary & Text Replacements UI with live regex tester and CSV/JSON import/export
  - Files: `src-tauri/src/commands/storage.rs`, `src-tauri/src/lib.rs`, `src/lib/tauri.ts`, `src/windows/main/VocabularyApp.tsx`, `src/windows/main/MainApp.tsx`
  - Add `preview_replacements(text, rules)` IPC command using `postprocess::apply_replacements` + identical JS/Rust regex-safe browser mock.
  - Render `VocabularyApp` when `activeSection === "vocabulary"`: manage vocabulary terms (add/edit/delete + CSV/JSON import/export) and ordered replacement rules (add/edit/reorder/toggle/delete, `isRegex`, `caseSensitive`, `wholeWord`, live tester via `previewReplacements`, and CSV/JSON import/export).

## Parallelization Plan
- **Group A (backend platform/pipeline/IPC):** `W6-T2` (`platform/`, `pipeline/`, `commands/dictation.rs`, `commands/platform.rs`) and `W6-T1`/`W6-T3` IPC additions (`commands/storage.rs`, `lib.rs`).
- **Group B (frontend UI):** `src/lib/tauri.ts`, `src/windows/main/ModesApp.tsx`, `src/windows/main/VocabularyApp.tsx`, `src/windows/main/MainApp.tsx`.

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
- Unit tests verify Mode JSON export/import normalization, App Auto-Activation matching + default fallback + mid-recording override, `preview_replacements`, and Windows `running_apps` smoke.
- Browser smoke verifies Modes Studio CRUD/import/export/activation rules and Vocabulary/Replacements CRUD/reorder/live-tester/CSV-JSON flows with zero console errors.

---

## Completion & Verification Report
- **Shipped:**
  - `ContextReader::running_apps` on Windows (`EnumWindows`, visible top-level windows sorted/deduplicated excluding self) and macOS (`NSWorkspace.runningApplications` Regular apps excluding self) + `list_running_apps` IPC command (`src-tauri/src/commands/platform.rs`).
  - App-based auto-activation resolution (`resolve_mode_for_context` in `src-tauri/src/pipeline/mod.rs` wired into `start_recording_impl` before selected-text context reads, with mid-recording override respected and default-mode fallback).
  - Mode JSON import/export (`export_mode_json`, `import_mode_json` forcing `built_in: false` and deduplicating slug IDs) and deterministic replacement preview (`preview_replacements`) in `src-tauri/src/commands/storage.rs`.
  - Frontend `ModesApp.tsx` (Built-in/Custom Modes CRUD, duplicate, delete custom, Voice/LLM config, prompt/tone/context toggles, running-app picker + manual app-ID rules, JSON import/export) and `VocabularyApp.tsx` (Vocabulary CRUD + CSV/JSON import/export, Replacement rules CRUD/reorder/toggle/regex/case/wholeWord, CSV/JSON import/export, live `previewReplacements` tester), both wired in `MainApp.tsx` + synchronized mocks/wrappers in `src/lib/tauri.ts`.
- **Verification Results:**
  - `bun run typecheck`: PASS (`tsc --noEmit && tsc -p tsconfig.node.json --noEmit`).
  - `bun run build`: PASS (`vite build` 1603 modules built cleanly in 2.86s).
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`: PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml`: PASS.
  - `cargo test --manifest-path src-tauri/Cargo.toml`: PASS (`99 passed; 0 failed; 5 ignored`, including auto-activation matching, Mode JSON export/import normalization, and `preview_replacements` regex validation).
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`: PASS (zero warnings).
  - `bun run tracker:check` & `git diff --check`: PASS.
  - Browser smoke test (`http://localhost:1420/`): PASS with **0 console/page errors** covering Modes Studio CRUD/active/duplicate/export/import/delete/running-app picker + manual rule, and Vocabulary/Replacements CRUD/reorder/CSV+JSON import-export/live regex tester/graceful invalid-regex handling.
- **Decisions / Deviations:**
  - Running-app enumeration for `ContextReader::running_apps` uses OS APIs inside `platform/windows.rs` & `platform/macos.rs` without adding extra cross-platform crates; macOS compilation remains verified by `#[cfg(target_os = "macos")]` separation on Windows host.
  - Browser mock preserves `listRunningApps`, `exportModeJson`, `importModeJson`, and `previewReplacements` parity (including invalid-regex error surface) for isolated Vite testing.
- **Handoff Notes for Next Wave (`W7`):**
  - `SqliteHistoryStore` and `HistoryStore` trait in `src-tauri/src/storage/history.rs` already support `search(HistoryQuery)`, `get_by_id`, `delete`, `clear`, `usage_summary`, and `purge_retention` — inspect `storage/history.rs` first when wiring `commands/history.rs` and `DictationExecutor::reprocess`.
