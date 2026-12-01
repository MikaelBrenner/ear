# Wave 01 — Domain Models, Storage Layer & Secret Vault

- **Wave ID:** `W1`
- **Status:** `done`
- **Depends On:** `W0`
- **Started:** 2026-12-01
- **Completed:** 2026-12-01
- **Commit:** `cad5ade35d36d046f4d2bb1bec08da6e0516e237`

## Goal & Scope Boundaries
- **Goal:** Implement persistent SQLite FTS5 history with migrations, filtering, usage aggregation, and retention purge; portable atomically-written JSON stores seeded with the five starter Modes and default pricing; OS keyring secrets; typed storage/secret IPC; and Zustand bootstrap.
- **Explicitly Out of Scope for This Wave:** Audio capture/cues (`W2`), native hotkeys/context/paste (`W3`), network providers and connection testing (`W4`), local model downloads/inference (`W5`), full Modes/Vocabulary editors (`W6`), History/Reprocess/retention UI and audio-file deletion workflows (`W7`), and complete Settings/data-directory migration UI (`W8`). No Deferred/Skipped PRD features.

## Subtasks & File Touchpoints
- [x] **W1-T1:** Implement `SqliteHistoryStore` with idempotent schema/FTS5 migrations and sync triggers
  - Files: `src-tauri/src/storage/mod.rs`, `src-tauri/src/storage/history.rs`, `src-tauri/src/domain/mod.rs`, `src/types/ipc.ts`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`
  - Implement insert/update/get/search/delete/clear, safe user-text FTS prefix queries, mode/status filters, pagination, usage aggregation, and retention by age/max count.
  - Headless tests cover migration reopen, CRUD/update trigger synchronization, special-character search, filters/pagination, aggregation, and both retention policies.
- [x] **W1-T2:** Implement atomic portable `JsonConfigStore` and first-launch seeds
  - Files: `src-tauri/src/storage/mod.rs`, `src-tauri/src/storage/json.rs`, `src-tauri/src/storage/seeds.rs`, `src-tauri/src/domain/mod.rs`, `src/types/ipc.ts`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`
  - Store settings, providers, vocabulary, replacements, and one file per Mode below a caller-provided data directory. Seed `raw-voice`, `message`, `email`, `note`, `super`, and editable `pricing.json` without overwriting existing edits.
  - Use same-directory temporary files + atomic persist/rename and serialized writes. Sanitize runtime `hasApiKey` state from persisted provider JSON; no secret-value field exists in `ProviderConfig`.
  - Tests cover custom directories, all round trips, second-start seed preservation, built-in delete protection, path-safe IDs, malformed JSON errors, atomic replacement, and pricing/starter Mode content.
- [x] **W1-T3:** Implement `KeyringSecretStore` through the platform `SecretStore` trait
  - Files: `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/secrets.rs`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`
  - Use keyring service `com.ear.app` and provider ID as the account on Windows Credential Manager and macOS Keychain. Missing entries map to `None`/`false`; deletion is idempotent.
  - Provide set/get/delete/has internally, but never expose secret GET over IPC. Mock-backed tests exercise the contract headlessly; an ignored real-keyring test is run explicitly only on a supported host.
- [x] **W1-T4:** Expose typed storage/secret IPC and connect Zustand
  - Files: `src-tauri/src/lib.rs`, `src-tauri/src/commands/mod.rs`, `src-tauri/src/commands/storage.rs`, `src/lib/tauri.ts`, `src/stores/appStore.ts`, `src/windows/main/MainApp.tsx`, `src/types/ipc.ts`
  - Commands: get/update settings, list/save/delete Modes, list/save providers, set/delete/has provider API key, and list/save vocabulary/replacements. Provider listings derive only `hasApiKey`; no command returns a key.
  - Initialize storage at app startup, retain typed trait objects in `AppState`, add browser-safe mock IPC, bootstrap settings/modes/providers/vocabulary/replacements into Zustand, and show a small W1 storage readiness summary (not later-wave editors).
  - Verify native startup against a temporary Ear data directory and real Windows keyring set/has/delete without logging or displaying the secret.

## Parallelization Plan
- **Group A (disjoint backend files):** `W1-T1` SQLite implementation in `storage/history.rs` plus history-focused domain DTOs/tests.
- **Group B (disjoint backend files):** `W1-T2` JSON/seeds and `W1-T3` keyring implementation; coordinate shared trait/domain edits through the coordinator.
- **Group C (after A/B contracts land):** `W1-T4` command registration, frontend typed wrappers, Zustand bootstrap, and readiness presentation.
- **Integration gate:** Coordinator reviews all shared DTOs and runs the full suite together. Delegation is optional; no task is marked complete from compilation alone.

## Verification Commands & Exit Criteria
```bash
bun run typecheck
bun run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
bun run tracker:check
```
- Every command exits `0`; Clippy emits no warnings. Tests require no audio hardware, GPU, network, live API key, or interactive keyring.
- Opening the same SQLite DB twice preserves data and FTS triggers; searches/filtering/usage/retention tests pass.
- First launch creates exactly the five starter Mode JSON files and default pricing; a second launch preserves edits and all JSON writes leave valid replaceable files without temporary-file residue.
- Real Windows keyring verification passes for a random disposable test value and deletes its test credential afterward; macOS uses the same `keyring` trait implementation but runtime verification requires a macOS host.
- Native Main displays storage-ready counts and browser mock remains functional; no API-key value is returned by IPC or persisted in JSON.

---

## Completion & Verification Report
- **Shipped:**
  - `SqliteHistoryStore`: idempotent `user_version=1` migration, dictation indexes, external-content FTS5 insert/update/delete triggers, CRUD/clear, literal escaped prefix search, mode/status filters, bounded pagination, usage aggregation, and transactional age/max-count retention purge.
  - `JsonConfigStore`: caller-selected portable directories, same-directory `NamedTempFile` atomic persistence (including Windows replacement), serialized operations, path-safe IDs, malformed JSON errors, built-in delete protection, and non-destructive seeds for settings/providers/vocabulary/replacements/pricing plus all five starter Modes.
  - `KeyringSecretStore`: `com.ear.app` credentials with native Windows Credential Manager and macOS Keychain backends, internal set/get/delete/has, missing-entry handling, and no secret-returning IPC command. Provider JSON is sanitized to `hasApiKey: false`; provider IPC derives presence only.
  - Typed commands for settings, Modes, providers, API-key set/delete/has, vocabulary, and replacements; startup storage initialization in `AppState`; synchronized Rust/TypeScript DTOs; browser-safe in-memory mocks; Zustand loading/mutations; and a small native/browser storage readiness summary.
  - Implementation commit: `cad5ade35d36d046f4d2bb1bec08da6e0516e237`.
- **Verification Results:**
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` — PASS.
  - `cargo check --manifest-path src-tauri/Cargo.toml` — PASS, no warnings.
  - `cargo test --manifest-path src-tauri/Cargo.toml` — PASS: 13 passed, 0 failed, 1 ignored (real keyring); doc-tests pass.
  - Explicit `platform::secrets::tests::real_keyring_round_trip_with_disposable_value -- --ignored` — PASS on Windows Credential Manager; random disposable credential deleted.
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets` — PASS, no warnings.
  - `bun run typecheck` and `bun run build` — PASS (Vite production build).
  - Windows native Tauri runtime — PASS: real IPC reported `runtime: tauri`, storage `ready`, active Mode `message`, and all five seeded Modes. `history.sqlite`, five Mode JSON files, and all config/pricing JSON files were created and parsed successfully. The pre-check confirmed the data directory did not exist; generated smoke-test data was removed afterward.
  - Browser mock runtime — PASS: `browser-mock`, storage `ready`, all five Modes, native-only HUD control disabled, and zero console errors.
  - `bun run tracker:check` — PASS after completion update (2/9 waves, 8/33 tasks done; next W2).
- **Decisions / Deviations:**
  - Current `rusqlite` has no standalone `fts5` feature; its supported `bundled` SQLite feature was used and FTS5 behavior is covered by live SQL tests.
  - Explicit `windows-native` / `apple-native` keyring features are required. An initial default-feature disposable test did not persist on Windows; after enabling the native backend, the real vault round trip passed.
  - Starter Modes use local Whisper `whisper-large-v3-turbo-q5`. Raw Voice and Message have no LLM configured (Message's LLM is optional); Email/Note/Super reference OpenAI `gpt-4.1-mini` as an editable starter default. No provider network behavior is implemented until W4/W5.
  - Pricing seeds local engines at `$0.00`, includes editable known OpenAI/Anthropic/Gemini LLM rates, and omits unknown Gemini audio rates rather than incorrectly treating them as free.
  - Runtime verification was Windows-only; macOS uses the same trait and native keyring feature but still needs a macOS host. History UI/IPC and audio-file deletion remain in W7 as planned. No Deferred/Skipped scope or architecture boundaries changed.
- **Handoff Notes for Next Wave:**
  - W2 is unblocked. Create `tracker/waves/wave-02.md` before implementation. `AppState` now owns history/config/secret trait objects, and portable storage is ready for pending-record persistence in W4.
  - Keep W2 audio tests synthetic/headless, isolate any OS-specific integration under `platform/`, and run the full Rust/frontend/tracker gate set before completion.
