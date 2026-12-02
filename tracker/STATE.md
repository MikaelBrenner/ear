# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Update State (Ready for W8)
- **Active Wave:** None (`W7` completed)
- **Next Wave:** `W8` — Onboarding, Settings Polish, Packaging & Final v1 QA
- **Completed Waves:** Setup / Architecture / Repo Scaffold; `W0` (`dc02ddb`); `W1` (`cad5ade`); `W2` (`2125794`); `W3` (`67a427b`); `W4` (`fe51f1f`); `W5` (`400e255`); `W6` (`408302f`); `W7` (`78d9bcc`)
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
| `W7` | History Explorer, Audio Playback, Reprocessing & BYOK Telemetry | `done` (`78d9bcc`) | [wave-07.md](./waves/wave-07.md) |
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
2. Next and final wave is **`W8`** (Onboarding, Settings Polish, Packaging & Final v1 QA): inspect `src-tauri/tauri.conf.json`, `src-tauri/icons/`, `src-tauri/capabilities/`, `platform/{windows,macos}.rs`, plan `tracker/waves/wave-08.md`, then set `W8` `in_progress`.
3. Deliver `W8-T1` (First-Run Onboarding Wizard: permissions, mic check, hotkey config, quick local model or BYOK setup, live test dictation box, persisted `onboardingCompleted`), `W8-T2` (`SettingsApp.tsx` with hotkey recorder, sound cues, HUD preferences, clipboard delay, idle unload, Launch at Login OS toggle, portable Data Dir export/backup — applied live cleanly on `update_settings`), and `W8-T3` (Windows NSIS/MSI + macOS DMG/Info.plist/entitlements/icons + tray polish + full v1 PRD checklist & QA).
4. Run all verification gates including `--features local-all`, browser smoke (`Onboarding` + `Settings`), and native `ear.exe` smoke (cleaning `%APPDATA%\Ear` afterward) before committing `W8`.
