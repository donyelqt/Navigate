# Implementation Plan: Navigate

## Overview

Build a local-first desktop search app for Windows v1, with macOS as P1 and Android as P2. The app indexes files in place, searches a local SQLite/FTS5 store, and reflects changes through a watcher and a periodic sweep. The core is Rust. The desktop shell is Tauri 2 with a React 19 frontend. The landing page is Next.js on Vercel.

MVP is indexing, deterministic search, change detection, and a usable desktop shell. Duplicate finder, preview, saved searches, macOS, SQLCipher, and distribution channels are P1. Android, OCR, and an iOS picked-folders companion are P2.

## Architecture Decisions

1. Rust core, not Blood. The core owns scanning, the store, extraction, and search, and is testable from plain `cargo test` (ADR-0001).
2. Reference index, not managed copies. The app never copies or modifies user files (ADR-0002).
3. SQLite with FTS5 is the only text index. `files_fts` is a normal FTS5 table because bundled SQLite rejects UPDATE and DELETE on contentless tables. Tantivy is revisited only if measured p95 breaks 300 ms at real scale (ADR-0003).
4. Hybrid change detection: OS watcher, periodic fingerprint sweep, and startup reconciliation. The sweep is the source of truth; the watcher is a latency optimization (ADR-0004).
5. Dedupe is opt-in and cascades from size to 4 KB head/tail hash to full SHA-256 (ADR-0005).
6. Distribution is an unsigned NSIS installer plus SHA256SUMS, with no auto-update (ADR-0006).
7. Tauri 2 desktop shell. CSP is locked to `self`, capabilities are minimal, and the release binary links no HTTP client (ADR-0007).
8. Android is a Kotlin shell with the Rust core via UniFFI. iOS later is a picked-folders companion only (ADR-0008).
9. Search is the primary launch surface behind Ctrl+K (ADR-0009).
10. The index is plaintext now. SQLCipher is an opt-in P1 option (ADR-0010).
11. The landing page is Next.js on Vercel, with three variants and zero third-party requests (ADR-0011, ADR-0012).
12. No AI, cloud, accounts, telemetry, or paid tiers. Running cost is zero.
13. The codebase is a modular monolith: one Rust core crate with module seams (scan, store, extract, search, query, score, watch, sweep), a thin Tauri shell, and separate app and site frontends. No services and no network boundary between core and UI; the Android seam is UniFFI, not a service.

## Task List

### Phase 0 — Scaffold and CI

- [x] Task 1: Create the Cargo workspace, Tauri placeholder, Vite/React app, and Next.js site.
- [x] Task 2: Add `.gitattributes`, editor config, and formatting rules that pass on a fresh Windows clone.
- [x] Task 3: Add CI for Rust, app, and site; make no-code jobs skip cleanly.
- [x] Task 4: Verify CI green on a pull request, app build/typecheck/lint/test, and site build.

**Checkpoint:** verified 2026-12-30. A fresh clone and a pull request run the same checks green. The repo has no secrets, `node_modules`, or `target/` committed.

### Phase 1 — Scanner and store

- [ ] Task 5: Define scanner options and fingerprint records: root, depth, exclusions, and file metadata.
- [ ] Task 6: Implement the bounded walk with sorted results, symlink skipping, symlinked-root rejection, missing-root errors, and depth semantics.
- [ ] Task 7: Add the SQLite schema and transactional migration: `files`, `texts`, normal FTS5 `files_fts`, `checkpoint`, and `settings`.
- [ ] Task 8: Add idempotent `upsert_file` and `remove_file` with transactional text and FTS maintenance.
- [ ] Task 9: Integrate scanner output with store upserts and prove a second unchanged scan produces zero updates.
- [ ] Task 10: Add checkpoint/resume so a killed scan resumes instead of restarting and produces the same rows as a cold scan.
- [ ] Task 11: Run the 100k synthetic-file smoke test and record measured numbers, not a gate yet.
- [ ] Task 12: Close the phase with cold-versus-resumed equality, enforced depth/file limits, and green core tests.

**Checkpoint:** a tree with known files, exclusions, and nested paths indexes correctly; a re-scan is a no-op; a killed scan resumes; the 100k smoke completes with recorded numbers.

### Phase 2 — Search engine

- [ ] Task 13: Implement the query parser for quoted phrases, `type:`, `size:`, `date:`, token bounds, and honest errors.
- [ ] Task 14: Build the escaped FTS5 MATCH parser and the hostile-input suite.
- [ ] Task 15: Implement scoring and deterministic ordering with a pinned ranking corpus.
- [ ] Task 16: Move filters into SQL with indexes on ext, kind, and mtime; prove they are not post-filters on a capped candidate set.
- [ ] Task 17: Add bounded typo fallback, `elapsed_ms`, and empty-result guidance.
- [ ] Task 18: Add pagination and a 100k-row perf gate, run in CI twice.
- [ ] Task 19: Close the phase with determinism, hostile-input, pagination, and perf evidence.

**Checkpoint:** identical queries return identical vectors; hostile inputs never crash or leak; filters stay SQL-side; p95 meets the target or the Tantivy trigger is recorded.

### Phase 3 — Change detection

- [ ] Task 20: Add per-root watchers, 500 ms debounce, and one upsert queue.
- [ ] Task 21: Add the periodic fingerprint sweep with an injected clock and a 15-minute default.
- [ ] Task 22: Handle delete/prune and rename/move as delete plus insert, with FTS cleanup.
- [ ] Task 23: Add watcher-failure fallback and startup reconciliation, including idempotent replay.
- [ ] Task 24: Close the phase with create/rename/delete/move/ext-change coverage and a throwing-watcher test.

**Checkpoint:** a simulated missed event is caught by the sweep; a watcher failure degrades to sweep-only; reconciliation twice changes nothing.

### Phase 4 — Desktop shell

- [ ] Task 25: Add the Tauri 2 shell, validated commands, CSP, minimal capabilities, and no HTTP client.
- [ ] Task 26: Add the React palette, virtualized results, filters, settings, and index progress.
- [ ] Task 27: Add the service interface and the mock/real contract test.
- [ ] Task 28: Run the real-machine flow: index a drive, search, open, and reveal.
- [ ] Task 29: Close the phase with green core/app tests, the contract test, and a recorded real-machine run.

**Checkpoint:** the real flow works on a real Windows machine; mock and adapter shapes match; the binary has no linked HTTP client.

### Phase 5 — Hardening and measurement

- [ ] Task 30: Add parser fuzzing, a fixed seed corpus, and an error-path audit.
- [ ] Task 31: Measure startup budget, first-index progress honesty, and idle CPU over five minutes.
- [ ] Task 32: Fill `docs/PERFORMANCE.md` with measured numbers, hardware, method, corpus, and percentiles.
- [ ] Task 33: Update landing-page labels from target to measured only where the measurements exist.
- [ ] Task 34: Close the phase with a clean fuzz run, recorded idle CPU, and only measured public numbers.

**Checkpoint:** fuzz is clean for one hour, idle CPU is recorded, and `PERFORMANCE.md` contains no unmeasured claim.

### Phase 6 — Packaging and release

- [ ] Task 35: Add the unsigned NSIS installer, versioned build, release workflow, and SHA256SUMS.
- [ ] Task 36: Test clean-VM install, upgrade from the previous version, and uninstall behavior.
- [ ] Task 37: Close the phase with a downloadable installer, verifying checksums on a clean machine, and documented uninstall behavior.

**Checkpoint:** the release workflow produces artifacts; a clean VM installs and verifies; uninstall leaves the data directory behavior documented.

### Phase 7 — Landing page

- [ ] Task 38: Build or review the three variants, choose a winner, and promote it to `/`.
- [ ] Task 39: Enforce zero third-party requests, no external fonts, target/measured labels, and accessibility.
- [ ] Task 40: Close the phase with a successful Vercel deploy from `main`, a clean network log, and a named winner.

**Checkpoint:** the deployed site has no third-party requests, every number is labeled, and the winner is recorded with a date.

### Phase 8 — Android spike (P2, gated)

- [ ] Task 41: Write exit criteria, then scaffold the UniFFI bridge and Kotlin shell with external storage access.
- [ ] Task 42: Measure scan rate, battery cost per sweep, and search p95 at 100k files on a mid-range phone.
- [ ] Task 43: Decide ship, narrow, or kill, with the numbers recorded either way.

**Checkpoint:** exit criteria are written before the spike and filled with real measurements, or the spike is killed with the same honesty.

## Risks and Mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| Scanner misses changes or resumes incorrectly | High | Watcher plus sweep plus startup reconciliation; crash-recovery test; cold-versus-resumed equality |
| Path canonicalization merges distinct paths | High | Pin the contract with tests; decide `c:/` before broad indexing; collision tests |
| Query parser allows FTS5/SQL injection | High | Escaped MATCH builder, hostile suite, boundary validation, no string concatenation |
| p95 breaks 300 ms at real scale | High | Measure at 100k/1M, record methodology, revisit Tantivy only on evidence |
| FTS5 contentless assumption breaks updates | High | Use a normal FTS5 table; probe contentless behavior; migration test |
| Watcher fails silently on network or locked files | Medium | Sweep reconciliation, fallback test, logged degradation, no search-path error |
| Checkpoint is not atomic with its upserts | Medium | Resume can re-upsert the last batch; idempotent upserts and prefix fingerprint recheck make a rerun converge; documented, not claimed atomic |
| Fingerprint folds ASCII case on a case-sensitive filesystem | Medium | Windows/macOS are the targets; Linux would merge distinct files. Platform-aware normalization or an explicit Linux exclusion, decided before Linux support |
| Windows symlink privileges block tests | Medium | Unix-only symlink tests; static root check; document unverified Windows runtime coverage |
| Unsigned installer is mistaken for trusted | Medium | Label it in docs and installer output; checksums; clean-VM check |
| Android storage access exceeds the spike | Medium | Write exit criteria first; measure; kill or narrow honestly |
| Landing page gains a third-party request | Medium | Build/config review, network-log check, zero-request test in CI |
| Plan drift makes the todo stale | Medium | One owner per phase, task statuses updated in the same PR as the work |

## Open Questions

1. Should `c:/` remain `c:`, reject the ambiguity, or use a disambiguated form? This must be decided before the fingerprint contract is pinned broadly.
2. What measured p95 and corpus size trigger Tantivy? The ADR says 300 ms at real scale; the exact trigger belongs in `PERFORMANCE.md`.
3. What are the Android spike exit numbers, and which phone class represents the target?
4. Do P1 dedupe and SQLCipher ship together or separately? They are not v1 blockers.

## Parallelization Opportunities

Phase 1 is mostly sequential: scanner records feed store upserts, and checkpoint/resume depends on both. Phase 2 depends on the store and FTS schema. Phase 3 can start after idempotent upsert/remove exists, with the scanner integration still landing. Phase 4 can build against a mocked core while the Rust work finishes, but the real-machine check waits for the shell and core. Phase 5 runs after the features it measures. Phase 6 waits for a buildable app. Phase 7 can run in parallel with Phases 4 and 5 because the site is independent. Phase 8 is gated after P1 decisions.

## Delivery Rules

- One logical change per branch, pull request, and merge. A coherent docs set can ship as one PR when it is one reviewable artifact.
- A fresh verifier that did not write the code runs the change and reports PASS, PASS+NOTES, or FAIL before merge. Green CI alone is not enough.
- The main agent merges. Branches are retained after merge.
- No direct commits to main. No force-push to shared branches. No merged-branch deletion.
- Every PR states what, why, verification, and any deliberate deviation.
- No number is target or measured without its label. Measured numbers need hardware, method, and corpus.
- Docs stay Navigate-only. No references to other projects in product docs.
- When spec, plan, todo, and ADR disagree, the spec wins for behavior and the others are corrected in the same change.