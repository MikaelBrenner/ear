# Wave 02 — Audio Engine, Mic Hot-Plug & Sound Cues

- **Wave ID:** `W2`
- **Status:** `done`
- **Depends On:** `W1`
- **Started:** 2026-12-01
- **Completed:** 2026-12-01
- **Commit:** `21257941fbd3922d41064ea0c41de557c9c22a02`

## Goal & Scope Boundaries
- **Goal:** Build resilient cross-platform microphone capture with arbitrary-rate/channel input, clean 16kHz mono resampling, 250ms pre-roll, valid PCM WAV output, lock-free 30Hz waveform telemetry, device fallback/hot-plug recovery, and bundled non-blocking start/stop cues.
- **Explicitly Out of Scope for This Wave:** Native hotkeys/HUD behavior (`W3`), dictation pipeline commands, STT/LLM/network calls (`W4`), local model inference (`W5`), full audio/history playback (`W7`), complete Settings/onboarding and permission UI (`W8`), and all Deferred/Skipped PRD features.

## Subtasks & File Touchpoints
- [x] **W2-T1:** Implement cpal capture, rubato 16kHz mono resampling, pre-roll, and WAV encoding
  - Files: `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/src/audio/mod.rs`, `src-tauri/src/audio/capture.rs`, `src-tauri/src/audio/processing.rs`, `src-tauri/src/audio/wav.rs`, `src-tauri/src/error.rs`
  - Dedicated controller owns cpal streams; the real-time callback performs only sample conversion/mixdown, lock-free ring writes, and atomic metering. Resampling and clip storage run off the callback.
  - An armed stream continuously retains the latest 250ms of 16kHz audio; starting recording prepends that buffer. Stop/cancel and stream failure finalize without panics.
  - Headless synthetic tests cover down/up-sampling, multichannel mixdown, pre-roll boundaries, clip finalization, and readable 16kHz mono 16-bit PCM WAV bytes/files.
- [x] **W2-T2:** Stream normalized RMS/peak and multi-bar levels at approximately 30Hz
  - Files: `src-tauri/src/audio/level.rs`, `src-tauri/src/audio/capture.rs`, `src-tauri/src/domain/mod.rs`, `src-tauri/src/commands/audio.rs`, `src/types/ipc.ts`, `src/lib/tauri.ts`
  - cpal callbacks publish RMS/peak through atomics only. The controller emits `ear://audio-level` at ~33ms intervals while recording and clears the meter on stop/cancel.
  - Tests cover normalization, silence/stall handling, multi-bar history, finite values, and camelCase event payloads without requiring audio hardware.
- [x] **W2-T3:** Implement device enumeration, Follow System Default, fallback, and hot-plug recovery
  - Files: `src-tauri/src/audio/capture.rs`, `src-tauri/src/domain/mod.rs`, `src-tauri/src/commands/audio.rs`, `src-tauri/src/lib.rs`, `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/windows/main/MainApp.tsx`
  - Re-enumerate before arm/start, resolve missing configured microphones to the current default, and emit `ear://audio-device-changed` with the active ID and full device list.
  - A lightweight controller inventory poll detects hot-plug/default changes; cpal stream errors immediately finalize the active clip. Armed capture rebuilds on a recovered/default device, while a disconnected active recording preserves samples captured so far for `stop()`.
  - Add typed `list_audio_devices`, browser mocks/event listeners, and a minimal audio readiness summary. Pure reconciliation tests cover missing preferred devices, default changes, and mid-recording loss.
- [x] **W2-T4:** Bundle Soft/Crisp/Mechanical/Off cue packs and asynchronous rodio playback
  - Files: `src-tauri/src/audio/cues.rs`, `src-tauri/assets/cues/*.wav`, `src-tauri/src/domain/mod.rs`, `src-tauri/src/commands/audio.rs`, `src-tauri/src/lib.rs`, `src/types/ipc.ts`, `src/lib/tauri.ts`, `src/windows/main/MainApp.tsx`
  - Embed six original synthesized start/stop PCM WAV assets. A bounded worker queue owns the rodio output stream so `test_sound_cue` returns without waiting for playback; volume is finite and clamped/validated to `0..=1`, and Off is a no-op.
  - Headless tests validate every embedded asset and cue-selection/volume rules. Native/browser smoke checks exercise the typed preview command without adding the full Settings editor.

## Parallelization Plan
- **Group A (disjoint DSP files):** `W2-T1` processing/WAV and `W2-T2` atomic level primitives can be implemented/tested independently of cpal controller integration.
- **Group B (disjoint cue files):** `W2-T4` assets and cue-player worker can proceed independently once the shared `SoundCue` DTO is defined.
- **Group C (coordinator integration):** `W2-T3` controller/AppState wiring, then typed IPC/browser mocks/readiness UI after backend contracts settle.
- **Integration gate:** Coordinator reviews shared DTOs and runs all backend/frontend tests together. Delegation is optional; no task is complete from compilation alone.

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
- Every command exits `0`; Clippy emits no warnings. Default tests require no microphone, speaker, GPU, network, or live credentials.
- Synthetic tests prove clean finite 16kHz mono output for multiple source rates/channel counts, exact 250ms ring capacity, pre-roll prepending, graceful device-loss finalization, and valid 16-bit PCM WAV output.
- Level tests prove normalized finite RMS/peak/bars and lock-free atomic publication; event DTOs and all new IPC payloads remain camelCase and TypeScript-synchronized.
- Missing-device selection falls back and reports the new active device; stream loss leaves a retrievable partial clip. Cue tests cover all packs and invalid volume without opening audio hardware.
- Windows native smoke verifies device enumeration and asynchronous cue preview; an explicit ignored short capture smoke may be run when a microphone is available. macOS runtime verification remains host-dependent.

---

## Completion & Verification Report
- **Shipped:**
  - `CpalAudioEngine`: dedicated controller-owned streams, all cpal integer/float sample formats, arbitrary channel/rate mixdown, a bounded two-second single-producer/single-consumer native-rate ring, non-real-time rubato sinc resampling to 16kHz mono, and a continuously armed 250ms in-memory pre-roll.
  - `AudioClip` plus WAV encoding: finite/clamped float samples, correct duration, and readable RIFF/WAVE 16kHz mono signed 16-bit PCM bytes/files for the W4 pending-record pipeline.
  - Lock-free `AudioLevelMeter` atomics and a ~30Hz scheduler emitting normalized RMS/peak and 16 smoothed bars through `ear://audio-level`; silent reset on stop/cancel/failure and typed `TauriAudioEventSink` broadcasting.
  - Device enumeration with Follow System Default, deterministic missing-preferred fallback, `ear://audio-device-changed` payloads, 500ms inventory/default monitoring, pre-start revalidation, hot-plug re-arming, and immediate stream-error finalization with the partial clip retained for `stop()`.
  - `RodioCuePlayer`: bounded eight-request worker, lazy output-stream ownership, asynchronous start/stop preview IPC, finite `0..=1` volume validation, Off no-op, and six original embedded Soft/Crisp/Mechanical PCM WAV assets.
  - `AppState` audio/cue trait ownership, non-fatal startup pre-roll arming, typed `list_audio_devices`/`test_sound_cue` commands, synchronized TypeScript DTOs/wrappers/listeners/browser mocks, and a compact native/browser audio readiness panel.
  - Implementation commit: `21257941fbd3922d41064ea0c41de557c9c22a02`.
- **Verification Results:**
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` — PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml` — PASS, no warnings.
  - `cargo test --manifest-path src-tauri/Cargo.toml` — PASS: 32 passed, 0 failed, 2 ignored (real keyring and real microphone); doc-tests pass.
  - Explicit `audio::capture::tests::real_microphone_arm_pre_roll_capture_and_stop -- --ignored` — PASS on Windows Realtek input in 0.48s. The assertion requires at least 250ms of pre-roll plus 100ms of recorded 16kHz samples; no samples were written to disk or logged.
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets` — PASS, no warnings.
  - `bun run typecheck` and `bun run build` — PASS (Vite production build).
  - Windows native Tauri runtime — PASS: real IPC enumerated and armed the default Realtek microphone; storage remained ready; start and stop Soft cue previews queued at 70% volume; no cpal/rodio warnings appeared and no dictation WAV was written. The data directory was confirmed absent beforehand and all generated smoke-test data was removed afterward.
  - Browser mock runtime — PASS: mock default input and active-device payload displayed; start/stop cue requests validated at 70%; zero console errors.
  - `bun run tracker:check` — PASS after completion update (3/9 waves, 12/33 tasks done; next W3).
- **Decisions / Deviations:**
  - Pre-roll is continuously armed at startup and after recording stops, with bounded RAM only. Failure to open a microphone does not prevent the desktop shell from launching. W2 exposes no recording pipeline commands and persists no dictation audio.
  - Hot-plug monitoring uses the documented lightweight portable fallback (500ms cpal inventory polling) on both targets, while active stream errors recover immediately and every arm/start re-enumerates. Native WASAPI/CoreAudio notification subscriptions were not added; they remain an optional latency optimization rather than an architectural boundary change.
  - cpal 0.15 exposes device names rather than portable endpoint UUIDs, so Ear uses names as IDs and appends ` #N` for duplicates. Selection is always revalidated against current inventory before capture.
  - The real-time callback performs no locks, resampling, WAV work, or event emission. Rubato and event fan-out run on the controller; cue playback uses a separate worker.
  - Runtime verification was Windows-only. The implementation uses cross-platform cpal/ringbuf/rubato/rodio without OS-specific branches, but macOS microphone/output runtime verification still needs a macOS host. No Deferred/Skipped PRD scope was implemented.
- **Handoff Notes for Next Wave:**
  - W3 is unblocked. Create `tracker/waves/wave-03.md` before implementation and keep all Win32/Cocoa integrations under `platform/` with matching Windows/macOS behavior.
  - Reuse `AppState.audio` arm/start/stop/cancel and `AudioClip::write_wav` in W4; W3 HUD can consume the existing typed pipeline/audio-level listeners today. Sound cues and device-change events are ready for orchestration.
  - Do not pull STT/LLM/provider orchestration into W3. Add headless hotkey transition tests, keep selected/dictated text out of logs, and run the full gate set before completion.
