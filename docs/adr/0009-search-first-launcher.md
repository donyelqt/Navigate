# ADR-0009: v1 is a search-first launcher, not a file manager

Status: Accepted (2026-12-30)

## Context

"Navigate all files" can mean a Ctrl+K everything-launcher: type, ranked results, open. Or a browsing file-manager replacement: folders, tree navigation, previews, file operations. The launcher is small, sharp, and testable. The manager is a much larger surface with far more edge cases, and duplicates functionality the OS already provides.

## Decision

v1 is a search-first launcher: a global Ctrl+K palette, ranked deterministic results, open or reveal in Explorer. No browsing tree, no file operations, no previews in v1. Browsing is a possible later addition only if search proves it insufficient.

## Consequences

- Small surface, deep polish; the perf gate is one number (p95 at scale), not a UX maze.
- The product competes with Windows search on speed, honesty, and determinism, not with Explorer.
- Preview pane lands in P1 only because search results make it valuable.
