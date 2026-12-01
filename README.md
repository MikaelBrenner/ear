# Ear

**Ear** is a fast, local-first, **BYOK (Bring Your Own Key)** desktop voice dictation and AI text-transformation app for **Windows and macOS** — built as a focused, subscription-free alternative to Superwhisper Pro.

## Core Capabilities (v1)

- **Two-Stage Dictation Pipeline (Batch-on-Stop):**
  - **Stage 1 — Speech-to-Text (Local + Cloud BYOK):**
    - Local embedded **Whisper** (`whisper.cpp`) and **NVIDIA Parakeet TDT** (ONNX Runtime) via `transcribe-rs`, with GPU acceleration (Vulkan/DirectML on Windows, Metal/CoreML on macOS) and configurable idle RAM/VRAM unloading.
    - Cloud BYOK **OpenAI**, **Google Gemini Audio**, and any **OpenAI-compatible** `/v1/audio/transcriptions` endpoint.
  - **Stage 2 — LLM Post-Processing (Cloud BYOK + External Local Servers):**
    - Cloud BYOK **OpenAI**, **Anthropic Claude**, **Google Gemini**, and any **OpenAI-compatible** `/v1/chat/completions` endpoint (OpenRouter, Groq, xAI, DeepSeek, etc.).
    - Local servers: **Ollama** (auto-discovery) and **LM Studio** / `llama-server`.
- **Modes & Auto-Activation:** 5 starter presets (`Raw Voice`, `Message`, `Email`, `Note`, `Super`) + unlimited portable JSON Custom Modes with app-based auto-activation.
- **Lightweight Context Awareness:** Active application + selected text at recording start (no clipboard context injection).
- **Custom Vocabulary & Text Replacements:** STT/LLM vocabulary hints plus deterministic literal/regex replacement rules.
- **Non-Intrusive Desktop UX:** Hybrid global hotkeys (tap = Toggle, hold = Push-to-Talk), non-focus-stealing floating HUD with waveform, clipboard-preserving auto-paste, resilient mic hot-plug recovery, and start/stop sound cues.
- **History, Reprocessing & BYOK Telemetry:** SQLite FTS5 searchable history, local audio archive with playback, one-click reprocessing through any model/mode, and per-dictation latency/token/cost stats.
- **Security:** API keys live exclusively in Windows Credential Manager / macOS Keychain — never plaintext on disk.

## Tech Stack

- **Desktop Shell & Backend:** Tauri v2 + Rust
- **Frontend UI:** React 19 + TypeScript + Vite + Tailwind CSS v4 + Zustand
- **Local Inference:** `transcribe-rs` (`whisper-cpp` + `onnx` Parakeet TDT), Cargo feature-gated
- **Storage:** SQLite (`rusqlite` + FTS5) + portable JSON configuration files + OS Keyring (`keyring`)

## Documentation & Agent Tracker

- [AGENTS.md](./AGENTS.md) — Implementation Coordinator protocol (`<see state → plan next wave → implement wave → update state>`)
- [tracker/STATE.md](./tracker/STATE.md) — Current project status, completed waves, and next-wave handoff
- [tracker/ROADMAP.json](./tracker/ROADMAP.json) — Canonical wave & task tracker
- [docs/PRD.md](./docs/PRD.md) — Locked v1 product specification & non-goals
- [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) — System architecture, state machine, trait contracts, and IPC schemas
- [docs/MODELS_AND_PROVIDERS.md](./docs/MODELS_AND_PROVIDERS.md) — Local model catalog, BYOK provider contracts, and cost table
- [docs/PLATFORM_NOTES.md](./docs/PLATFORM_NOTES.md) — Windows & macOS low-level implementation details

## Prerequisites

### Frontend (All Platforms)
- [Bun](https://bun.sh/) (or Node.js 22+)

### Rust / Tauri Backend
- **Rust toolchain** via [rustup](https://rustup.rs/) (stable)
- **Windows:** Visual Studio 2022 Build Tools (Desktop development with C++), WebView2 Runtime (pre-installed on Win 11). For Wave 5 local Whisper builds: CMake + LLVM/Clang (+ Vulkan SDK if building with `gpu-vulkan`).
- **macOS:** Xcode Command Line Tools (`xcode-select --install`). For Wave 5 local Whisper builds: CMake (`brew install cmake`). Metal is built in.

## Quick Commands

```bash
# Install frontend dependencies
bun install

# Type-check & build frontend UI
bun run typecheck
bun run build

# Validate the in-repo wave/task tracker
bun run tracker:check

# Run frontend-only preview in browser (uses mock IPC fallback)
bun run dev

# Run full Tauri v2 desktop app (requires Rust toolchain — Wave 0)
bun run tauri:dev

# Run Rust checks & tests
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```
