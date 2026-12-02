# Wave 05 — Local Model Manager & Embedded Inference (Whisper + Parakeet)

- **Wave ID:** `W5`
- **Status:** `done`
- **Depends On:** `W4`
- **Started:** 2026-12-02
- **Completed:** 2026-12-02
- **Commit:** `400e255929f8ac3ef8168555b78746068303ca5c`

## Goal & Scope Boundaries
- **Goal:** Enable 100% offline local dictation with in-app Whisper & NVIDIA Parakeet model downloads, resumable SHA-256 verification, GPU/CPU accelerator reporting, idle RAM/VRAM unloading, and the Local Models Manager UI.
- **Explicitly Out of Scope for This Wave:** Modes Studio / app auto-activation / Vocabulary & Replacements UI (`W6`), History Explorer / playback / reprocessing / telemetry UI (`W7`), full onboarding/settings/packaging (`W8`), and all Deferred/Skipped PRD features.

## Subtasks & File Touchpoints
- [x] **W5-T1:** Implement Local Model Catalog and resumable SHA-256 downloader
  - Files: `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/domain/mod.rs`, `src-tauri/src/models/mod.rs`, `src-tauri/src/models/catalog.rs`, `src-tauri/src/models/downloader.rs`
  - Expose all 6 Whisper GGML models (`whisper-tiny`..`whisper-large-v3-turbo-q8`) and 2 Parakeet TDT Int8 ONNX bundles (`parakeet-tdt-0.6b-v2-int8`, `parakeet-tdt-0.6b-v3-int8`) with sizes, RAM/VRAM estimates, languages, URLs, and verified SHA-256 checksums.
  - Support single-file and multi-file bundle downloads with `.part` HTTP `Range` resume, `200` fallback, `416` recovery, atomic rename, SHA-256 verification (deleting corrupt `.part` files), cancellation preserving `.part`, ~10Hz throttled `ear://model-download` progress events, and clean deletion.
- [x] **W5-T2:** Implement `LocalWhisperProvider` & `LocalParakeetProvider` via `transcribe-rs`
  - Files: `src-tauri/src/stt/mod.rs`, `src-tauri/src/stt/local_whisper.rs`, `src-tauri/src/stt/local_parakeet.rs`, `src-tauri/src/providers.rs`, `src-tauri/src/pipeline/dictation.rs`, `src-tauri/src/commands/providers.rs`
  - Feature-gate `transcribe-rs` behind `local-whisper` (`whisper-cpp`) and `local-parakeet` (`onnx`) plus GPU flags (`gpu-vulkan`, `gpu-metal`, `gpu-directml`, `gpu-coreml`) so default dev/test builds stay fast.
  - Pass 16kHz mono `f32` audio, language (`auto` vs fixed), translation (Whisper), and vocabulary hints; wire into `providers::stt_provider_with_models` and report active CPU/GPU accelerator cleanly.
- [x] **W5-T3:** Implement Model Lifecycle Manager with idle RAM/VRAM unload timer
  - Files: `src-tauri/src/models/manager.rs`, `src-tauri/src/commands/models.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/lib.rs`
  - Hold at most one loaded speech engine in memory (`LoadedSpeechEngine` trait for headless mock testing), keep it warm across consecutive dictations, drop automatically after `settings.model_idle_unload_minutes` (`0` disables auto-unload), and expose `unload_loaded_models` + `delete_local_model` (unloading before deleting).
- [x] **W5-T4:** Build Models Manager UI (download progress, disk/VRAM info, custom model folder)
  - Files: `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/stores/appStore.ts`, `src/windows/main/ModelsApp.tsx`, `src/windows/main/MainApp.tsx`
  - Expose `list_local_models`, `download_local_model`, `cancel_model_download`, `delete_local_model`, `unload_loaded_models` and `ear://model-download` listener with browser mocks.
  - Render `ModelsApp` when `activeSection === "models"`: browse/filter Whisper & Parakeet models, inspect size/RAM/languages/accelerator/loaded state, download/resume/cancel/delete with live progress, select active Mode's local voice model, unload loaded model, and configure idle timeout + custom `modelsDir`.

## Parallelization Plan
- **Group A (catalog/downloader/lifecycle):** `W5-T1` and `W5-T3` in `src-tauri/src/models/`.
- **Group B (feature-gated STT adapters & wiring):** `W5-T2` in `src-tauri/src/stt/` and `providers.rs` once `ModelManager` trait/API is fixed.
- **Group C (IPC & UI):** `W5-T4` frontend types/mocks/store/`ModelsApp.tsx` once Rust IPC DTOs are synchronized.

## Verification Commands & Exit Criteria
```bash
bun run typecheck
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo check --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml --features local-all
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
bun run tracker:check
```
- Loopback HTTP tests prove Range resume, 200 full-restart fallback, SHA-256 failure cleanup, cancellation, ~10Hz progress throttling, and multi-file bundle deletion.
- Headless lifecycle tests prove warm reuse, automatic idle unload, `0`-minute disable, manual `unload_loaded_models`, and unload-before-delete.
- Browser smoke verifies Local Models UI download/cancel/select/delete/unload/settings flows with zero console errors.

---

## Completion & Verification Report *(Fill in Phase 4 — `update state`)*
- **Shipped:**
  - Feature-gated `transcribe-rs = "0.3"` (`local-whisper`, `local-parakeet`, `local-all`, `gpu-vulkan`, `gpu-metal`, `gpu-directml`, `gpu-coreml`) plus `sha2`, `futures-util`, and `reqwest/stream`; `Cargo.lock` pinned `ort`/`ort-sys` at `2.0.0-rc.12` for `transcribe-rs 0.3.12` compatibility.
  - `src-tauri/src/models/catalog.rs`: All 6 Whisper GGML models (`whisper-tiny`..`whisper-large-v3-turbo-q8`) and both 5-file Parakeet TDT Int8 ONNX bundles (`parakeet-tdt-0.6b-v2-int8`, `parakeet-tdt-0.6b-v3-int8`) with exact byte sizes and verified HuggingFace SHA-256 checksums.
  - `src-tauri/src/models/downloader.rs`: Resumable HTTP `Range` downloader using `.part` staging, `200` restart fallback, `416` recovery, streaming SHA-256 verification (deletes corrupt `.part`), ~10Hz throttled `ear://model-download` events, cancellation preserving `.part`, and clean file/bundle deletion.
  - `src-tauri/src/models/manager.rs`, `src-tauri/src/stt/local_whisper.rs`, `src-tauri/src/stt/local_parakeet.rs`, `src-tauri/src/providers.rs`: `ModelManager` with `LoadedSpeechEngine` trait, single-slot warm reuse across dictations, automatic idle RAM/VRAM reaper (`AppState` background task), manual `unload_now`, custom `settings.modelsDir`, GPU fallback (`WhisperLoadParams` / `OrtAccelerator`), implicit local STT provider resolution without needing `providers.json` entries, and `$0.00` local cost accounting in `PricingCatalog`.
  - `src-tauri/src/commands/models.rs`, `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/windows/main/ModelsApp.tsx`, `src/windows/main/MainApp.tsx`: Full IPC commands (`list_local_models`, `download_local_model`, `cancel_model_download`, `delete_local_model`, `unload_loaded_models`), browser-mock simulated progress events, and Local Models UI (filter tabs, size/RAM/language/accelerator metadata, progress/cancel/resume/delete, set active Mode voice model, manual unload, idle timeout, and custom models folder).
  - Implementation commit: `400e255929f8ac3ef8168555b78746068303ca5c`.
- **Verification Results:**
  - `bun run typecheck` — PASS.
  - `bun run build` — PASS (`dist/assets/index-BUr2MZU_.js` built cleanly).
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` — PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml` — PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml --features local-all` (using VS2022 CMake on `PATH`) — PASS.
  - `cargo test --manifest-path src-tauri/Cargo.toml` — PASS: 96 passed, 0 failed, 5 ignored (hardware/interactive smokes), covering catalog checksums, Range resume, 200 restart, SHA-256 mismatch cleanup, cancel + ~10Hz throttling, Parakeet multi-file bundle download/delete, warm reuse, idle/manual/delete unload, custom `modelsDir`, and local offline dictation full-loop (`$0.00` cost).
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` — PASS.
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --features local-all --all-targets -- -D warnings` — PASS.
  - `git diff --check` — PASS.
  - Browser smoke (`http://localhost:1420/`) — PASS: Local Models catalog (8 models), Whisper/Parakeet/All filters, download progress + cancel + resume + completion, `Use in Message` mode selection, delete, `Unload Now`, and custom folder/idle timer settings save all passed with 0 console/page errors.
  - `bun run tracker:check` — PASS.
- **Decisions / Deviations:**
  - `ort-sys 2.0.0-rc.15` introduced a breaking `Session::builder(&Environment)` signature mismatch with `transcribe-rs 0.3.12`; `Cargo.lock` pins `ort` / `ort-sys` at `2.0.0-rc.12`.
  - Optional `gpu-directml` build-script (`ort-sys` `copy-dylibs`) hits a Windows path lookup panic (`ERROR_PATH_NOT_FOUND` on `target/debug/build` layout); default and `--features local-all` (`local-whisper` + `local-parakeet`) compile and pass `clippy` cleanly with VS2022's CMake.
  - `DictationExecutor` resolves `LocalWhisper`/`LocalParakeet` directly via `resolve_stt_provider` even when `providers.json` is empty so starter Modes work out-of-the-box offline.
- **Handoff Notes for Next Wave:**
  - W6 is unblocked. Implement `ModesApp.tsx`, running-app picker + App Auto-Activation in `PipelineOrchestrator`/`start_recording_impl`, and `VocabularyApp.tsx` with live `preview_replacements` and CSV/JSON import/export.
