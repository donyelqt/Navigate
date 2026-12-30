# Navigate — Product Requirements

Status: approved. Decisions recorded in [adr/](adr/). This document describes what to build, not how; see [ARCHITECTURE.md](ARCHITECTURE.md).

## Problem

Windows search is slow, unreliable, and partially cloud-dependent. Everything (Explorer, Start menu, third-party tools) either indexes a subset, phones home, requires an account, or costs a subscription. A person with 500 GB of files and no disciplined folder structure cannot answer "where is that file" in under a second.

## Product statement

A desktop app that indexes every file on the machine in place — no copying, no cloud — and serves deterministic, ranked search from a global hotkey. The index is one local SQLite database. The binary performs zero network calls. Running cost is zero.

## Users

1. **Primary.** Windows power user (developer, student, researcher) with 100k–1M+ files who wants instant file finding and refuses cloud dependence.
2. **Secondary.** macOS user with the same need (post-Windows release).
3. **Tertiary.** Android user wanting the same search on phone storage.

## Goals

- Find any indexed file by name, path, or content in under 300 ms warm at 1M files (target, not benchmark).
- Zero network calls, zero telemetry, zero accounts, zero running cost. Verifiable: the release binary links no HTTP client.
- Deterministic ranking: same query, same corpus, same order, every time.
- Metadata for every file type; full text for a small supported set; honest UI labeling of which is which.

## Non-goals

- No cloud sync, no accounts, no telemetry, no AI or semantic search.
- No file editing, no tagging/metadata editing in v1.
- No backup or vault feature in v1.
- No full-device search on iOS (OS-imposed; iOS is a picked-folders companion at best).
- No managed-copy library model (rejected in ADR-0002).

## User stories (v1)

- As a user, I press Ctrl+K anywhere and a search palette appears instantly.
- As a user, I type part of a filename and see the file ranked top with its full path.
- As a user, I type `type:pdf report` and see only PDFs matching "report", including their text content.
- As a user, I hit Enter to open the file, or Ctrl+Enter to reveal it in Explorer.
- As a user, when I create, rename, or delete a file, it appears in or disappears from search within seconds.
- As a user, I can exclude folders (system, games, build caches) from the index and see honest progress while indexing.
- As a user, I can see which files have content indexed versus metadata-only.

## Requirements

### P0 — MVP (Windows)

1. Index all NTFS drives with bounded, resumable scanning; default exclusions (Windows, Program Files, AppData package caches); user-managed exclusion list.
2. Persist per-file metadata: path, name, extension, size, mtime, kind. Fingerprint = path + size + mtime.
3. Text extraction with per-format byte caps: txt, md, source code files (UTF-8 detection), digital PDF text, DOCX. Extraction version stamped for re-index.
4. Search: SQLite FTS5 + BM25 with a custom deterministic scoring layer (name > path > content), quoted phrases, `type:`/`size:`/`date:` filters, prefix matching, bounded typo fallback, fixed tie-break (score, mtime desc, path asc).
5. UI: global Ctrl+K palette, main window with virtualized results, filters, open/reveal actions, index status and settings.
6. Hybrid change detection: OS watcher (debounced) plus periodic fingerprint sweep; startup reconciliation.
7. All IPC through validated Tauri commands; safe error responses; no raw paths cross IPC unvalidated.

### P1

1. Opt-in duplicate finder: size → 4 KB head/tail hash → full SHA-256 cascade (ADR-0005).
2. Preview pane for images and text.
3. Saved searches / filter presets.
4. macOS port (scanner, watcher, paths, packaging).
5. Optional passphrase-encrypted index via SQLCipher (ADR-0010).
6. Scoop/winget distribution channels.

### P2

1. Android app: Kotlin UI, Rust core via UniFFI, `MANAGE_EXTERNAL_STORAGE` or SAF (ADR-0008).
2. Opt-in local OCR for images and scanned PDFs (bundled Tesseract, offline only).
3. iOS companion indexing user-picked folders only, with no parity claim.

## Success metrics (targets, not benchmarks)

| Metric | Target |
|---|---|
| Warm p95 query latency at 1M files | < 300 ms |
| First full index, 500 GB drive, NVMe | < 30 min |
| Steady-state CPU when idle | ~0% (no spin) |
| Network calls by release binary | 0 (asserted by build config and audit) |
| Installer size | < 10 MB |
| Crash-free indexing runs | 100% on the test corpus |

## Honesty rules

1. Every number shown to users is labeled "target" until measured on reference hardware and recorded in PERFORMANCE.md with methodology.
2. Files whose content cannot be extracted are searchable by metadata only, and the UI says so.
3. The installer is unsigned; the docs say so (ADR-0006).

## Out of scope forever (unless a new ADR reverses one)

Cloud anything. AI anything. Paid tiers. Ads. Telemetry.
