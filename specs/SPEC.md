# Spec: Navigate

## Objective

Build a local-first desktop file search app that indexes files in place and finds them by name, path, or content. The index is one local SQLite database. The app never copies, modifies, or uploads user files. It has no account, cloud, telemetry, AI, or paid tier. Windows is v1; macOS is P1; Android is P2.

The user experience is a global search palette. Press Ctrl+K, type, see deterministic ranked results, open or reveal the file. Changes must appear in search through a watcher and a periodic sweep, and a killed index must resume instead of restarting.

## Non-negotiables

1. The desktop release binary links no HTTP client. Enforced by the dependency graph in CI and a startup log line listing linked crates.
2. The app never writes outside its own data directory.
3. The app never modifies or copies user files.
4. Search ordering is deterministic: same query, same corpus, same result vector, verified by a test.
5. Every user-facing number is labeled target or measured. Measured numbers include hardware and methodology.
6. No automated deletion of anything the user did not explicitly click.

## Tech Stack

| Layer | Choice | Notes |
|---|---|---|
| Core | Rust 1.89+ | `navigate-core`; scanner, store, extraction, search; no Tauri types |
| Desktop shell | Tauri 2 | `crates/desktop`; validated commands, `spawn_blocking` |
| Frontend | React 19, TypeScript, Vite | `app/`; palette, results, filters, settings |
| Landing | Next.js App Router | `site/`; the only deployable web artifact |
| Database | SQLite via `rusqlite` bundled | WAL mode; FTS5 compiled in; no system SQLite dependency |
| Text index | FTS5 | Normal FTS5 table over path, name, and content |
| Change detection | OS watcher plus periodic sweep | `notify` on supported platforms; sweep is the source of truth |
| Android | Kotlin shell, Rust core via UniFFI | P2; external storage via scoped storage or `MANAGE_EXTERNAL_STORAGE` where allowed |
| Tests | Cargo, Vitest, Playwright | Core integration/unit; frontend contract; real-machine flow |

No AI, semantic search, cloud sync, accounts, or telemetry. No managed copies. No full-device iOS search.

## Data Model

One SQLite database in the OS app-data directory. WAL mode, foreign keys on, versioned transactional migrations.

```sql
CREATE TABLE files (
  path TEXT PRIMARY KEY,              -- canonical, normalized absolute path
  name TEXT NOT NULL,
  ext TEXT,
  size_bytes INTEGER NOT NULL,
  mtime_ns INTEGER NOT NULL,
  kind TEXT NOT NULL,                 -- image, pdf, docx, text, code, binary, ...
  content_indexed INTEGER NOT NULL DEFAULT 0,
  extract_version INTEGER NOT NULL DEFAULT 0,
  status TEXT NOT NULL DEFAULT 'indexed',
  indexed_at INTEGER NOT NULL         -- Unix milliseconds
);

CREATE TABLE texts (
  path TEXT PRIMARY KEY REFERENCES files(path) ON DELETE CASCADE,
  content TEXT NOT NULL,              -- capped per format
  extract_version INTEGER NOT NULL
);

CREATE VIRTUAL TABLE files_fts USING fts5(path, name, content);

CREATE TABLE checkpoint (
  root TEXT PRIMARY KEY,
  cursor TEXT NOT NULL,
  updated_at INTEGER NOT NULL
);

CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
);
```

`files_fts` is a normal FTS5 table, not contentless. Bundled SQLite rejects UPDATE and DELETE on contentless FTS5 tables, and this index must replace rows when files change. The schema was corrected from the earlier contentless wording.

`batches` and `jobs` are not in the v1 schema. Import/reprocess queue state is a later addition if a preview/import flow needs it.

### Domain rules

- Fingerprint: path + size + mtime. A file is stale when size or mtime differs.
- Content re-extraction runs only on a stale fingerprint or an `extract_version` mismatch.
- `upsert_file` is idempotent. An unchanged record does not advance `indexed_at`. A changed record updates it.
- `content_indexed = false` removes the text row and indexes only path and name, even if content is supplied.
- `remove_file` deletes text, file, and FTS rows in one transaction. Missing paths are a no-op.
- Deleting a file never leaves an orphaned text or FTS row.
- A path is the primary key. A rename is remove plus upsert, not an in-place path update.
- Scan results are sorted by path. Symlinks are skipped, not followed. A symlinked root is rejected. Root depth is 0; a direct file is depth 1. `max_depth` 0 returns no files. A missing root is an error.
- Fingerprint canonicalization: backslashes become `/`, ASCII letters are lowercased only, duplicate separators collapse, and trailing separators are stripped except for root `/`. The current behavior maps `c:/` to `c:`; that merges a drive root with a drive-relative path and is a contract question, recorded below.
- Search ordering is fixed: score, then mtime descending, then path ascending. No result depends on insertion order.
- A watcher event, a sweep, and startup reconciliation all converge on the same idempotent upsert/remove path. The sweep is the source of truth; the watcher is a latency optimization.
- Extraction caps: txt/md/code 512 KB; digital PDF 200 pages or 512 KB text; DOCX 16 MB uncompressed. Unsupported formats are metadata-only and the UI says so.

## Contracts

### Core library (`crates/core`)

Pure functions and explicit IO. No Tauri types.

- `scan(root, options) -> ScanProgress` is the target contract: streamed, resumable, bounded, with exclusions and depth limits. The current build exposes `scan_files(root, max_depth) -> io::Result<Vec<PathBuf>>`; the options/scan-stream contract lands in Phase 01.
- `upsert_file(FileRecord) -> rusqlite::Result<()>` and `remove_file(path) -> rusqlite::Result<()>` are idempotent and transaction-scoped.
- `search(query, filters, limit, offset) -> SearchResponse` with deterministic ordering and pagination.
- `reprocess(path)` / `reprocess_incomplete()` for extraction recovery.
- Extraction registry: `Extractor` trait, per-format implementations, byte caps, shared extract version.
- `FileRecord` carries path, name, ext, size, mtime, kind, content-index flag, extract version, status, and optional extracted text.

### Desktop IPC (Tauri commands)

- `search_items(request)` returns results, total count, `has_more`, guidance, and `elapsed_ms`.
- `list_categories`, `list_items`, `get_item`, `get_item_preview`, `get_item_extracted_fields`.
- `update_item_title`, `update_item_category`, `add_item_tag`, `remove_item_tag`, `remove_item`.
- `reprocess_item`, `reprocess_incomplete_items`.
- `get_settings`, `update_settings`, `get_storage_summary`.
- `pick_and_preview_files`, `pick_and_preview_folder`, `commit_import_preview` for later import refinement.
- `open_item_with_os`, `export_item_copy`.
- `rebuild_search_index`.
- All commands validate at the boundary, use `spawn_blocking`, and return redacted safe errors. Unsupported or executable actions are refused by the IPC layer.

### Frontend (`app/`)

- `OrganizerService` interface with mock and real Tauri adapters.
- Contract test: mock and real adapter return identical shapes for the same calls.
- Global Ctrl+K palette; virtualized results; in-UI filters; open/reveal actions; index progress.
- Mock-only tests are allowed for UI state, but they do not prove real Tauri parity. The contract test does.

### Landing page (`site/`)

- Next.js App Router with three variants; the winner is promoted to `/`.
- Zero third-party requests, no external fonts, static generation.
- Every number labeled target or measured. No invented proof or download buttons.

## Commands

- Core: `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`.
- Roots: `pnpm install`, `pnpm build`, `pnpm test`, `pnpm typecheck`, `pnpm lint`.
- App: `pnpm --filter navigate-app typecheck`, `pnpm --filter navigate-app lint`, `pnpm --filter navigate-app test`, `pnpm --filter navigate-app build`.
- Site: `pnpm --filter navigate-site build`.
- Desktop release: `pnpm --filter navigate-app tauri build` on a Windows runner, then checksum the NSIS output.

## Project Structure

```
crates/core       Rust library: scanner, store, extraction, search
crates/desktop    Tauri 2 shell (src-tauri)
app/              React 19 + TypeScript frontend
site/             Next.js landing page (only deployable)
specs/            implementation spec
tasks/            plan, todo, capability map, status
docs/             PRD, architecture, ADRs, measurement
.github/          CI and release workflows
```

A future `crates/ffi` wraps the core for Android via UniFFI.

## Code Style

Rust: `rustfmt`, `clippy -D warnings`, descriptive names, errors propagated, no unwrap in library paths except documented invariants. Tests use tempdirs and deterministic fixtures.

TypeScript: strict mode, `unknown` at external boundaries, schema validation before domain types, no unvalidated `as` casts, discriminated unions for state, no `any`.

Next.js: App Router, static site, no third-party runtime requests, no external fonts.

## Testing Strategy

- Core: integration tests over tempdir fixture trees; scan, upsert, remove, re-scan; determinism; hostile inputs; resume after abort; path normalization; FTS behavior.
- Perf: synthetic 100k/1M-row corpora; p95 gate recorded in `docs/PERFORMANCE.md` with hardware and methodology. A target is not a measured result.
- Frontend: Vitest for UI state; contract test for mock/real adapter parity; Playwright for the real desktop flow when the shell exists.
- Site: `next build`, zero-third-party review, accessibility check.
- No core test may be mock-only. No user-facing number may appear as measured before it is recorded with methodology.

## Boundaries

Always:

- Run the focused tests and the full workspace checks before merge.
- Validate external input at the boundary.
- Keep the index local and the binary network-free.
- Keep every number labeled until measured.

Ask first:

- Schema changes that alter existing columns or tables.
- New runtime dependencies, especially anything with network or crypto behavior.
- CI, release, or deploy configuration changes.
- Android storage permissions or OS behavior.

Never:

- Commit secrets or credentials.
- Remove or weaken a failing test to make CI green.
- Delete user files or write outside the data directory.
- Add cloud, AI, telemetry, or accounts.
- Copy another project's text into Navigate docs.

## Success Criteria

P0, testable:

1. Index a 1M-file synthetic tree; warm p95 query under 300 ms, target and later measured with methodology.
2. Two identical queries return identical result vectors.
3. Hostile query suite passes: no crash, no SQL/FTS5 injection, no cross-file leakage.
4. File create, rename, delete, and update are reflected in search within the sweep interval and faster via watcher.
5. Kill the process mid-index; restart; resume produces the same rows as a cold scan.
6. Open-from-search uses the OS; unsupported/executable types are refused by IPC.
7. Unsigned installer builds and installs on a clean VM; `SHA256SUMS.txt` verifies.
8. Core tests, app typecheck/lint/test/build, and site build are green in CI.
9. Site has zero third-party requests and every number is labeled.
10. Idle CPU is approximately zero after a five-minute window, measured and recorded.

## Open Questions

1. `c:/` canonicalization: the current rule maps the drive root to `c:` and can merge it with a drive-relative path. Decide whether to keep, reject, or disambiguate before pinning the contract.
2. Tantivy: revisit only if measured p95 breaks the 300 ms gate at real scale. The trigger must be recorded, not assumed.
3. Android P2: write exit criteria before the spike, including scan rate, battery cost per sweep, and search p95 at 100k files. Succeed or kill honestly.
4. P1 dedupe and SQLCipher: exact UX and rollout can be decided then. Do not block v1 on either.