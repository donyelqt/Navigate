# Capability Map: Navigate

Local-first desktop file search. Windows v1, macOS P1, Android P2. The product indexes files in place and searches them locally. No cloud, AI, accounts, telemetry, or managed copies.

| Module id | Responsibility | Depends on |
|---|---|---|
| foundation | Cargo workspace, Tauri placeholder, React app, Next.js site, CI, formatting, repo hygiene | — |
| scanner | Bounded traversal, options, fingerprint records, exclusions, depth, symlinks, ordering | foundation |
| store | SQLite schema, migrations, WAL, idempotent upsert/remove, FTS maintenance, checkpoint table | foundation, scanner record shape |
| extraction | Format extractors, byte caps, extract versions, metadata-only fallback | store |
| search | Query parser, FTS5 escaping, scoring, filters, typo fallback, pagination, perf gate | store, extraction |
| change-detection | Watcher, debounce, sweep, startup reconciliation, delete/prune, rename/move | store, scanner |
| desktop-shell | Tauri commands, CSP/capabilities, no HTTP client, React palette/results/settings, contract test | store, search, change-detection |
| hardening | Fuzz, error audit, startup/idle measurement, PERFORMANCE.md, label cleanup | search, change-detection, desktop-shell |
| release | NSIS installer, checksums, release workflow, clean-VM install/upgrade/uninstall | desktop-shell |
| landing | Next.js variants, winner promotion, zero third-party requests, accessibility, Vercel | foundation |
| android-spike | UniFFI bridge, Kotlin shell, storage access, measurements, ship/narrow/kill | core, P1 decisions |

Build order: foundation → scanner → store → extraction → search → change-detection → desktop-shell → hardening → release. Landing can run in parallel with desktop-shell and hardening. Android is gated after P1 decisions.

`scanner` and `store` are sequential for the first vertical slice: scanner records feed store upserts. `search` depends on the store and FTS schema. `change-detection` can start after idempotent upsert/remove exists, but the scanner-to-store integration should land first. `desktop-shell` can build against a mocked core, but the real-machine check waits for the shell and core. `hardening` measures the features it covers. `release` waits for a buildable desktop app.

`extraction` can proceed in parallel with `search` once the store and text contract exist. `change-detection` and `desktop-shell` are not parallel with each other for the real-machine check, but their development slices can overlap behind the service contract.

## Module boundaries

- `crates/core` owns scanner, store, extraction, and search. It has no Tauri or web types.
- Core source layout: `crates/core/src/lib.rs` plus one directory per module under `crates/core/src/` (`scan/`, `store/`, `fingerprint/`).
- `crates/desktop` owns Tauri command validation and the shell. It calls core; it does not implement index policy.
- `app/` owns React UI and the service adapter. It does not own SQLite or filesystem policy.
- `site/` owns the public landing page. It is a separate deployable and must not import app internals.
- `crates/ffi` is the future Android bridge. It exposes core to Kotlin without pulling desktop types into the shared core.

## Invariants

- One SQLite database per index, one FTS5 text index, no managed copies.
- Every write path is idempotent and transactional; remove and upsert converge.
- The sweep is the source of truth for change detection; the watcher is latency-only.
- Search order is deterministic; filters are SQL-side; FTS5 input is escaped.
- No binary writes outside its data directory or modifies user files.
- No network client in the desktop release binary.
- Every public number is target until measured with hardware, method, and corpus.