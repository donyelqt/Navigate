# Navigate — Architecture

Status: approved. Every decision here is recorded in [adr/](adr/). Product scope is in [PRD.md](PRD.md).

## Shape

Three deployable targets exist in this repository, exactly one of which is a web deployment:

1. `crates/core` — `navigate-core`, a pure Rust library. Scanner, watcher, index, extraction, search. No Tauri, no UI. Everything testable from plain `cargo test`.
2. `crates/desktop` — Tauri 2 shell exposing `navigate-core` through validated commands. React 19 + TypeScript frontend lives in `app/`.
3. `site/` — the Next.js landing page. The only artifact that ever deploys to a server (Vercel). The site makes zero third-party requests and loads no external fonts.

A future `crates/ffi` wraps the core for Android via UniFFI (ADR-0008).

## Data model

One SQLite database (WAL mode) in the OS app-data directory. Single store for metadata and text; FTS5 is the only text index (ADR-0003).

```sql
-- fingerprint store: the whole file table IS the fingerprint
CREATE TABLE files (
  path        TEXT PRIMARY KEY,     -- normalized absolute path
  name        TEXT NOT NULL,
  ext         TEXT,
  size_bytes  INTEGER NOT NULL,
  mtime_ns    INTEGER NOT NULL,
  kind        TEXT NOT NULL,        -- image, pdf, docx, text, code, binary, ...
  content_indexed INTEGER NOT NULL DEFAULT 0,  -- 0 = metadata only
  extract_version INTEGER NOT NULL DEFAULT 0,
  status      TEXT NOT NULL,        -- ok, pending_text, failed_text, excluded
  indexed_at  INTEGER NOT NULL      -- Unix milliseconds
);

CREATE TABLE texts (
  path        TEXT PRIMARY KEY REFERENCES files(path) ON DELETE CASCADE,
  content     TEXT NOT NULL,        -- capped per format (512 KB default)
  extract_version INTEGER NOT NULL
);

CREATE VIRTUAL TABLE files_fts USING fts5(path, name, content);
```

Staleness rule: a row is refreshed when size or mtime differs; content extraction re-runs only when the fingerprint changed or `extract_version` is behind. Deleting a file deletes its row in one transaction, FTS included.

## Scanner

- Bounded parallel walk (jwalk or walkdir + rayon), respecting exclusions: user list plus defaults (`Windows`, `Program Files`, package caches, `node_modules`).
- Checkpointed: scan progress persists so a paused or crashed first index resumes instead of restarting.
- Disk-polite: bounded read concurrency, no atomic-swap requirement, yields when the user is typing (the UI process takes priority).
- First pass collects fingerprints only. Text extraction runs as a second, lower-priority pass so name search works minutes before content search does.

## Change detection (ADR-0004)

1. `notify` watcher on each root (ReadDirectoryChangesW on Windows), debounced 500 ms, feeding an upsert queue.
2. Periodic fingerprint sweep (default 15 min) catches missed events, buffer overflows, and changes while asleep.
3. Startup reconciliation: watcher events replayed against the DB; files that vanished on disk are pruned.
All three converge on one idempotent `upsert_file` / `remove_file` path. Watchers are a latency optimization, never the source of truth; the sweep is.

## Extraction

`trait Extractor { fn extract(&self, path, limits) -> Result<Option<String>> }` with per-format implementations, each with hard byte caps and a shared `extract_version`:

| Format | Strategy | Cap |
|---|---|---|
| txt, md, code | UTF-8 detection (BOM + validity probe), read head | 512 KB |
| PDF (digital) | lopdf text layer; no rasterization | 200 pages / 512 KB text |
| DOCX | bounded zip + quick-xml (`word/document.xml` first) | 16 MB uncompressed |
| everything else | none — metadata only, `content_indexed = 0` | — |

The UI shows which files have content indexed. No format silently pretends.

## Search

Deterministic pipeline, same query and corpus produce the same ordering (ADR-0009, ADR-0003):

1. Parse: quoted phrases, filters (`type:`, `size:>10mb`, `date:>2026-01-01`), tokens.
2. FTS5 MATCH built with full quoting/escaping, no operator injection.
3. Candidates capped (250 default), then a scoring layer: name exact > name token > path > content, prefix bonus, fixed tie-break (score, mtime desc, path asc).
4. Bounded typo fallback (Levenshtein with early exit) only under a candidate threshold, scanning a bounded number of newest rows, so worst-case cost stays predictable at any corpus size.
5. Every response includes `elapsed_ms` and, when empty, honest guidance text.

## Desktop shell

- Tauri 2 (ADR-0007), CSP locked to `'self'`, minimal capabilities: no fs plugin, no http plugin, no shell plugin. The release binary links no HTTP client — the network claim is enforced by the dependency graph, not by policy text.
- All commands offload to `spawn_blocking`; uniform redacted `SafeErrorResponse`.
- React 19 + TypeScript + Vite. Global Ctrl+K palette (window-level hotkey), virtualized result list, zero-hover-latency filtering client-side on the current page.

## Security invariants

- No managed copies; the app never writes outside its data directory (ADR-0002).
- Paths from the DB are opened only via the OS reveal/open API; nothing executes.
- All IPC inputs validated at the command boundary; interior code trusts types.
- Search input never reaches SQL or FTS5 unescaped.

## Testing strategy

- Core: integration tests over tempdir fixture trees — scan, watch-simulate, mutate, re-scan; determinism test (same query twice, byte-identical ordering); hostile-query test; crash-recovery test (kill mid-index, restart, resume).
- Perf gates as tests: synthetic 100k/1M-row corpus, assert p95 < 300 ms in CI on a recorded hardware class; every number recorded in PERFORMANCE.md with hardware and methodology, or it does not count as measured.
- Frontend: Vitest against a service interface; a contract test asserts the mock and the real Tauri adapter return identical shapes for the same call, closing the classic mock/backend drift gap before it exists.
- Site: `next build` plus an ESLint pass; zero third-party requests asserted by build config.

## Repo layout

```
crates/core        rust library: scanner, watcher, store, extraction, search (src/lib.rs plus per-module dirs scan/, store/, fingerprint/)
crates/desktop     tauri 2 app (src-tauri)
app/               react frontend (vite root)
site/              next.js landing page (only deployable)
docs/              prd, architecture, sdlc, adr
.github/           ci + release workflows
```
