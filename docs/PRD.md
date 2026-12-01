# Ear — Product Requirements Document (v1)

## 1. Vision & Goal

**Ear** is a fast, local-first, **BYOK (Bring Your Own Key)** desktop voice dictation and AI text-transformation app for **Windows and macOS**. It delivers the focused high-leverage core of **Superwhisper Pro** without subscription lock-in, cloud middlemen, or bloat.

### Success Criteria for v1
1. User can hold (Push-to-Talk) or tap (Toggle) a global hotkey in **any** Windows or macOS application, speak naturally, and receive clean, mode-formatted text pasted cleanly at their cursor without losing their clipboard or window focus.
2. Works **100% offline** with local embedded **Whisper** and **NVIDIA Parakeet** models (plus external local LLMs via Ollama / LM Studio), OR with **BYOK cloud APIs** (OpenAI, Anthropic Claude, Google Gemini, or any OpenAI-compatible STT/LLM endpoint), OR in **hybrid mode** (local audio STT + cloud BYOK LLM).
3. Every dictation is safely archived locally with searchable text, optional audio, latency/token/cost metrics, and **one-click reprocessing** through any other Voice Model or Mode.

---

## 2. Target Platforms
- **Windows 10 / 11** (x64, ARM64 where supported) — first-class citizen.
- **macOS 13+** (Apple Silicon & Intel) — first-class citizen, full feature parity from v1.

---

## 3. Focused v1 Feature Requirements

### F1. Core Dictation & Hotkeys
- **Hybrid Global Hotkey:** Configurable key or chord (including single-modifier support where OS permits).
  - Tap (`< holdThresholdMs`, default `300ms`) → **Toggle Mode** (stays recording until pressed again).
  - Hold (`>= holdThresholdMs`) → **Push-to-Talk Mode** (stops on key release).
  - Option to lock behavior to Toggle-only or PTT-only.
- **Cancel Recording Hotkey:** Default `Esc` while recording.
  - Recording `< 5s`: cancels immediately.
  - Recording `>= 5s`: prompts inline HUD confirmation ("Press Esc again to discard") to prevent accidental loss.
- **Cycle Mode Hotkey:** Switch active Mode even while recording (before stop).
- **Paste Last Transcription Hotkey:** Re-pastes the most recent successful transcription at the current cursor.

### F2. Floating Recording HUD & System Tray
- **Non-Focus-Stealing Overlay:** Always-on-top floating pill that NEVER steals keyboard focus from the active app (works over standard windows and macOS full-screen spaces).
- **Live Audio Waveform:** 30Hz mic input amplitude visualizer while recording (also acts as immediate mic-active check).
- **Mini vs Full View Toggle:** Compact pill vs expanded overlay showing active Mode badge (clickable switcher), recording timer, stop/cancel buttons, and processing/error states.
- **Position Memory:** Remembers user-dragged position per monitor.
- **System Tray / Menu Bar:** Quick Mode selector, Microphone selector, Open Dashboard, History, Pause/Resume hotkeys, Quit, Launch at Login toggle.

### F3. Audio Engine & Ergonomics
- **16kHz Mono Capture Pipeline:** Captures from selected mic (or "Follow System Default"), resamples cleanly to 16kHz mono float32, includes short pre-roll ring buffer (~250ms) so the first syllable is never clipped.
- **Resilient Mic Hot-Plug Recovery:** Automatically detects when a Bluetooth headset or USB mic disconnects/reconnects or system default changes and recovers cleanly without requiring an app restart.
- **Start / Stop Audio Cues:** Subtle built-in sound effects (e.g., Soft, Crisp, Mechanical, Off) with volume control.

### F4. Stage 1 — Speech-to-Text (Batch-on-Stop)
- **Local Embedded Whisper (`whisper.cpp`):** GGML/GGUF models (Tiny, Base, Small, Medium, Large-v3-turbo), 100+ languages, auto-detect / fixed language / translate-to-English, custom vocabulary `initial_prompt`, GPU acceleration (Vulkan on Windows, Metal on macOS, CPU fallback).
- **Local Embedded Fast ASR (NVIDIA Parakeet TDT):** ONNX Runtime (`parakeet-tdt-v2` English, `parakeet-tdt-v3` Multilingual int8), CoreML / DirectML / CPU acceleration, native punctuation & capitalization.
- **Cloud BYOK STT:**
  - **OpenAI:** `gpt-4o-transcribe`, `gpt-4o-mini-transcribe`, `whisper-1`.
  - **Google Gemini:** `gemini-2.5-flash` / `gemini-2.5-flash-lite` audio transcription.
  - **Generic OpenAI-Compatible STT:** Custom `baseUrl`, optional API key, model slug (supports Groq, self-hosted `faster-whisper-server` / `speaches`, etc.).
- **Local Model Manager:** In-app catalog showing disk size, RAM/VRAM estimate, language support, speed/accuracy rating; resumable downloads with progress & SHA-256 verification; delete & custom model storage directory; configurable **Idle Model Unload Timer** (default 10 min) to free RAM/VRAM.

### F5. Stage 2 — LLM Post-Processing
- **Cloud BYOK LLMs:**
  - **OpenAI** (GPT-4o / GPT-4.1 / GPT-5 / mini variants)
  - **Anthropic Claude** (Claude Haiku / Sonnet)
  - **Google Gemini** (Gemini Flash / Pro)
  - **Generic OpenAI-Compatible LLM** (OpenRouter, Groq, xAI, DeepSeek, custom proxies)
- **External Local LLM Servers:**
  - **Ollama** (automatic model discovery via `http://localhost:11434/api/tags`)
  - **LM Studio / llama-server** (localhost OpenAI-compatible)
- **Zero Plaintext Secrets:** API keys stored solely in OS Credential Manager / macOS Keychain.
- **Connection Tester:** One-click "Test Connection" button per provider in Settings.

### F6. Modes System & App Auto-Activation
- **5 Built-In Starter Modes:**
  1. **Raw Voice:** Pure STT output, zero LLM post-processing.
  2. **Message:** Casual, clean text for chat apps (removes filler words/stutters, fixes punctuation, obeys spoken cues like "new paragraph").
  3. **Email:** Structured professional email formatting (greeting, crisp paragraphs, sign-off) with Casual ↔ Formal tone instruction.
  4. **Note:** Organizes spoken thoughts into concise structured notes, bullet points, and action items.
  5. **Super:** Adaptive context-aware Mode that uses Active App + Selected Text to match tone, formatting, or transform/reply to highlighted text.
- **Unlimited Custom Modes:** Name, key/slug, icon/color, Voice Model, language/translate override, LLM Model (or None), custom system prompt, context toggles (`useActiveApp`, `useSelectedText`), and Auto-Activation rules.
- **Portable JSON Configs:** Every Mode is saved as a human-readable JSON file in `<data_dir>/modes/` with Import/Export support.
- **App-Based Auto-Activation:** Bind one or more apps (Windows `.exe` process name or macOS bundle ID) to a Mode; Ear automatically activates the matching Mode at recording start (while allowing manual override mid-dictation).

### F7. Lightweight Context Awareness
- **Active Application Context:** Captures foreground app name & window title at recording start and passes it to the LLM system prompt when enabled on the Mode.
- **Selected Text Context:** Captures currently highlighted text at recording start (via OS Accessibility / UI Automation with clipboard-safe fallback) so users can speak commands like *"rewrite this more concisely"* or *"translate this to Portuguese"*.

### F8. Custom Vocabulary & Deterministic Text Replacements
- **Custom Vocabulary:** User-managed list of proper nouns, acronyms, and technical terms injected into STT prompt hints (`initial_prompt` / `prompt`) and optionally into the LLM system prompt.
- **Text Replacements / Snippets:** Ordered deterministic rules applied after transcription/post-processing:
  - Case-insensitive literal match OR regex match.
  - Whole-word boundary option.
  - Live preview tester + CSV/JSON import & export.

### F9. Output Delivery & Clipboard Preservation
- **Auto-Paste at Cursor:** Snapshots current clipboard content → writes final text → synthesizes `Ctrl+V` / `Cmd+V` → waits configurable restore delay (default `150ms`) → restores previous clipboard content.
- **Graceful Fallback:** If paste fails or no target window can receive input, leaves output on clipboard and displays a brief "Copied to clipboard" HUD status.

### F10. History, Audio Archive, Reprocessing & BYOK Telemetry
- **SQLite FTS5 History:** Stores every dictation with ID, timestamp, status (`pending`, `completed`, `failed`), active mode, raw transcript, final output, error message, audio file path, and metrics.
- **Audio Archive:** Saves 16kHz mono WAV locally (unless user enables "Don't save audio files"). Audio playback directly in History.
- **One-Click Reprocess:** Re-run any saved recording through a different Voice Model and/or Mode without re-recording; updates or creates a new processed output cleanly.
- **BYOK Telemetry:** Tracks `audioDurationMs`, `sttLatencyMs`, `llmLatencyMs`, `totalLatencyMs`, `inputTokens`, `outputTokens`, and `estimatedCostUsd` (using a bundled editable pricing table; `$0.00` for local).
- **Retention Controls:** Auto-purge recordings older than N days or exceeding max count, one-click "Delete audio files only" or "Clear history".

---

## 4. Non-Goals & Deferred Roadmap

### Explicitly Deferred to v2
- Media ducking / auto-pausing Spotify/YouTube while recording.
- Power-user automation interfaces: URL Deep Links (`ear://`), CLI binary, MCP Server.
- Browser URL / Window-title regex auto-activation rules.
- Linux desktop support.

### Explicitly Out of Scope (Skipped)
- Live streaming / realtime partial text transcription while speaking.
- Pre-recorded audio/video file transcription.
- Meetings / system audio loopback recording & speaker diarization.
- Clipboard context injection into LLM prompts.
- Embedded in-process local LLM runner (`llama.cpp` inside the app binary).
