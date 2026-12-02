# Wave 07 — History Explorer, Audio Playback, Reprocessing & BYOK Telemetry

- **Wave ID:** `W7`
- **Status:** `done`
- **Depends On:** `W5`, `W6`
- **Started:** 2026-12-02
- **Completed:** 2026-12-02
- **Commit:** `78d9bccfe302261275c010eea9100c5a1869c096`

## Goal & Scope Boundaries
- **Goal:** Deliver searchable dictation history (SQLite FTS5), saved WAV audio replay, Raw vs Final inspection, one-click reprocessing (STT+LLM from WAV or LLM-only from stored raw transcript without re-pasting), BYOK latency/token/cost metrics, and retention/privacy controls.
- **Explicitly Out of Scope for This Wave:** Onboarding wizard (`W8`), full Settings screen polish (`W8`), NSIS/DMG packaging (`W8`), and Deferred/Skipped PRD features (audio/video file import, live streaming, clipboard context injection).

## Subtasks & File Touchpoints
- [x] **W7-T1:** Implement backend reprocess_dictation pipeline & audio streaming/playback IPC
  - Files: `src-tauri/src/audio/wav.rs`, `src-tauri/src/pipeline/dictation.rs`, `src-tauri/src/storage/mod.rs`, `src-tauri/src/storage/history.rs`, `src-tauri/src/commands/history.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/commands/dictation.rs`, `src-tauri/src/lib.rs`
  - Add `AudioClip::from_wav_file` (with mono/16kHz resampling fallback if needed) to reload saved WAV files for reprocessing.
  - Extract shared STT and post-processing helpers in `DictationExecutor` and implement `DictationExecutor::reprocess(record_id, override_voice_model, override_mode_id)` supporting both STT+LLM from WAV and LLM/replacements-only from saved `raw_transcript`, updating SQLite + FTS5 without auto-pasting, plus unit tests covering failed-record recovery.
  - Add `commands/history.rs` exposing `query_history`, `get_dictation`, `reprocess_dictation`, `delete_dictation`, `clear_history`, `get_usage_summary`, `read_audio_base64` (ID-backed & path-traversal guarded inside `data_dir/audio`), `purge_audio_files_only`, and `run_retention_purge`, and enforce retention both on startup and after dictation completion.
- [x] **W7-T2:** Build History Explorer UI (FTS5 search, filters, Raw vs Processed diff, audio playback, Reprocess drawer)
  - Files: `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/windows/main/HistoryApp.tsx`, `src/windows/main/MainApp.tsx`
  - Add typed IPC wrappers and stateful browser mocks (`queryHistory`, `getDictation`, `reprocessDictation`, `deleteDictation`, `clearHistory`, `getUsageSummary`, `readAudioBase64`, `purgeAudioFilesOnly`, `runRetentionPurge`), including realistic seeded history records with playable mock WAV data.
  - Render `HistoryApp` when `activeSection === "history"`: debounced FTS5 search, mode & status filters, pagination, inline `<audio>` player via base64 WAV data URI, Raw vs Final side-by-side/diff view with Copy buttons, Delete action, and Reprocess modal/drawer with Mode + Voice Model selection.
- [x] **W7-T3:** Build BYOK Latency/Token/Cost dashboard & Retention/Privacy controls
  - Files: `src/windows/main/HistoryApp.tsx`, `src/windows/main/MainApp.tsx`
  - Display live `UsageSummary` cards (total/completed/failed dictations, avg STT/LLM latency, total input/output tokens, estimated API spend).
  - Provide Retention & Privacy controls (`saveAudioFiles`, `retentionDays`, `maxEntries`, manual `runRetentionPurge`, `purgeAudioFilesOnly`, `clearHistory` with two-step confirmation).

## Parallelization Plan
- **Group A (backend core & IPC):** `W7-T1` across `audio/wav.rs`, `storage/{mod,history}.rs`, `pipeline/dictation.rs`, `commands/history.rs`, `commands/dictation.rs`, `lib.rs`.
- **Group B (frontend IPC & History Explorer UI):** `W7-T2` + `W7-T3` across `src/lib/tauri.ts`, `src/windows/main/HistoryApp.tsx`, `src/windows/main/MainApp.tsx`.

## Verification Commands
```bash
bun run typecheck
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
bun run tracker:check
git diff --check
```

---

## Completion & Verification Report
- **Shipped:**
  - `AudioClip::from_wav_file` in `src-tauri/src/audio/wav.rs` (decodes 16/24/32-bit PCM & float WAVs, mixes down multi-channel to mono, and resamples via `StreamingResampler` if non-16kHz).
  - Shared `run_stt_and_update`, `run_postprocess`, `apply_postprocess_to_record`, and `DictationExecutor::reprocess` in `src-tauri/src/pipeline/dictation.rs` supporting both STT+LLM from saved WAV (when `override_voice_model` is provided or `raw_transcript` is empty) and LLM/replacements-only recovery from stored `raw_transcript` without re-pasting, updating SQLite + FTS5 cleanly.
  - `SqliteHistoryStore::purge_retention_audio_paths` & `clear_audio_paths` (`src-tauri/src/storage/history.rs`) paired with `commands/history.rs` (`query_history`, `get_dictation`, `reprocess_dictation`, `delete_dictation`, `clear_history`, `purge_audio_files_only`, `run_retention_purge`, `get_usage_summary`, ID-backed path-traversal-guarded `read_audio_base64`) and automatic retention enforcement on startup (`lib.rs`) and post-dictation (`commands/dictation.rs`).
  - Typed frontend IPC wrappers + playable mock WAV generator in `src/lib/tauri.ts` and `HistoryApp.tsx` wired into `MainApp.tsx` (BYOK latency/token/cost cards, Retention & Privacy controls, debounced FTS5 search, Mode/Status filters, pagination, inline `<audio>` player, word-diff Raw vs Final view + Copy, Reprocess drawer, Delete entry).
- **Verification Results:**
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`: PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml`: PASS.
  - `cargo test --manifest-path src-tauri/Cargo.toml`: PASS (`103 passed; 0 failed; 5 ignored`, including `reprocess_recovers_failed_stt_from_wav_and_syncs_fts5`, `reprocess_runs_llm_only_on_saved_raw_and_supports_voice_model_override`, `read_audio_base64_enforces_audio_directory_boundary_and_purge_cleans_files`, and `retention_returns_removed_audio_paths_and_clear_audio_paths_nulls_only_audio`).
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`: PASS (zero warnings).
  - `bun run typecheck` & `bun run build`: PASS (`tsc --noEmit` clean; `vite build` 1604 modules cleanly in 2.72s).
  - `bun run tracker:check` & `git diff --check`: PASS.
  - Browser smoke test (`http://localhost:1420/`): PASS with **0 console/page errors** verifying Usage summary cards, FTS5 search & Mode/Status filters, `<audio controls>` WAV replay, Raw/Final copy, Failed -> Completed reprocessing, Retention policy save, Audio-only purge, and record deletion.
- **Decisions / Deviations:**
  - Used ID-backed `read_audio_base64(recordId)` validated via `fs::canonicalize` against `data_dir/audio` instead of accepting arbitrary host paths over IPC.
  - When `reprocess` runs without `override_voice_model` or `override_mode_id` on an empty-raw failed entry, `voice_model_from_record` retries with the stored `stt_provider`/`stt_model` rather than silently switching to a modified Mode's default STT engine.
- **Handoff Notes for Next Wave (`W8`):**
  - `MainApp.tsx` currently renders home scaffold + all W4–W7 sections (`providers`, `models`, `modes`, `vocabulary`, `history`); W8 replaces the Home/Onboarding first-run experience (`OnboardingApp`) and builds `SettingsApp` (`settings` section) with live `update_settings` hotkey/audio/HUD/launch-at-login rebinding plus Tauri NSIS/MSI/DMG bundle configs & final v1 QA.
