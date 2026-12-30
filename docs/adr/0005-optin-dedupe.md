# ADR-0005: Dedupe is opt-in, hash cascade

Status: Accepted (2026-12-30)

## Context

Finding duplicates requires reading file contents. Full SHA-256 across a whole drive reads every byte: hours of disk wear and IO on first run, for a feature the user may never open. The index itself only needs fingerprints (path, size, mtime) and hashes nothing by default.

## Decision

Duplicate finding is an explicit user action, not a background behavior. It runs a cascade: group by size, hash first and last 4 KB of survivors, full SHA-256 only for remaining matches. Results are reported; the app never deletes anything automatically.

## Consequences

- Zero IO cost unless the user asks; the first dedupe run touches a small fraction of bytes in practice (inferred from the cascade, to be measured).
- Cascade is cheap to test deterministically with fixture trees.
- No accidental deletion path exists in v1 by construction.
