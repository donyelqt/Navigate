# Navigate — SDLC Plan

Sequencing rule: every phase ends in a verifiable check. A phase that cannot be verified does not end. CI (`.github/workflows/ci.yml`) gates each phase's exit; jobs that have no code yet are skipped by path filters and activate as their paths land.

## Phase 0 — Scaffold and CI (starts green)

- Cargo workspace: `crates/core` (lib with a placeholder test), `crates/desktop` (Tauri init).
- `app/` Vite + React 19 + TypeScript; `site/` Next.js.
- `.gitattributes` forcing LF; `.editorconfig`; Prettier with explicit `endOfLine: "lf"`, so a fresh Windows clone passes `format:check` on the first try.
- GitHub Actions CI: windows-latest; `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace`; `pnpm -C app typecheck lint test build`; `pnpm -C site build`.

**Verify:** CI green on the empty scaffold. Nothing else.

## Phase 1 — Scanner and store (`crates/core`)

- Bounded walk with exclusions; fingerprint upsert; SQLite WAL + FTS5 schema and migrations; crash-safe checkpointing.
- Tests: fixture-tree scan, resume-after-kill, exclusion honored, duplicate-path idempotence.

**Verify:** index a 100k-file synthetic tree in a test; `cargo test` green.

## Phase 2 — Search engine (`crates/core`)

- Query parser (phrases, filters), escaped FTS5 MATCH builder, scoring layer, deterministic tie-break, bounded typo fallback, pagination, `elapsed_ms`.
- Tests: determinism byte-order test; hostile-input suite (SQL/FTS5 injection); ranking corpus test with human-pinned expected order; perf gate at 100k rows, p95 < 300 ms asserted in CI.

**Verify:** perf gate test green in CI on two runs.

## Phase 3 — Change detection (`crates/core`)

- `notify` watchers with debounce; 15-min sweep; startup reconciliation; one idempotent upsert/remove path for all three sources.
- Tests: event-simulation (create/rename/delete/move), sweep catches a simulated missed event, watcher failure falls back to sweep-only without error.

**Verify:** mutation tests green; core is feature-complete for MVP.

## Phase 4 — Desktop shell (`crates/desktop` + `app/`)

- Tauri 2 commands (search, index status, settings, open/reveal), all validated, all `spawn_blocking`.
- React: Ctrl+K global palette, virtualized results, filters, settings screen, index progress.
- CSP `'self'`, minimal capabilities, no http/fs plugins.
- Frontend tests: Vitest against a mock service plus the contract test pinning mock and Tauri adapter shapes together.

**Verify:** full flow on a real machine — index a real drive, type, find, open. Contract test green.

## Phase 5 — Hardening and measurement

- Fuzz the query parser (`cargo-fuzz`); audit error paths; startup-time budget; idle-CPU check (no spin).
- Measure on reference hardware; write `docs/PERFORMANCE.md` with hardware and methodology; only now do "target" labels on the site become "measured".

**Verify:** fuzz run clean for 1 hour; idle CPU 0 in a 5-minute window; PERFORMANCE.md filled with real numbers.

## Phase 6 — Packaging and release

- NSIS installer, unsigned, `SHA256SUMS.txt` (ADR-0006); release workflow on tag `v*`: build, hash, GitHub Release with artifacts.
- Manual checklist: clean-VM install, upgrade from previous version, uninstall leaves data dir intact.

**Verify:** release workflow produces a downloadable installer + checksums; clean-VM install passes.

## Phase 7 — Landing page

- `site/` (Next.js, Vercel) — design taste pinned to the blood-lang.org reference (ADR-0011), three variants at `/`, `/editorial`, `/terminal`; winner promoted to `/` after review in live mode.
- Site rules: zero third-party requests, no external fonts, every number labeled target or measured, never invented.

**Verify:** `next build` green in CI; Vercel deploy from `main` of `site/` only; Lighthouse accessibility 100.

## Phase 8 — Android spike (P2, gated)

- `crates/ffi` via UniFFI; Kotlin shell; index external storage via `MANAGE_EXTERNAL_STORAGE` or SAF (ADR-0008).
- Exit criteria written before the spike: measured scan rate on a mid-range phone, battery cost per sweep, search p95 at 100k files. Spike succeeds or kills P2 honestly.

## Standing rules

1. No number is a benchmark until it is in PERFORMANCE.md with methodology.
2. Every PR green in CI before merge; no direct commits to main.
3. Every phase's exit evidence recorded here as a dated line when it passes.
