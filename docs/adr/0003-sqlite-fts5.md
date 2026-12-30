# ADR-0003: SQLite single store, FTS5 the only text index

Status: Accepted (2026-12-30)

## Context

Candidates: SQLite with FTS5, or Tantivy as a dedicated full-text engine plus SQLite for metadata. FTS5 with a custom scoring layer comfortably holds sub-300 ms queries at whole-drive scale (100k to 1M files) on a single machine; it is a mature, transactional index that lives in the same store as metadata. Tantivy adds a second index format to keep consistent with the metadata store, a second dependency surface, and a non-SQL query path, without a demonstrated need.

## Decision

One SQLite database (WAL) holds metadata; FTS5 is the only text index. Structured filters (type, size, date) stay plain SQL in the same store. A custom scoring layer provides deterministic ranking: fixed weights (name > path > content), fixed tie-break (score, mtime desc, path asc). Tantivy is revisited only if measured p95 breaks the 300 ms gate at real scale.

## Consequences

- One store, one transaction domain: metadata, text, and index updates commit atomically.
- Ranking behavior is ours to define and test, not a black box's.
- Revisit trigger is explicit and measured, not vibes: the perf gate test in CI.
