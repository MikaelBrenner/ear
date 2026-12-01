# Ear — Technical Architecture

## 1. Architectural Principles

1. **Strict Backend Ownership:** Rust (`src-tauri`) owns the dictation state machine, audio capture, hotkeys, OS context/paste, secrets, storage, and AI providers. React (`src/`) is a thin, reactive view layer communicating exclusively via typed Tauri IPC commands & events.
2. **Trait-First Modularity:** Every external or OS-dependent capability (`AudioCaptureEngine`, `SttProvider`, `LlmProvider`, `HotkeyManager`, `ContextReader`, `PasteService`, `SecretStore`, `OverlayController`, `HistoryStore`, `ConfigStore`) sits behind a Rust trait. Core pipeline orchestration is 100% unit-testable with mock implementations.
3. **Zero Plaintext Secrets:** API keys are stored strictly in OS Credential Manager (Windows) / Keychain (macOS) via `keyring`. JSON configs reference providers by `providerId` only.
4. **Crash-Safe Dictation Persistence:** Audio is flushed to disk and recorded as `pending` *before* calling STT/LLM so network/API errors never lose what the user spoke.
5. **Cargo Feature-Gated Local ML:** Heavy native bindings (`transcribe-rs` with `whisper-cpp` and `onnx`) sit behind Cargo feature flags so fast dev/CI cycles work without CMake/Vulkan/CUDA, while release/local builds turn them on cleanly.

---

## 2. Module Topology (`src-tauri/src/`)

| Module | Responsibility | Key Traits / Types |
|---|---|---|
| `domain/` | Pure serializable domain entities & IPC DTOs (`camelCase`) | `Mode`, `AppSettings`, `ProviderConfig`, `DictationRecord`, `DictationMetrics`, `VocabularyEntry`, `ReplacementRule`, `PipelineState` |
| `pipeline/` | Dictation state machine, mode resolution, timing, error handling, reprocess | `PipelineOrchestrator`, `PipelineEvent` |
| `audio/` | `cpal` mic capture, pre-roll ring buffer, `rubato` 16kHz resampling, 30Hz RMS stream, WAV writer, hot-plug monitor, `rodio` sound cues | `AudioCaptureEngine`, `AudioDeviceInfo`, `AudioClip`, `SoundCuePlayer` |
| `stt/` | Stage 1 Speech-to-Text providers | `SttProvider`, `LocalWhisperProvider`, `LocalParakeetProvider`, `OpenAiSttProvider`, `GeminiSttProvider`, `OpenAiCompatSttProvider` |
| `llm/` | Stage 2 Language Model post-processing & Ollama discovery | `LlmProvider`, `OpenAiLlmProvider`, `AnthropicLlmProvider`, `GeminiLlmProvider`, `OllamaLlmProvider`, `OpenAiCompatLlmProvider` |
| `models/` | Curated local model catalog, resumable SHA-256 downloader, idle RAM/VRAM unload manager | `ModelManager`, `LocalModelCatalogEntry`, `ModelDownloadProgress` |
| `postprocess/` | System/user prompt builder (App context + Selected text + Vocab) & deterministic text replacement/snippet engine | `PromptComposer`, `ReplacementEngine` |
| `platform/` | OS-specific Windows & macOS implementations behind clean traits | `HotkeyManager`, `ContextReader`, `PasteService`, `OverlayController`, `SecretStore`, `PermissionChecker` |
| `storage/` | SQLite (`rusqlite` + FTS5) for history/metrics + JSON file store for settings, modes, vocab, replacements, providers | `HistoryStore`, `ConfigStore`, `SqliteHistoryStore`, `JsonConfigStore` |
| `commands/` | Thin Tauri `#[tauri::command]` handlers & event emitters | IPC command registry |

---

## 3. Core Pipeline State Machine

```
                     ┌──── Cancel (Esc; instant <5s, confirm >=5s) ────┐
                     ▼                                                 │
[ Idle ] ── Hotkey Pressed ──► [ Recording ] ──────────────────────────┘
   ▲                                 │
   │                           Hotkey Stop / PTT Release
   │                                 ▼
   │                         [ Transcribing ]   (Persist WAV + pending record -> Stage 1 STT)
   │                                 │
   │                                 ▼
   │                        [ PostProcessing ]  (Optional Stage 2 LLM + Deterministic Replacements)
   │                                 │
   │                                 ▼
   │                          [ Delivering ]    (Snapshot Clipboard -> Paste -> Restore -> Commit History)
   │                                 │
   └─────────── Done / Error ────────┘
```

### Detailed Recording Start Sequence (< 30ms target)
1. Hotkey hook fires `HotkeyAction::RecordDown` with timestamp `t0`.
2. Guard check: if state is `Recording` (in Toggle mode), transition to Stop instead.
3. Capture `ActiveAppContext` (process name / bundle ID + window title).
4. Resolve active `Mode`: check App Auto-Activation rules against `ActiveAppContext` (unless user manually pinned a mode); fall back to default active Mode.
5. If resolved Mode has `context.useSelectedText == true`, capture selected text via `ContextReader` (bounded timeout `<= 120ms` so recording never stalls).
6. Start `AudioCaptureEngine` (pulling pre-roll buffer if armed) and play start sound cue (non-blocking).
7. Show non-activating floating HUD (`OverlayController::show`) and emit `ear://pipeline-state` + 30Hz `ear://audio-level` events.

### Hybrid Tap vs Hold Logic
- On `RecordUp` at `t1`:
  - If `settings.hotkeyMode == PushToTalk`: stop immediately.
  - If `settings.hotkeyMode == Toggle`: ignore `RecordUp` (wait for next `RecordDown`).
  - If `settings.hotkeyMode == Hybrid`:
    - If `t1 - t0 >= settings.holdThresholdMs` (default `300ms`): treat as **Push-to-Talk** → stop recording & transcribe.
    - If `t1 - t0 < settings.holdThresholdMs`: treat as **Toggle** → remain in `Recording` until next `RecordDown`.

### Reprocess Pipeline Sequence
1. User invokes `reprocess_dictation(recordId, overrideVoiceModel?, overrideModeId?)`.
2. Load existing `DictationRecord` from SQLite.
3. If `overrideVoiceModel` differs from original (or original `rawTranscript` is missing), read saved WAV file and re-run Stage 1 STT.
4. Run Stage 2 LLM (if target Mode specifies an LLM) + Deterministic Replacements using stored context metadata.
5. Persist updated output + metrics into SQLite and return refreshed `DictationRecord`.

---

## 4. Data Storage & Directory Layout

Default Data Directory (user-configurable to any portable path in Settings):
- **Windows:** `%APPDATA%\Ear\`
- **macOS:** `~/Library/Application Support/Ear/`

```
<data_dir>/
├── settings.json           # AppSettings (hotkeys, audio, HUD, retention, data dir)
├── providers.json          # Non-secret provider definitions (id, kind, baseUrl, enabledModels)
├── vocabulary.json         # VocabularyEntry[]
├── replacements.json       # ReplacementRule[]
├── pricing.json            # Editable BYOK cost-estimation table (USD per min / per 1M tokens)
├── modes/
│   ├── raw-voice.json      # Built-in & custom Mode files (1 JSON file per Mode)
│   ├── message.json
│   ├── email.json
│   ├── note.json
│   ├── super.json
│   └── <custom-slug>.json
├── models/                 # Downloaded local GGML/GGUF Whisper & ONNX Parakeet weights
│   ├── whisper/
│   └── parakeet/
├── audio/                  # Saved 16kHz mono 16-bit PCM WAV files (<dictation-uuid>.wav)
└── history.sqlite          # SQLite DB (dictations table + dictations_fts FTS5 virtual table)
```

### SQLite Schema (`history.sqlite` — Wave 1)
```sql
CREATE TABLE dictations (
  id TEXT PRIMARY KEY,
  created_at TEXT NOT NULL,           -- ISO-8601 UTC
  status TEXT NOT NULL,               -- pending | completed | failed
  mode_id TEXT NOT NULL,
  mode_name TEXT NOT NULL,
  stt_provider TEXT NOT NULL,
  stt_model TEXT NOT NULL,
  llm_provider TEXT,
  llm_model TEXT,
  active_app_name TEXT,
  active_app_id TEXT,
  selected_text TEXT,
  raw_transcript TEXT,
  final_text TEXT,
  error_message TEXT,
  audio_path TEXT,
  audio_duration_ms INTEGER NOT NULL DEFAULT 0,
  stt_latency_ms INTEGER NOT NULL DEFAULT 0,
  llm_latency_ms INTEGER NOT NULL DEFAULT 0,
  total_latency_ms INTEGER NOT NULL DEFAULT 0,
  input_tokens INTEGER,
  output_tokens INTEGER,
  estimated_cost_usd REAL
);

CREATE VIRTUAL TABLE dictations_fts USING fts5(
  raw_transcript,
  final_text,
  mode_name,
  active_app_name,
  content='dictations',
  content_rowid='rowid'
);
```

---

## 5. Tauri IPC Contract (Commands & Events)

All JSON payloads serialize in `camelCase`. Source of truth:
- Rust: `src-tauri/src/domain/mod.rs`
- TypeScript: `src/types/ipc.ts`

### Core Events (Rust → Frontend)
| Event Name | Payload | Cadence |
|---|---|---|
| `ear://pipeline-state` | `PipelineStateEvent` (`state`, `modeId`, `modeName`, `elapsedMs`, `confirmCancel`, `error`) | On state transition |
| `ear://audio-level` | `AudioLevelEvent` (`rms`, `peak`, `bars: number[]`) | ~30Hz while recording |
| `ear://model-download` | `ModelDownloadProgress` (`modelId`, `downloadedBytes`, `totalBytes`, `status`, `error`) | Throttled ~10Hz during download |
| `ear://dictation-complete` | `DictationRecord` | After delivery/error |
| `ear://audio-device-changed` | `{ activeDevice: string, availableDevices: AudioDeviceInfo[] }` | On hot-plug |

### Command Groups (Frontend → Rust)
- **System / Health:** `health_check`, `get_pipeline_state`, `get_permissions_status`, `request_permission`
- **Pipeline Controls:** `start_recording`, `stop_recording`, `cancel_recording`, `set_active_mode`, `paste_last_transcription`
- **Settings & Audio:** `get_settings`, `update_settings`, `list_audio_devices`, `test_sound_cue`
- **Modes:** `list_modes`, `save_mode`, `delete_mode`, `export_mode_json`, `import_mode_json`, `list_running_apps`
- **Providers & Secrets:** `list_providers`, `save_provider`, `set_provider_api_key`, `delete_provider_api_key`, `has_provider_api_key`, `test_provider_connection`, `discover_ollama_models`
- **Local Models:** `list_local_models`, `download_local_model`, `cancel_model_download`, `delete_local_model`, `unload_loaded_models`
- **Vocabulary & Replacements:** `list_vocabulary`, `save_vocabulary`, `list_replacements`, `save_replacements`, `preview_replacements`
- **History & Reprocessing:** `query_history`, `get_dictation`, `reprocess_dictation`, `delete_dictation`, `clear_history`, `get_usage_summary`, `read_audio_base64` (or asset protocol)

---

## 6. Security & Privacy Architecture

1. **Keyring-Only Credentials:** API keys enter Rust directly from the Settings input and are saved immediately via `keyring::Entry::new("com.ear.app", &provider_id)`. Frontend only receives `hasApiKey: boolean` — keys are never returned back to the webview after saving.
2. **Offline-First Guarantee:** When a Mode uses a Local STT model + No LLM (or Local Ollama/LM Studio), **zero outbound network requests** are ever made during dictation.
3. **No Telemetry / No Analytics:** Ear includes zero crash-reporting or analytics SDKs.
4. **No Clipboard Context Leaks:** Selected text is captured only when the active Mode explicitly enables `useSelectedText`. User clipboard is never sent to any AI provider; clipboard contents are snapshotted and restored locally purely for reliable auto-paste.

---

## 7. Architectural Decision Log

| Date | Decision | Rationale |
|---|---|---|
| 2026-12-01 | Tauri v2 (Rust + React 19/TS/Tailwind v4) | Native performance, small binary, direct Rust bindings for `whisper.cpp`/ONNX/`cpal`/Win32/Cocoa without Electron overhead. |
| 2026-12-01 | `transcribe-rs` for both Local Whisper and Parakeet TDT | Single `SpeechModel` abstraction over `whisper-cpp` and `ort` ONNX with opt-in GPU feature flags. |
| 2026-12-01 | Native `WH_KEYBOARD_LL` (Win) + `CGEventTap` (macOS) over `tauri-plugin-global-shortcut` | True Push-to-Talk hold/release timing, single-modifier keys, and avoids Apple Silicon `rdev` TSM thread crashes. |
| 2026-12-01 | `tauri-nspanel` (macOS) + `WS_EX_NOACTIVATE` (Win) for HUD | Guarantees floating HUD never steals cursor focus from target app or breaks macOS full-screen spaces. |
| 2026-12-01 | Batch-on-stop only (no live streaming) | Eliminates streaming word-flicker & WebSocket complexity while keeping Parakeet/Whisper Turbo/BYOK latency sub-second. |
| 2026-12-01 | `windows = 0.62` in lock-step with Tauri 2.13 | Keeps `HWND` and Win32 types identical across Ear/Tauri and avoids unsafe cross-version handle casts. |
| 2026-12-01 | Thread-local hotkey engines + bounded action channels | Win32/CGEvent callbacks perform pure chord matching and `try_send` only: no mutex waits, Tauri calls, logging, or pipeline work inside OS hooks. |
| 2026-12-01 | UIA/AX first, clipboard fallback bounded to 120ms | Selected text normally never touches the clipboard; fallback uses a unique sentinel, restores on every exit, and skips capture when the safe deadline is exhausted. |
| 2026-12-01 | Serialized canonical clipboard snapshots | Arboard text/image snapshots are sufficient for v1 paste/selection preservation; operations are process-serialized, delayed restore requires exact output equality, and Ear-written text is excluded from Windows clipboard history/cloud. Rich multi-format binary fidelity is not claimed. |
| 2026-12-01 | Tauri non-focusable HUD + native style/panel hardening | `set_focusable(false)` plus `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` on Windows and a non-activating all-spaces `NSPanel` on macOS prevents focus theft without fighting the window runtime. |
| 2026-12-01 | Main-thread AppKit boundary | NSPanel conversion/visibility and every NSPasteboard-backed arboard operation execute on the main thread/main dispatch queue; background workers exchange only owned Rust data. |
| 2026-12-01 | Atomic per-monitor HUD placements | Physical-pixel positions are clamped to each monitor's work area and persisted through the existing atomic settings store on hide/resize/shutdown, avoiding per-mousemove disk writes. |
