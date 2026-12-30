# Phase 04 — Desktop Shell

## Tasks

- [ ] Cargo: `crates/desktop` tauri 2 app; `app/` vite + react + ts wired to it.
- [ ] Commands: search, list, get item, open/reveal, settings, rebuild index. All validated, all `spawn_blocking`, all redacted errors.
- [ ] CSP `'self'`, minimal capabilities, no fs/http/shell plugins. No http client linked.
- [ ] React: ctrl+k palette, virtualized results, filters, settings, index progress.
- [ ] Contract test: mock service and real tauri adapter return identical shapes for the same calls.
- [ ] Real-machine flow: index a real drive, type, find, open. Record in PERFORMANCE.md or a notes file with the machine used.

## Exit check

- `cargo test` and app tests green in CI.
- Contract test green (mock/real parity).
- Manual flow on a real Windows machine recorded with dates and results.
