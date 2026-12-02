# Ear — Live Project State Dashboard

> **READ THIS FIRST** at the start of every `<see state → plan next wave → implement wave → update state>` cycle.
> Canonical machine-readable tracker: `tracker/ROADMAP.json` (verify with `bun run tracker:check`).

## Current Status
- **Phase:** Complete (v1.0.0 Delivered)
- **Active Wave:** None (All waves `W0`–`W8` completed)
- **Next Wave:** None
- **Completed Waves:** Setup / Architecture / Repo Scaffold; `W0` (`dc02ddb`); `W1` (`cad5ade`); `W2` (`2125794`); `W3` (`67a427b`); `W4` (`fe51f1f`); `W5` (`400e255`); `W6` (`408302f`); `W7` (`78d9bcc`); `W8` (`e2a94f9`)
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
| `W8` | Onboarding, Settings Polish, Packaging & Final v1 QA | `done` (`e2a94f9`) | [wave-08.md](./waves/wave-08.md) |

## Host Environment Snapshot (Windows)
- **Installed:** `git`, `node` (v24.19.0), `npm`, `bun`, `Visual Studio 2022` (includes `cmake.exe` under `CommonExtensions\Microsoft\CMake\CMake\bin`), `winget`
- **Rust:** `rustup` stable MSVC; `rustc` / `cargo` 1.100.1; `clippy` and `rustfmt` installed; `--features local-all` (`transcribe-rs 0.3.12` + `whisper-rs` + `ort 2.0.0-rc.12`) compiles & passes `clippy` with VS2022 CMake on `PATH`
- **Optional GPU Notes:** `gpu-directml` (`ort-sys 2.0.0-rc.12` `copy-dylibs`) panics on Windows `target/debug/build` layout unless `ORT_LIB_PATH` / Developer Mode symlink works; `gpu-vulkan` requires LunarG Vulkan SDK (`VULKAN_SDK`)

## Active Blockers / Open Decisions
- None for W0–W5. W5 default + `--features local-all` checks, unit/loopback/lifecycle tests, and browser smoke pass. Real downloaded weights and macOS runtime remain external host/download boundaries.
- `Cargo.lock` pins `ort` / `ort-sys` at `2.0.0-rc.12` for `transcribe-rs 0.3.12` compatibility (upstream `2.0.0-rc.15` changed `Session::builder` arity).
- Windows HUD styles were verified live; programmatic UIA Invoke can still focus the HUD, and physical-click focus remains a host UI-test boundary.
- During W0 native tray Quit, the outer Tauri dev wrapper logged a WebView2 class-unregister warning after exit; recheck packaged shutdown in W8.

## Handoff Notes / Release Readiness
1. All Ear v1.0.0 waves (`W0`–`W8`, `33/33` tasks) are complete and verified on the Windows host (`105` headless unit/loopback/storage tests pass; `--features local-all` compiles cleanly with VS2022 CMake; `clippy --all-targets -- -D warnings`, `typecheck`, `vite build`, `tracker:check`, and browser/native smokes pass).
2. macOS runtime execution, real microphone hardware tests, and installer packaging (`tauri build`) remain host/release-runner validation steps on target macOS 13+ and Windows release environments.
