# Wave 04 — Cloud BYOK Providers, Post-Processing & Core Dictation Pipeline

- **Wave ID:** `W4`
- **Status:** `done`
- **Depends On:** `W3`
- **Started:** 2026-12-01
- **Completed:** 2026-12-02
- **Commit:** `fe51f1f16e8a1c1e2a785bf1a5a4aa1a5ecd1d8e`

## Goal & Scope Boundaries
- **Goal:** Deliver the complete BYOK dictation loop with mock-tested OpenAI/Gemini/OpenAI-compatible STT, five LLM adapters, prompt/replacement/cost logic, pending-first orchestration, global hotkeys, and Providers/API Keys UI.
- **Explicitly Out of Scope for This Wave:** Local model downloads/inference (`W5`), Modes/Vocabulary/Replacement editors and app auto-activation (`W6`), History/Reprocess/retention UI (`W7`), full onboarding/settings/packaging (`W8`), and all Deferred/Skipped PRD features.

## Subtasks & File Touchpoints
- [x] **W4-T1:** Implement cloud STT adapters and raw HTTP mock-server tests
  - Files: `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/stt/mod.rs`, `src-tauri/src/stt/openai.rs`, `src-tauri/src/stt/gemini.rs`, `src-tauri/src/test_support.rs`, `src-tauri/src/lib.rs`
  - OpenAI/OpenAI-compatible multipart WAV upload with model/language/vocabulary prompt and optional translation endpoint; Gemini JSON with base64 WAV and system/vocabulary instruction. API keys are headers, never URL parameters or logs.
  - Parse text/language, measure latency, sanitize HTTP/network errors without response bodies, and test headers, multipart/JSON fields, and 4xx/5xx handling on loopback servers.
- [x] **W4-T2:** Implement five LLM adapters, Ollama discovery, and connection diagnostics
  - Files: `src-tauri/src/llm/mod.rs`, `src-tauri/src/llm/openai.rs`, `src-tauri/src/llm/anthropic.rs`, `src-tauri/src/llm/gemini.rs`, `src-tauri/src/llm/ollama.rs`, `src-tauri/src/commands/providers.rs`, `src-tauri/src/test_support.rs`
  - OpenAI/OpenAI-compatible chat completions; Anthropic messages; Gemini generateContent; Ollama OpenAI chat plus GET `/api/tags`. Extract text and token usage with latency.
  - Provider factories resolve base URLs/models and keyring secrets internally. `test_provider_connection` returns `{providerId, success, latencyMs, error}` without exposing secrets; Ollama discovery returns model names.
- [x] **W4-T3:** Implement PromptComposer, ReplacementEngine, and BYOK cost estimation
  - Files: `src-tauri/src/postprocess/mod.rs`, `src-tauri/src/postprocess/replacements.rs`, `src-tauri/src/postprocess/cost.rs`, `src-tauri/src/storage/mod.rs`
  - Compose guardrailed system/vocabulary/app prompts and tagged selected/spoken user content without treating selected text as instructions.
  - Ordered literal/case-insensitive/whole-word/regex replacements with invalid-regex errors. Pricing covers STT per-minute and LLM input/output per-million including explicit local zero.
- [x] **W4-T4:** Wire full pending-first dictation and build Providers/API Keys UI
  - Files: `src-tauri/src/pipeline/mod.rs`, `src-tauri/src/pipeline/dictation.rs`, `src-tauri/src/providers.rs`, `src-tauri/src/commands/dictation.rs`, `src-tauri/src/commands/providers.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/domain/mod.rs`, `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/stores/appStore.ts`, `src/windows/main/MainApp.tsx`, `src/windows/main/ProvidersApp.tsx`
  - Hotkey/IPC start: context+Mode resolution, selected text only when enabled, audio/cue/HUD. Stop: WAV+pending history before STT, raw checkpoint before LLM, replacements, final checkpoint before paste, completed/failed history and `ear://dictation-complete`.
  - Activate native hotkeys through `HotkeyActionSink`; cancel/cycle/paste-last reuse the same implementations. Retention-disabled audio is removed after processing. Failures preserve audio/raw/final text for W7 reprocessing.
  - Providers UI supports templates, metadata/capabilities/base URL/model edits, write-only API-key set/delete, Ollama model discovery, custom OpenAI-compatible endpoints, and connection tests. Browser mocks use the same DTOs.
  - Full-loop tests use synthetic audio, loopback STT+LLM servers, mock context/paste/secrets, and real temporary JSON/SQLite stores; failure tests prove pending audio/raw/final checkpoints.

## Parallelization Plan
- **Group A (providers):** `W4-T1` and `W4-T2` independent adapter files plus the shared loopback test server.
- **Group B (pure logic):** `W4-T3` prompt/replacement/pricing modules can be developed and tested independently.
- **Group C (integration/UI):** `W4-T4` after factory DTOs are stable; coordinator owns AppState/pipeline/shared commands and Providers UI.
- **Integration gate:** Coordinator reviews every secret/network boundary and runs the complete suite together. Delegation is optional; no task is complete from compilation alone.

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
- Every command exits `0`; Clippy emits no warnings. Tests use only loopback HTTP and temporary stores, with no live API keys, internet service, microphone, or target application.
- Mock servers verify every provider's endpoint/headers/body/token parsing and sanitized error paths; Ollama discovery and connection DTOs pass.
- Full loop proves Hotkey-equivalent start/stop -> WAV+pending -> STT -> LLM -> replacements -> paste -> completed history, plus STT/LLM/paste failure recovery and don't-save-audio behavior.
- No secret value or dictation/selected/clipboard text appears in logs/errors. Rust/TypeScript DTOs remain camelCase; Providers UI and browser mocks pass.

---

## Completion & Verification Report *(Fill in Phase 4 — `update state`)*
- **Shipped:**
  - HTTP validation & sanitized error helpers (`src-tauri/src/http.rs`) and loopback HTTP test server (`src-tauri/src/test_support.rs`) with explicit blocking accepted sockets and EOF guards for deterministic Windows parallel tests.
  - Cloud BYOK STT adapters (`OpenAiSttProvider` for OpenAI & OpenAI-compatible multipart WAV + `/audio/transcriptions` / `/audio/translations` + `/models` check; `GeminiSttProvider` for inline base64 WAV + `x-goog-api-key` + model metadata check).
  - Five LLM adapters (`OpenAiLlmProvider`, `AnthropicLlmProvider`, `GeminiLlmProvider`, `OllamaLlmProvider` with `/api/tags` discovery + `/v1/chat/completions`, and OpenAI-compatible endpoints) plus runtime-only keyring provider factories (`src-tauri/src/providers.rs`) and diagnostics IPC (`test_provider_connection`, `discover_ollama_models`).
  - Post-processing modules: `compose_prompt` with vocabulary/app/selected-text data isolation, ordered literal/case-sensitive/whole-word/regex `apply_replacements`, and `PricingCatalog` USD estimator (`$0.00` for local/Ollama, `None` for unknown models).
  - Pending-first `DictationExecutor` with `ActiveDictation`, WAV + pending SQLite insertion before provider calls, raw transcript checkpoint before LLM, final text + cost checkpoint before paste, `PostProcessing`/`Delivering` HUD stage emission via `DictationStageSink`, failure checkpoint retention, `saveAudioFiles == false` WAV deletion, shared `commands/dictation.rs` handlers, `TauriHotkeyActionSink`, and startup hotkey registration in `lib.rs`.
  - Synchronized `ProviderConnectionResult` DTO, typed wrappers (`startRecording`, `testProviderConnection`, `discoverOllamaModels`, `pasteLastTranscription`, `listenDictationComplete`) + browser mocks in `src/lib/tauri.ts`, and `src/windows/main/ProvidersApp.tsx` wired into `MainApp.tsx`.
  - Implementation commit: `fe51f1f16e8a1c1e2a785bf1a5a4aa1a5ecd1d8e`.
- **Verification Results:**
  - `bun run typecheck` — PASS.
  - `bun run build` — PASS (`dist/assets/index-DuQbEA-8.js` built cleanly).
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` — PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml` — PASS.
  - `cargo test --manifest-path src-tauri/Cargo.toml` — PASS: 86 passed, 0 failed, 5 ignored (hardware/interactive smokes), verified across repeated runs including full-loop, STT/LLM/paste failure recovery, and `dont_save_audio` retention tests.
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets` — PASS (zero warnings).
  - `git diff --check` — PASS.
  - Browser smoke (`http://localhost:1420/` and `?window=hud`) — PASS: OpenAI template/save/missing-key test/write-only keyring save & clear/success test/remove key, Ollama discovery & model selection, Custom OpenAI-Compat STT setup, and HUD mini/expand toggle all passed with 0 console/page errors.
  - Windows native smoke (`src-tauri/target/debug/ear.exe`) — PASS: app launched with hotkeys active, initialized `%APPDATA%\Ear` stores, created `Ear` (visible) and `Ear HUD` (hidden, `exStyle=0x8000198` `WS_EX_NOACTIVATE`), and `%APPDATA%\Ear` was completely removed afterward.
  - `bun run tracker:check` — PASS.
- **Decisions / Deviations:**
  - Added `DictationStageSink` and `PipelineOrchestrator::mark_post_processing` / `mark_delivering` so the HUD reflects `Transcribing` -> `PostProcessing` -> `Delivering` cleanly during async execution while keeping `DictationExecutor` testable without Tauri handles.
  - Fixed Windows non-blocking socket inheritance in `test_support.rs` (`set_nonblocking(false)` + EOF check) to eliminate concurrent loopback flakiness under `cargo test`.
  - Removed temporary `tracker/HANDOFF_W4.md` upon W4 completion so `tracker/` contains only canonical tracker files.
- **Handoff Notes for Next Wave:**
  - W5 is unblocked. Check/install `CMake` and `LLVM/clang` on Windows before testing `--features local-all`, keep `transcribe-rs` feature-gated, and implement `models/` catalog + resumable SHA-256 downloader, `LocalWhisperProvider`/`LocalParakeetProvider`, idle unload lifecycle, and `ModelsApp.tsx`.
