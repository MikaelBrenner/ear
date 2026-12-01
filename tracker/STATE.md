# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Wave Complete — Ready for W4
- **Active Wave:** None
- **Next Wave:** `W4` — Cloud BYOK Providers, Post-Processing & Core Dictation Pipeline (create `tracker/waves/wave-04.md` in plan phase)
- **Completed Waves:** Setup / Architecture / Repo Scaffold; `W0` (`dc02ddb`); `W1` (`cad5ade`); `W2` (`2125794`); `W3` (`67a427b`)
- **Last Updated:** 2026-12-01

## Wave Progress Summary
| Wave | Name | Status | Plan / Log |
|---|---|---|---|
| `W0` | Toolchain Bootstrap & Runnable Tauri v2 Shell | `done` (`dc02ddb`) | [wave-00.md](./waves/wave-00.md) |
| `W1` | Domain Models, Storage Layer & Secret Vault | `done` (`cad5ade`) | [wave-01.md](./waves/wave-01.md) |
| `W2` | Audio Engine, Mic Hot-Plug & Sound Cues | `done` (`2125794`) | [wave-02.md](./waves/wave-02.md) |
| `W3` | Platform Layer: Hotkeys, Non-Activating HUD, Context & Auto-Paste | `done` (`67a427b`) | [wave-03.md](./waves/wave-03.md) |
| `W4` | Cloud BYOK Providers, Post-Processing & Core Dictation Pipeline | `pending` | `tracker/waves/wave-04.md` |
| `W5` | Local Model Manager & Embedded Inference (Whisper + Parakeet) | `pending` | `tracker/waves/wave-05.md` |
| `W6` | Modes Studio, App Auto-Activation & Vocabulary/Replacements UI | `pending` | `tracker/waves/wave-06.md` |
| `W7` | History Explorer, Audio Playback, Reprocessing & BYOK Telemetry | `pending` | `tracker/waves/wave-07.md` |
| `W8` | Onboarding, Settings Polish, Packaging & Final v1 QA | `pending` | `tracker/waves/wave-08.md` |

## Host Environment Snapshot (Windows)
- **Installed:** `git`, `node` (v24.19.0), `npm`, `bun`, `Visual Studio 2022`, `winget`
- **Rust:** `rustup` stable MSVC; `rustc` / `cargo` 1.100.1; `clippy` and `rustfmt` installed; Cargo + MSVC linker verified
- **Needed before Wave 5 (`local-whisper`):** `CMake` + `LLVM/clang` (+ optional Vulkan SDK for `gpu-vulkan`)

## Active Blockers / Open Decisions
- None. W0–W3 backend/frontend gates and Windows runtime smoke tests pass. macOS runtime verification requires a macOS host.
- W2 uses portable 500ms cpal inventory polling plus immediate stream-error recovery; W3 adds matching Win32/CGEventTap hotkeys and UIA/AX integrations, with Apple sources type-checked through a temporary dependency-light crate.
- Windows HUD styles were verified live. Programmatic UIA Invoke can still focus the HUD; global-pointer verification is unavailable, so physical-click focus behavior remains a host/UI-test boundary.
- During W0 native tray Quit, the outer Tauri dev wrapper logged a WebView2 class-unregister warning after the Ear process exited; recheck packaged shutdown in W8.

## Handoff Notes for the Implementation Coordinator
1. Follow `AGENTS.md` strictly (`<see state → plan next wave → implement wave → update state>`).
2. Plan **`W4`** using `tracker/waves/TEMPLATE.md`; map `W4-T1`…`W4-T4` to exact files, parallel groups, and verification exits before setting it `in_progress`.
3. Implement mock-tested cloud STT/LLM adapters, PromptComposer/replacements/cost estimation, the complete dictation orchestrator, and Providers/API Keys UI per `docs/ARCHITECTURE.md` and `docs/MODELS_AND_PROVIDERS.md`.
4. `AppState` owns audio/hotkey/context/paste/permission traits. W4 must activate hotkeys, persist WAV+pending history before network calls, use write-only keyring secrets, and reuse the existing HUD/pipeline events.
5. Keep provider tests on local mock servers with no live keys/network credentials; never log transcripts or API keys, run all gates, and commit cleanly after W4.
