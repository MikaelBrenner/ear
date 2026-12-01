# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Initial Setup Complete — Ready for Implementation Coordinator
- **Active Wave:** None
- **Next Wave:** `W0` — Toolchain Bootstrap & Runnable Tauri v2 Shell (`tracker/waves/wave-00.md`)
- **Completed Waves:** Setup / Architecture / Repo Scaffold
- **Last Updated:** 2026-12-01

## Wave Progress Summary
| Wave | Name | Status | Plan / Log |
|---|---|---|---|
| `W0` | Toolchain Bootstrap & Runnable Tauri v2 Shell | `pending` (READY) | [wave-00.md](./waves/wave-00.md) |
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
- **Needed in Wave 0 (`W0-T1`):** `rustup` (`rustc` / `cargo` / `clippy` / `rustfmt`)
- **Needed before Wave 5 (`local-whisper`):** `CMake` + `LLVM/clang` (+ optional Vulkan SDK for `gpu-vulkan`)

## Active Blockers / Open Decisions
- None. Architecture, locked v1 scope (`docs/PRD.md`), and Tauri v2 + React/Rust skeleton are approved and verified on the frontend.

## Handoff Notes for the Implementation Coordinator
1. Follow `AGENTS.md` strictly (`<see state → plan next wave → implement wave → update state>`).
2. Start with **`W0`** (`tracker/waves/wave-00.md`): install/verify Rust (`rustup`), compile `src-tauri`, resolve `Cargo.lock`, wire System Tray + Main/HUD window lifecycle, and verify live `health_check` IPC.
3. Keep `src-tauri/src/domain/mod.rs` and `src/types/ipc.ts` strictly in sync (`camelCase`).
4. Never implement features marked Deferred to v2 or Skipped in `docs/PRD.md`.
5. Run `bun run tracker:check` after every state update and commit cleanly at the end of each wave.
