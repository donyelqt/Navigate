# Spec

Single implementation spec. This is what the code is built to satisfy. Requirements and rationale live in `docs/PRD.md`; decisions live in `docs/adr/`; the phase sequence lives in `docs/SDLC_PLAN.md`. If this file and those disagree, this file wins for implementation behavior and the others get corrected.

## Scope at a glance

- Product: local-first desktop search that indexes every file in place and finds any of them.
- Ships on Windows (v1), macOS (P1), Android (P2).
- Zero network surface. Zero telemetry. Zero accounts. Zero running cost.
- No AI. No semantic search. No cloud. No managed copies.

## Non-negotiables (fail the build if broken)

1. The desktop release binary links no HTTP client. Enforced by dependency review in CI and a startup log line showing the linked crates.
2. The app never writes outside its own data directory.
3. The app never modifies or copies user files.
4. Search ordering is deterministic: same query, same corpus, same vector of results, verified by a test.
5. Every user-facing number is labeled target or measured, with methodology for measured.
6. No automated deletion of anything the user did not explicitly click.

## Data model

SQLite (WAL) in the OS app-data directory. Migrations are versioned and transactional (see `docs/adr/0003-sqlite-fts5.md`).

- `files`: path (PK), name, ext, size_bytes, mtime_ns, kind, content_indexed (0/1), extract_version, status, indexed_at.
- `texts`: path (FK to files, cascade), content (capped), extract_version.
- `files_fts`: FTS5 over (path, name, content), not contentless. Bundled SQLite rejects UPDATE and DELETE on contentless FTS5 tables (verified by probe), and this index must update rows when files change.
- `checkpoint`: scan cursor per root.
- `settings`: exclusion list, sweep interval, text extraction on/off, theme, etc.
- `batches` and `jobs`: import/reprocess queue state. (Saan's schema is the reference for shape; ours owns it.)

Fingerprint rule: a file is stale when size or mtime_ns differs. Content re-extraction re-runs only on stale fingerprint or extract_version mismatch.

## Contracts

### Core library (`crates/core`)

Pure functions and explicit IO, no Tauri types:

- `scan(root, options) -> ScanProgress` (streamed, resumable)
- `upsert_file(record)` / `remove_file(path)` — idempotent, transaction-scoped
- `search(query, filters, limit, offset) -> SearchResponse`
- `reprocess(path)` / `reprocess_incomplete()`
- Extraction registry: `Extractor` trait, per-format implementations with byte caps.

### Desktop IPC (Tauri commands)

- `search_items(request)` → `SearchResponse` (results, total_count, has_more, guidance, elapsed_ms)
- `list_categories`, `list_items`, `get_item`, `get_item_preview`, `get_item_extracted_fields`
- `update_item_title`, `update_item_category`, `add_item_tag`, `remove_item_tag`, `remove_item`
- `reprocess_item`, `reprocess_incomplete_items`
- `get_settings`, `update_settings`, `get_storage_summary`
- `pick_and_preview_files` / `pick_and_preview_folder` / `commit_import_preview` (P0: direct index paths; import-preview is a later refinement, same safe-preview-token pattern if kept)
- `open_item_with_os`, `export_item_copy`
- `rebuild_search_index`
- All commands: redacted safe errors, `spawn_blocking`, validated at the boundary.

### Frontend (`app/`)

- Service interface (`OrganizerService`) with mock and real Tauri adapters.
- Contract test: mock and real adapter return identical shapes for the same calls.
- Global Ctrl+K palette; virtualized results; filters in-UI; open/reveal actions.

### Landing page (`site/`)

- Next.js App Router, three variant routes. Winner promoted to `/`.
- Zero third-party requests; no external fonts; static generation.
- Every number labeled target or measured.

## Acceptance criteria (P0, testable)

1. Index a 1M-file synthetic tree; warm p95 query under 300 ms (target, measured and recorded in `docs/PERFORMANCE.md` before being claimed).
2. Deterministic ordering: two identical queries return identical result vectors.
3. Hostile query suite passes: no crash, no SQL/FTS5 injection, no cross-tenant or cross-file leakage.
4. File create/rename/delete/update reflected in search within the sweep interval, and within seconds via watcher.
5. Kill the process mid-index; restart; resume completes and produces the same index as a cold scan.
6. Open-from-search reveals/opens via OS; unsupported/executable types are refused by the IPC layer.
7. Unsigned installer builds and installs on a clean VM; `SHA256SUMS.txt` verifies.
8. `cargo test -p navigate-core` green in CI; app typecheck/lint/test/build green; site build green.
9. Site: zero third-party requests (asserted by build config review), every number labeled.
10. Idle CPU ~0 after 5 minutes (measured, recorded).

## Constraints and limits the product states honestly

- Metadata-only for unsupported formats; UI says so.
- No content search inside encrypted PDFs, office macros, or unsupported binaries.
- No semantic matching; synonyms are curated per language.
- No full-device iOS search (OS-limited); iOS is a picked-folders companion at best.
- No backup/restore of user files in v1. Index rebuild is always possible from the filesystem.
