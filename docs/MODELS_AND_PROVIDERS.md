# Ear — Local Models & BYOK Provider Specification

## 1. Local Speech-to-Text Model Catalog (Wave 5)

All local models run in-process via `transcribe-rs` (Cargo feature-gated: `local-whisper` and `local-parakeet`) and download on demand with resumable HTTP range requests + SHA-256 verification.

### A. Local Whisper Models (`whisper.cpp` GGML/GGUF)
Multilingual (100+ languages), supports fixed language, auto-detect, translate-to-English, and `initial_prompt` vocabulary biasing.

| Model ID | Display Name | Quantization | Disk Size | Est. RAM/VRAM | Speed | Accuracy | Notes |
|---|---|---|---|---|---|---|---|
| `whisper-tiny` | Whisper Tiny | Q8_0 / F16 | ~75 MB | ~250 MB | Fastest | Basic | Instant CPU fallback |
| `whisper-base` | Whisper Base | Q8_0 / F16 | ~142 MB | ~350 MB | Very Fast | Good | Lightweight daily driver |
| `whisper-small` | Whisper Small | Q5_1 / F16 | ~190–466 MB | ~650 MB | Fast | Very Good | Strong CPU/iGPU balance |
| `whisper-medium` | Whisper Medium | Q5_0 | ~539 MB | ~1.4 GB | Moderate | High | Strong non-English accuracy |
| `whisper-large-v3-turbo-q5` | Whisper Large v3 Turbo (Q5) | Q5_0 | ~574 MB | ~1.5 GB | Fast (GPU) | Very High | **Recommended multilingual default** |
| `whisper-large-v3-turbo-q8` | Whisper Large v3 Turbo (Q8) | Q8_0 | ~874 MB | ~2.0 GB | Fast (GPU) | Highest | Best multilingual quality/speed ratio |

### B. Local Fast ASR Models (NVIDIA Parakeet TDT via ONNX Runtime)
Blazing-fast on CPU and GPU (CoreML / DirectML), includes built-in capitalization and punctuation.

| Model ID | Display Name | Quantization | Disk Size | Est. RAM | Languages | Notes |
|---|---|---|---|---|---|---|
| `parakeet-tdt-0.6b-v2-int8` | NVIDIA Parakeet TDT v2 (Int8) | Int8 ONNX | ~660 MB | ~1.1 GB | English | **Recommended English speed king** (<200ms typical) |
| `parakeet-tdt-0.6b-v3-int8` | NVIDIA Parakeet TDT v3 (Int8) | Int8 ONNX | ~670 MB | ~1.2 GB | 25 European languages | Ultra-fast multilingual European ASR |

### C. Hardware Acceleration & Idle Unload
- **Windows:** Whisper uses `whisper-vulkan` (NVIDIA/AMD/Intel) with automatic CPU fallback; Parakeet uses `ort-directml` / CPU.
- **macOS:** Whisper uses `whisper-metal` (Apple Silicon); Parakeet uses `ort-coreml` / CPU.
- **Memory Hygiene:** `ModelManager` caches the active loaded model in memory for instant subsequent dictations and drops it automatically after `settings.modelIdleUnloadMinutes` (default `10`, configurable `0` = never unload, or manual "Unload Now" button).

---

## 2. Cloud BYOK Speech-to-Text Providers (Wave 4)

| Provider ID | Endpoint / Protocol | Models | Vocabulary Support | Notes |
|---|---|---|---|---|
| `openai` | `POST https://api.openai.com/v1/audio/transcriptions` (multipart WAV) | `gpt-4o-transcribe`, `gpt-4o-mini-transcribe`, `whisper-1` | `prompt` field | Supports `language` ISO-639-1 |
| `gemini` | `POST https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent` | `gemini-2.5-flash`, `gemini-2.5-flash-lite` | System instruction + vocab list | Sends inline base64 WAV + strict transcription prompt |
| `openai-compat-stt` | `POST {baseUrl}/audio/transcriptions` (multipart WAV) | User-configured slug (e.g. Groq `whisper-large-v3-turbo`) | `prompt` field | Optional API key (allows local `speaches` / `faster-whisper-server`) |

---

## 3. Language Model (LLM) Post-Processing Providers (Wave 4)

| Provider ID | Kind | Endpoint / Protocol | Suggested Models | Token Metrics |
|---|---|---|---|---|
| `openai` | Cloud BYOK | `POST https://api.openai.com/v1/chat/completions` | `gpt-4.1-mini`, `gpt-4o-mini`, `gpt-4.1` | `usage.prompt_tokens`, `usage.completion_tokens` |
| `anthropic` | Cloud BYOK | `POST https://api.anthropic.com/v1/messages` (`x-api-key`, `anthropic-version: 2023-06-01`) | `claude-haiku-4-5`, `claude-sonnet-4-5` | `usage.input_tokens`, `usage.output_tokens` |
| `gemini` | Cloud BYOK | `POST https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent` | `gemini-2.5-flash-lite`, `gemini-2.5-flash` | `usageMetadata.promptTokenCount`, `candidatesTokenCount` |
| `ollama` | Local Server | Discovery: `GET {baseUrl}/api/tags`; Chat: `POST {baseUrl}/v1/chat/completions` (default `http://localhost:11434`) | Auto-discovered local models (`qwen2.5:3b`, `llama3.2:3b`, `gemma3:4b`, etc.) | Optional prompt/eval counts; `$0.00` cost |
| `openai-compat-llm` | Custom / Local / Aggregator | `POST {baseUrl}/chat/completions` | Any slug (LM Studio `localhost:1234/v1`, OpenRouter, Groq, xAI, DeepSeek) | Standard OpenAI `usage` object |

---

## 4. Prompt Composition Contract

When a Mode has an LLM configured, `PromptComposer` constructs deterministic, prompt-injection-resistant messages:

- **System Message:**
  1. Base Ear guardrail: *"You are a voice dictation post-processor. Return ONLY the final text to paste into the user's application — no preamble, no quotes, no commentary."*
  2. Mode's `systemPrompt` (from Mode JSON).
  3. Optional `Custom Vocabulary` block (when non-empty): *"Prefer these exact spellings when phonetically matched: ..."*
  4. Optional `Active App Context` block (when `mode.context.useActiveApp == true`): App name & window title.
- **User Message:**
  - If `mode.context.useSelectedText == true` and non-empty: wraps `<selected_text>...</selected_text>` alongside `<spoken_transcript>...</spoken_transcript>`.
  - Otherwise: wraps `<spoken_transcript>...</spoken_transcript>`.

---

## 5. Starter Modes Specification (Seeded in Wave 1)

| Mode ID | Name | LLM Enabled | Context Flags | Prompt Behavior |
|---|---|---|---|---|
| `raw-voice` | Raw Voice | No | None | Pure STT output + deterministic text replacements only. |
| `message` | Message | Optional (user's default LLM) | `useActiveApp: true` | Removes filler words ("um", "uh", stutters), fixes punctuation/capitalization, respects spoken formatting ("new line", "new paragraph"), preserves natural casual voice. |
| `email` | Email | Yes | `useActiveApp: true` | Formats into clean email structure (greeting, crisp paragraphs, appropriate sign-off), respects configured tone (`casual` / `neutral` / `formal`). |
| `note` | Note | Yes | `useActiveApp: false` | Cleans speech into structured Markdown notes with clear headings/bullets and extracted action items when present. |
| `super` | Super | Yes | `useActiveApp: true`, `useSelectedText: true` | Adaptive assistant: if `<selected_text>` is present, applies the spoken instruction to transform/reply to it; otherwise adapts tone and formatting to match the active application (code/IDE, chat, email, docs). |
