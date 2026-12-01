# Superwhisper Feature Research Reference

> Distilled reference from pre-project research on **Superwhisper** (Free & Pro across macOS & Windows) used to scope **Ear v1**.

## 1. Superwhisper Architecture Overview

Superwhisper splits dictation into two decoupled stages:
1. **Voice Model (Speech-to-Text):** Local on-device models (Whisper variants, NVIDIA Parakeet, Cohere Transcribe) OR cloud models (`S1-Voice`, `Ultra`, Deepgram Nova 3, ElevenLabs Scribe v2).
2. **Language Model (Post-Processing):** Local (`S1-mini`, Ollama, LM Studio) OR cloud LLMs (OpenAI, Claude, Gemini, Grok, OpenAI-compatible) guided by **Mode** system prompts and environmental context.

## 2. Feature Comparison Matrix (Superwhisper vs Ear v1)

| Superwhisper Feature | Superwhisper Tier | Ear v1 Decision |
|---|---|---|
| Unlimited local Whisper dictation | Free | **IN v1** (`whisper.cpp` via `transcribe-rs`) |
| Local fast ASR (NVIDIA Parakeet) | Pro | **IN v1** (Parakeet TDT v2/v3 ONNX via `transcribe-rs`) |
| Cloud STT models | Pro (subscription) | **IN v1 — True BYOK** (OpenAI, Gemini, OpenAI-compat) |
| Cloud LLM post-processing (Modes) | Pro (subscription / limited BYOK) | **IN v1 — True BYOK** (OpenAI, Anthropic, Gemini, OpenAI-compat) |
| External Local LLMs (Ollama / LM Studio) | Pro | **IN v1** (Ollama auto-discovery + localhost OpenAI-compat) |
| Bundled in-app tiny LLM (`S1-mini`) | Pro | **Skipped** (use Ollama/LM Studio or BYOK) |
| Built-in + Custom Modes (JSON-backed) | Free (2 raw) / Pro (unlimited AI) | **IN v1** (5 starter Modes + unlimited Custom Modes) |
| App-based Mode Auto-Activation | Pro | **IN v1** (process name / bundle ID) |
| Browser URL / Window-title Auto-Activation | Pro | **Deferred to v2** |
| Context: Active App + Selected Text | Pro | **IN v1** |
| Context: Clipboard injection | Pro | **Skipped** (avoids unintended clipboard leakage) |
| Custom Vocabulary & Text Replacements | Free | **IN v1** |
| Local History + Audio Archive + Reprocess | Free/Pro | **IN v1** (+ BYOK latency/token/cost metrics) |
| Hybrid Hotkeys (Toggle + PTT + Cancel) | Free | **IN v1** |
| Floating Non-Activating HUD + Waveform | Free | **IN v1** (Mini/Full + multi-monitor memory) |
| Sound Cues & Resilient Mic Selection | Free | **IN v1** (improved hot-plug resilience) |
| Media Ducking / Auto-Pause Music | Free/Pro | **Deferred to v2** |
| Live Streaming / Realtime Partial Text | Pro | **Skipped** (fast batch-on-stop chosen for simplicity & reliability) |
| Audio / Video File Transcription | Pro | **Skipped** |
| Meetings & System Audio + Diarization | Pro | **Skipped** |
| Deep Links, CLI, MCP Server | Pro (mostly macOS) | **Deferred to v2** |

## 3. Superwhisper Pain Points Addressed Directly by Ear
- **Zero subscription lock-in:** Full BYOK for both Stage 1 STT and Stage 2 LLM from day one.
- **Equal Windows + macOS priority:** Native low-level hooks and non-activating overlays designed cleanly for both OSes.
- **Audio device hot-plug resilience:** Graceful recovery when Bluetooth/USB mics disconnect.
- **Clipboard preservation:** Auto-paste restores the user's clipboard instead of clobbering it.
- **Transparent BYOK metrics:** Latency breakdown, tokens, and estimated API cost visible in History.
