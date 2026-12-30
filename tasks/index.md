# Tasks

One file per phase, defined in [docs/SDLC_PLAN.md](../docs/SDLC_PLAN.md). A phase file is written when the phase starts and closed only by its exit check. The exit check is the evidence: CI green, perf gate green, exit criterion met and dated here.

## Rule

- Task files are executable, not narrative. Each row has a done condition a reviewer can check without trusting me.
- A phase exits when its "exit check" passes in CI and its rows are all done.
- No row is checked off by feel.

## Phases

- [00 scaffold and ci](phase-00-scaffold-and-ci.md) — cargo workspace, vite app, next site, github actions green.
- [01 scanner and store](phase-01-scanner-and-store.md) — bounded walk, fingerprints, sqlite + fts5, resumable checkpoint.
- [02 search engine](phase-02-search-engine.md) — query parse, escaped fts5, deterministic scoring, perf gate, hostile inputs.
- [03 change detection](phase-03-change-detection.md) — watcher plus sweep, idempotent upsert, startup reconciliation.
- [04 desktop shell](phase-04-desktop-shell.md) — tauri commands, react palette, contract tests, real-machine flow.
- [05 hardening and measurement](phase-05-hardening.md) — fuzz, audit, idle cpu, performance.md with real numbers.
- [06 packaging and release](phase-06-release.md) — unsigned installer, SHA256SUMS, clean-vm install check.
- [07 landing page](phase-07-landing.md) — site variants, live-mode review, winner promoted, vercel deploy.
- [08 android spike](phase-08-android-spike.md) — uniffi core, kotlin shell, exit criteria or honest kill.

## Current state

- Phase 00: verified 2026-12-30. CI is green on main, the site builds, and Rust and frontend checks pass locally.
- Phase 01: in progress. The recursive scanner is merged. SQLite schema/open and idempotent upsert/remove are on open PRs with green CI and verification. Checkpoint/resume, bounded parallel walk, exclusions, and the 100k smoke are not started.
- Phase 02-08: not started. Specs exist and are final until an ADR reverses one.
