# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Update State (Ready for W7)
- **Active Wave:** None (`W6` completed)
- **Next Wave:** `W7` — History Explorer, Audio Playback, Reprocessing & BYOK Telemetry
- **Completed Waves:** Setup / Architecture / Repo Scaffold; `W0` (`dc02ddb`); `W1` (`cad5ade`); `W2` (`2125794`); `W3` (`67a427b`); `W4` (`fe51f1f`); `W5` (`400e255`); `W6` (`408302f`)
- **Last Updated:** 2026-12-02

## Wave Progress Summary
| Wave | Name | Status | Plan / Log |
|---|---|---|---|
| `W0` | Toolchain Bootstrap & Runnable Tauri v2 Shell | `done` (`dc02ddb`) | [wave-00.md](./waves/wave-00.md) |
| `W1` | Domain Models, Storage Layer & Secret Vault | `done` (`cad5ade`) | [wave-01.md](./waves/wave-01.md) |
| `W2` | Audio Engine, Mic Hot-Plug & Sound Cues | `done` (`2125794`) | [wave-02.md](./waves/wave-02.md) |
| `W3` | Platform Layer: Hotkeys, Non-Activating HUD, Context & Auto-Paste | `done` (`67a427b`) | [wave-03.md](./waves/wave-03.md) |
| `W4` | Cloud BYOK Providers, Post-Processing & Core Dictation Pipeline | `done` (`fe51f1f`) | [wave-04.md](./waves/wave-04.md) |
| `W5` | Local Model Manager & Embedded Inference (Whisper + Parakeet) | `done` (`400e255`) | [wave-05.md](./waves/wave-05.md) |
| `W6` | Modes Studio, App Auto-Activation & Vocabulary/Replacements UI | `done` (`408302f`) | [wave-06.md](./waves/wave-06.md) |
| `W7` | History Explorer, Audio Playback, Reprocessing & BYOK Telemetry | `pending` | `tracker/waves/wave-07.md` |
| `W8` | Onboarding, Settings Polish, Packaging & Final v1 QA | `pending` | `tracker/waves/wave-08.md` |

## Host Environment Snapshot (Windows)
- **Installed:** `git`, `node` (v24.19.0), `npm`, `bun`, `Visual Studio 2022` (includes `cmake.exe` under `CommonExtensions\Microsoft\CMake\CMake\bin`), `winget`
- **Rust:** `rustup` stable MSVC; `rustc` / `cargo` 1.100.1; `clippy` and `rustfmt` installed; `--features local-all` (`transcribe-rs 0.3.12` + `whisper-rs` + `ort 2.0.0-rc.12`) compiles & passes `clippy` with VS2022 CMake on `PATH`
- **Optional GPU Notes:** `gpu-directml` (`ort-sys 2.0.0-rc.12` `copy-dylibs`) panics on Windows `target/debug/build` layout unless `ORT_LIB_PATH` / Developer Mode symlink works; `gpu-vulkan` requires LunarG Vulkan SDK (`VULKAN_SDK`)

## Active Blockers / Open Decisions
- None for W0–W5. W5 default + `--features local-all` checks, unit/loopback/lifecycle tests, and browser smoke pass. Real downloaded weights and macOS runtime remain external host/download boundaries.
- `Cargo.lock` pins `ort` / `ort-sys` at `2.0.0-rc.12` for `transcribe-rs 0.3.12` compatibility (upstream `2.0.0-rc.15` changed `Session::builder` arity).
- Windows HUD styles were verified live; programmatic UIA Invoke can still focus the HUD, and physical-click focus remains a host UI-test boundary.
- During W0 native tray Quit, the outer Tauri dev wrapper logged a WebView2 class-unregister warning after exit; recheck packaged shutdown in W8.

## Handoff Notes for the Implementation Coordinator
1. Follow `AGENTS.md` strictly (`<see state → plan next wave → implement wave → update state>`).
2. Next up is **`W7`** (History Explorer, Audio Playback, Reprocessing & BYOK Telemetry): plan `tracker/waves/wave-07.md` first using `tracker/waves/TEMPLATE.md`, then set `W7` `in_progress`.
3. Backend (`W7-T1`): implement `DictationExecutor::reprocess` (STT+LLM from saved WAV when `overrideVoiceModel` differs or `rawTranscript` is empty; LLM-only/replacements from stored `rawTranscript` otherwise, without re-pasting), expose `commands/history.rs` (`query_history`, `get_dictation`, `reprocess_dictation`, `delete_dictation`, `clear_history`, `get_usage_summary`, `read_audio_base64`, `purge_audio_files_only`, `run_retention_purge`), and enforce `settings.retention` at startup & post-dictation.
4. Frontend (`W7-T2`, `W7-T3`): add typed wrappers + browser mocks in `src/types/ipc.ts` & `src/lib/tauri.ts`, build `src/windows/main/HistoryApp.tsx` (FTS5 search, filters, pagination, Raw vs Final diff, inline audio playback, Copy, Reprocess modal, Usage summary cards, Retention/Privacy controls), and wire into `MainApp.tsx`.
5. Run all Rust, TypeScript/Vite, browser smoke, and tracker gates before committing `W7`.
