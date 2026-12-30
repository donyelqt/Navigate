# ADR-0012: CI/CD — GitHub Actions gates, Vercel deploys the site only

Status: Accepted (2026-12-30)

## Context

This repo has exactly one deployable server artifact: the Next.js landing page in `site/`. The desktop app ships as an installer artifact from tags. Zero running cost requires free tiers: GitHub Actions free minutes, Vercel Hobby. CI exists from day zero so the gap of a CI-less repo is never inherited.

## Decision

- CI on GitHub Actions, windows-latest, gating every PR and push to main: `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace` (core), `pnpm -C app typecheck lint test build` (frontend), `pnpm -C site build` (site). Jobs activate per path; empty scaffold phases skip cleanly.
- CD: Vercel auto-deploys `site/` on merge to main (root directory set to `site`, Hobby tier, zero cost). No other component ever deploys.
- Release workflow on tag `v*`: build the Tauri NSIS installer, generate SHA256SUMS.txt, attach both to a GitHub Release. Unsigned per ADR-0006.

## Consequences

- Merge to main is the only deploy trigger; PRs never touch production.
- The desktop binary and the site release through completely separate channels, matching "only the landing page is deployable".
- No self-hosted runners, no deploy keys to servers, no cost.
