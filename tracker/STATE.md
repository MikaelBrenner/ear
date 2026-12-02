# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Wave Complete — Ready for W5
- **Active Wave:** None
- **Next Wave:** `W5` — Local Model Manager & Embedded Inference (Whisper + Parakeet) (create `tracker/waves/wave-05.md` in plan phase)
- **Completed Waves:** Setup / Architecture / Repo Scaffold; `W0` (`dc02ddb`); `W1` (`cad5ade`); `W2` (`2125794`); `W3` (`67a427b`); `W4` (`fe51f1f`)
- **Last Updated:** 2026-12-02

## Wave Progress Summary
| Wave | Name | Status | Plan / Log |
|---|---|---|---|
| `W0` | Toolchain Bootstrap & Runnable Tauri v2 Shell | `done` (`dc02ddb`) | [wave-00.md](./waves/wave-00.md) |
| `W1` | Domain Models, Storage Layer & Secret Vault | `done` (`cad5ade`) | [wave-01.md](./waves/wave-01.md) |
| `W2` | Audio Engine, Mic Hot-Plug & Sound Cues | `done` (`2125794`) | [wave-02.md](./waves/wave-02.md) |
| `W3` | Platform Layer: Hotkeys, Non-Activating HUD, Context & Auto-Paste | `done` (`67a427b`) | [wave-03.md](./waves/wave-03.md) |
| `W4` | Cloud BYOK Providers, Post-Processing & Core Dictation Pipeline | `done` (`fe51f1f`) | [wave-04.md](./waves/wave-04.md) |
| `W5` | Local Model Manager & Embedded Inference (Whisper + Parakeet) | `pending` | `tracker/waves/wave-05.md` |
| `W6` | Modes Studio, App Auto-Activation & Vocabulary/Replacements UI | `pending` | `tracker/waves/wave-06.md` |
| `W7` | History Explorer, Audio Playback, Reprocessing & BYOK Telemetry | `pending` | `tracker/waves/wave-07.md` |
| `W8` | Onboarding, Settings Polish, Packaging & Final v1 QA | `pending` | `tracker/waves/wave-08.md` |

## Host Environment Snapshot (Windows)
- **Installed:** `git`, `node` (v24.19.0), `npm`, `bun`, `Visual Studio 2022`, `winget`
- **Rust:** `rustup` stable MSVC; `rustc` / `cargo` 1.100.1; `clippy` and `rustfmt` installed; Cargo + MSVC linker verified
- **Needed before Wave 5 (`local-whisper`):** `CMake` + `LLVM/clang` (+ optional Vulkan SDK for `gpu-vulkan`)

## Active Blockers / Open Decisions
- None for W0–W4. W4 backend/frontend gates, browser mock smoke, and Windows native startup/HUD smoke pass. macOS runtime verification requires a macOS host.
- Windows HUD styles were verified live. Programmatic UIA Invoke can still focus the HUD; global-pointer verification is unavailable, so physical-click focus behavior remains a host/UI-test boundary.
- During W0 native tray Quit, the outer Tauri dev wrapper logged a WebView2 class-unregister warning after the Ear process exited; recheck packaged shutdown in W8.
- W4 `MockHttpServer` explicitly forces accepted Windows loopback sockets back to blocking mode (`set_nonblocking(false)`) and handles premature EOF cleanly so concurrent `cargo test` runs stay deterministic.

## Handoff Notes for the Implementation Coordinator
1. Follow `AGENTS.md` strictly (`<see state → plan next wave → implement wave → update state>`).
2. Plan **`W5`** using `tracker/waves/TEMPLATE.md`; map `W5-T1`…`W5-T4` to exact files, parallel groups, and verification exits before setting it `in_progress`.
3. Check/install `CMake` + `LLVM/clang` if missing before checking `--features local-all`; keep `transcribe-rs` behind `local-whisper` / `local-parakeet` / GPU Cargo features so default checks remain fast.
4. Wire `LocalWhisperProvider` & `LocalParakeetProvider` into `providers::stt_provider`, implement the resumable SHA-256 catalog downloader (`ear://model-download`), idle unload manager, and `ModelsApp.tsx` UI.
5. Keep all tests headless (loopback HTTP for downloader resume/SHA-256, mock engines for lifecycle/unload) with zero unsolicited network model downloads, and run all gates before committing W5.
