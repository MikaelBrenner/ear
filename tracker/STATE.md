# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Wave Complete — Ready for W1
- **Active Wave:** None
- **Next Wave:** `W1` — Domain Models, Storage Layer & Secret Vault (create `tracker/waves/wave-01.md` in plan phase)
- **Completed Waves:** Setup / Architecture / Repo Scaffold; `W0` (`dc02ddb`)
- **Last Updated:** 2026-12-01

## Wave Progress Summary
| Wave | Name | Status | Plan / Log |
|---|---|---|---|
| `W0` | Toolchain Bootstrap & Runnable Tauri v2 Shell | `done` (`dc02ddb`) | [wave-00.md](./waves/wave-00.md) |
| `W1` | Domain Models, Storage Layer & Secret Vault | `pending` | `tracker/waves/wave-01.md` (create in plan phase) |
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
- None. W0 backend/frontend gates and Windows runtime smoke tests pass. macOS runtime verification requires a macOS host.
- During native tray Quit, the outer Tauri dev wrapper logged a WebView2 class-unregister warning after the Ear process exited; recheck packaged shutdown in W8.

## Handoff Notes for the Implementation Coordinator
1. Follow `AGENTS.md` strictly (`<see state → plan next wave → implement wave → update state>`).
2. Plan **`W1`** using `tracker/waves/TEMPLATE.md`; map `W1-T1`…`W1-T4` to exact files, parallel groups, and verification exits before setting it `in_progress`.
3. Implement SQLite FTS5 history, atomic portable JSON stores/seeds, keyring-only secrets, storage IPC, and headless mock-backed tests per `docs/ARCHITECTURE.md`.
4. Keep `src-tauri/src/domain/mod.rs` and `src/types/ipc.ts` synchronized (`camelCase`); restore `chrono` when W1 uses timestamps.
5. Never implement Deferred/Skipped scope; run all Rust/frontend/tracker gates and commit cleanly after W1.
