# ADR-0001: Rust for the core, not Blood

Status: Accepted (2026-12-30)

## Context

The owner was drawn to Blood, Anomaly's new systems language. We evaluated it hands-on on the target platform instead of trusting its README. Measured on this Windows host (v0.0.28): `blood new` and `blood check` work; `blood test` in its default engine is refused without Clang 16+, Visual Studio Build Tools, and the Windows SDK; `blood run` has no VM fallback and cannot produce a native binary on a machine without that toolchain; `blood guide std` shows no SQLite, no FTS, no filesystem watcher, no PDF or zip libraries. The project is 18 days old, pre-alpha, breaks compatibility before 1.0 by its own warning, and labels Windows support experimental. The product needs SQLite FTS5, filesystem events, Unicode handling, and PDF text extraction from day one; in Blood every one of those is C FFI through the path that failed on a clean machine.

## Decision

Rust for all shipping code: the core library, the Tauri desktop shell, and the Android core via UniFFI. Blood is permitted later as a weekend spike for learning, never as a product dependency.

## Consequences

- Access to a ten-year crate ecosystem (rusqlite bundled, notify, lopdf, quick-xml) on day one.
- The Windows toolchain burden is one MSVC install, the standard Rust path.
- We lose Blood's incremental-check tooling and built-in property testing; compensated by strong Rust test tooling and CI perf gates.
- If Blood stabilizes in 2027+, revisit with a spike, not by migrating product code.
