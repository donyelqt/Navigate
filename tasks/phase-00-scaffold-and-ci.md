# Phase 00 — Scaffold and CI

Goal: a repo that is green on the first run of its own checks. Nothing else.

## Tasks

- [ ] `git init`, initial commit, push to github. Verify `ci.yml` triggers on a PR.
- [ ] Cargo workspace: `crates/core` (lib, one placeholder test), `crates/desktop` (placeholder, unused in phase 0).
- [ ] `app/`: vite + react 19 + ts, one passing smoke component, vitest configured.
- [ ] `site/`: next.js app with the three variants already built. Verify `pnpm -C site build`.
- [ ] CI jobs: fmt, clippy -D warnings, cargo test; app typecheck/lint/test/build; site build. Jobs that find no code skip cleanly.
- [ ] `.gitattributes` forcing eol=lf. Verify a fresh clone passes `pnpm -C app format:check` on windows-latest.

## Exit check

- ci.yml green on an opened PR, including a clippy and a cargo run.
- `pnpm -C site build` green locally.
- A fresh windows clone (or windows-latest runner) passes format check. No CRLF surprises.
- Repo has no secrets, no node_modules, no target/ committed.
