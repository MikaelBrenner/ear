# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Wave Complete — Ready for W2
- **Active Wave:** None
- **Next Wave:** `W2` — Audio Engine, Mic Hot-Plug & Sound Cues (create `tracker/waves/wave-02.md` in plan phase)
- **Completed Waves:** Setup / Architecture / Repo Scaffold; `W0` (`dc02ddb`); `W1` (`cad5ade`)
- **Last Updated:** 2026-12-01

## Wave Progress Summary
| Wave | Name | Status | Plan / Log |
|---|---|---|---|
| `W0` | Toolchain Bootstrap & Runnable Tauri v2 Shell | `done` (`dc02ddb`) | [wave-00.md](./waves/wave-00.md) |
| `W1` | Domain Models, Storage Layer & Secret Vault | `done` (`cad5ade`) | [wave-01.md](./waves/wave-01.md) |
| `W2` | Audio Engine, Mic Hot-Plug & Sound Cues | `pending` | `tracker/waves/wave-02.md` |
| `W3` | Platform Layer: Hotkeys, Non-Activating HUD, Context & Auto-Paste | `pending` | `tracker/waves/wave-03.md` |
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
- None. W0/W1 backend/frontend gates and Windows runtime smoke tests pass. macOS runtime verification requires a macOS host.
- During W0 native tray Quit, the outer Tauri dev wrapper logged a WebView2 class-unregister warning after the Ear process exited; recheck packaged shutdown in W8.

## Handoff Notes for the Implementation Coordinator
1. Follow `AGENTS.md` strictly (`<see state → plan next wave → implement wave → update state>`).
2. Plan **`W2`** using `tracker/waves/TEMPLATE.md`; map `W2-T1`…`W2-T4` to exact files, parallel groups, and verification exits before setting it `in_progress`.
3. Implement cpal capture, 16kHz mono resampling/pre-roll/WAV, lock-free 30Hz levels, device fallback/hot-plug recovery, and non-blocking sound cues per `docs/ARCHITECTURE.md` and `docs/PLATFORM_NOTES.md`.
4. Reuse `AppState` storage/config/secret traits from W1; keep audio tests headless with synthetic samples and mock device boundaries, and keep OS-specific code inside `platform/`.
5. Never implement Deferred/Skipped scope; run all Rust/frontend/tracker gates and commit cleanly after W2.
