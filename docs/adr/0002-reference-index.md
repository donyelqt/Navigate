# ADR-0002: Reference index over existing files, no managed copies

Status: Accepted (2026-12-30)

## Context

Two models exist. A managed-copy library copies user-picked files into an app-owned store and indexes the copies; it can never see files the user did not import. The product brief is the opposite: navigate and search every file on the machine, all types, where they live. Copying the disk is impossible and duplicating user data doubles disk use.

## Decision

The index references files in place. The app never copies user files, never writes outside its own data directory, and never modifies indexed files. Files that move or vanish are handled by fingerprint reconciliation (ADR-0004). The managed-copy model is explicitly rejected.

## Consequences

- No disk duplication; "all files" scope is achievable.
- The app must tolerate missing, locked, and changing files gracefully: any file can disappear between index and open.
- No data-loss responsibility for user files: the app holds only an index, which is fully rebuildable from the filesystem at any time.
- Backup/restore of the index is a convenience, not a data service.
