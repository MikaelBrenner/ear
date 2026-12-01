# AGENTS.md — Implementation Coordinator Operating Protocol

This repository (**Ear**) is structured for autonomous, resumable, wave-based delivery. Any coordinator or implementation agent picking up this repo MUST follow the exact loop and guardrails below.

---

## 1. The Implementation Loop

Every session runs this exact 4-phase cycle until all waves (`W0`–`W8`) in `tracker/ROADMAP.json` are `done`:

```
  ┌─────────────────────────────────────────────────────────────────────┐
  │  1. SEE STATE  ──►  2. PLAN NEXT WAVE  ──►  3. IMPLEMENT WAVE  ──►  │
  │                                                                     │
  │  ◄────────────────────  4. UPDATE STATE  ◄────────────────────────  │
  └─────────────────────────────────────────────────────────────────────┘
```

### Phase 1 — `see state`
Before writing any code or making plans, ALWAYS read:
1. `tracker/STATE.md` — current wave, last handoff notes, environment status, blockers/decisions.
2. `tracker/ROADMAP.json` — canonical task statuses, dependencies, and acceptance criteria.
3. The current or most recently active wave log in `tracker/waves/`.
4. `git status` and `git log -n 5 --oneline` — verify working tree cleanliness and recent commits.

Do **not** rely on prior memory or assumptions. The repository files are the single source of truth.

### Phase 2 — `plan next wave`
1. Identify the active `in_progress` wave, or the next `pending` wave whose `dependsOn` waves are all `done`.
2. Read the relevant sections of `docs/PRD.md`, `docs/ARCHITECTURE.md`, `docs/MODELS_AND_PROVIDERS.md`, and `docs/PLATFORM_NOTES.md`.
3. Create or refine `tracker/waves/wave-XX.md` (using `tracker/waves/TEMPLATE.md`) containing:
   - Wave goal and scope boundaries (what is explicitly NOT touched in this wave).
   - Ordered subtasks mapped 1:1 to task IDs in `tracker/ROADMAP.json`.
   - Exact files to create/modify.
   - Parallelization map (which subtasks touch disjoint modules and can be safely delegated to subagents).
   - Concrete verification commands & exit criteria.
4. Set the wave's status to `in_progress` in `tracker/ROADMAP.json` and `tracker/STATE.md`.

### Phase 3 — `implement wave`
1. Implement strictly against the contracts in `docs/ARCHITECTURE.md` and `docs/PRD.md`.
2. Keep Rust DTOs (`src-tauri/src/domain/`) and TypeScript types (`src/types/ipc.ts`) strictly synchronized (`camelCase` JSON serialization via `#[serde(rename_all = "camelCase")]`).
3. Maintain strict module & trait boundaries:
   - Never leak Win32/Cocoa code outside `src-tauri/src/platform/`.
   - Never write API keys to JSON, SQLite, or logs; always use `platform::secrets`.
   - Keep heavy native ML engines (`transcribe-rs`) behind Cargo feature flags (`local-whisper`, `local-parakeet`, GPU flags) so default checks stay fast and clean.
4. Write unit/integration tests for every new backend domain/storage/provider/postprocess module using mock trait implementations (tests must run headless without audio hardware, GPUs, or live API keys).
5. Run **all applicable verification gates** before finishing the wave:
   - `bun run typecheck`
   - `bun run build`
   - `cargo check --manifest-path src-tauri/Cargo.toml` (once Rust toolchain is installed in Wave 0)
   - `cargo test --manifest-path src-tauri/Cargo.toml`
   - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets`
   - `bun run tracker:check`

### Phase 4 — `update state`
Never leave a wave half-recorded. Before ending a wave or pausing a session:
1. Update every completed task's `status` (and wave `status`, `completedAt`, `commit`) in `tracker/ROADMAP.json`.
2. Update `tracker/STATE.md` (concise live summary: current wave, last completed wave, active blockers/decisions, environment notes, next wave instructions). Keep `STATE.md` short and scannable (<120 lines).
3. Append a **Completion & Verification Report** to `tracker/waves/wave-XX.md` (what shipped, commands run + results, deviations/decisions, and handoff notes for the next wave).
4. Run `bun run tracker:check` to confirm tracker integrity.
5. Make a clean commit with conventional commit syntax: `feat(wave-XX): <concise summary>` (or `chore(wave-XX): ...`).

---

## 2. Hard Scope Guardrails

Do **NOT** implement features marked **Deferred to v2** or **Skipped** in `docs/PRD.md`:
- **Skipped:** Live streaming / realtime partial text, Audio/Video file transcription, Meetings / system audio loopback & diarization, Clipboard context injection, Bundled local LLM runner (`llama.cpp` inside the app).
- **Deferred to v2:** Media ducking / auto-pause music, URL deep links (`ear://`), CLI, MCP Server, Window-title/URL auto-activation, Linux support.

If a real engineering blocker forces an architectural change, document the decision explicitly in `docs/ARCHITECTURE.md` (Decision Log section) AND in `tracker/STATE.md` so downstream agents stay aligned.

---

## 3. Coding Conventions & Quality Rules

- **Rust:** Rust 2021 edition, `thiserror` for typed errors (`EarError`), `tracing` for structured logs (never log raw API keys or user dictation content at INFO level), `serde` with `#[serde(rename_all = "camelCase")]` for all IPC payloads.
- **TypeScript / React:** Strict TypeScript (`noImplicitAny`, `strict: true`), functional React components, Tailwind CSS v4 utilities, Zustand for app state, all Tauri calls routed through `src/lib/tauri.ts`.
- **Cross-Platform Parity:** Whenever adding code in `src-tauri/src/platform/windows.rs`, ALWAYS maintain the matching trait implementation in `src-tauri/src/platform/macos.rs` (and verify compile compatibility via clean `#[cfg(target_os = ...)]` separation).
- **Zero Plaintext Secrets:** All provider API keys go through `SecretStore` (`keyring`). Config files store only `providerId`, `baseUrl`, `model`, and non-secret metadata.
