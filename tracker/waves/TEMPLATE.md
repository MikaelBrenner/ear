# Wave XX — <Wave Title>

- **Wave ID:** `WXX`
- **Status:** `in_progress` | `done`
- **Depends On:** `W..`
- **Started:** YYYY-MM-DD
- **Completed:** —
- **Commit:** —

## Goal & Scope Boundaries
- **Goal:** <1–2 sentence objective matching ROADMAP.json>
- **Explicitly Out of Scope for This Wave:** <guardrails to prevent scope creep>

## Subtasks & File Touchpoints
- [ ] **WXX-T1:** <title>
  - Files: `path/to/file`
  - Notes: ...
- [ ] **WXX-T2:** <title>
  - Files: `path/to/file`
  - Notes: ...

## Parallelization Plan (Optional)
- Group A (disjoint files): `WXX-T1`
- Group B (disjoint files): `WXX-T2`

## Verification Commands
```bash
bun run typecheck
bun run build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
bun run tracker:check
```

---

## Completion & Verification Report *(Fill in Phase 4 — `update state`)*
- **Shipped:**
- **Verification Results:**
- **Decisions / Deviations:**
- **Handoff Notes for Next Wave:**
