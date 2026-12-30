# Phase 05 — Hardening and Measurement

## Tasks

- [ ] `cargo-fuzz` on the query parser; fixed seed corpus in repo; nightly fuzz job optional.
- [ ] Error-path audit: what can fail mid-scan, mid-extraction, mid-watcher; all paths handled and logged without leaking internal paths to users.
- [ ] Startup-time budget; first-index progress honest and resumable.
- [ ] Idle-CPU check: 5-minute window, record the number.
- [ ] `docs/PERFORMANCE.md` filled with measured numbers: hardware, OS, method, corpus, p50/p95/p99, memory, errors. Every number gets a measurement or it does not appear.
- [ ] Site: target labels unchanged until measured; measured list added only from this phase.

## Exit check

- Fuzz clean for one hour on the query parser.
- Idle CPU measured and recorded.
- PERFORMANCE.md has only measured numbers, each with methodology.
