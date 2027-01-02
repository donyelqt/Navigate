# Task 30b unit 2: content-preserving upsert

Status: implemented and merged 2027-01-02. PR #152 added the API and unit tests (`21fd5ed`). PR #153 added integration tests (`4c77386`).

## Decision

The approved default stays the metadata-only purge. `Store::upsert_file` keeps its current behavior and signature. New explicit API:

- `ContentPolicy::Replace` keeps the current behavior.
- `ContentPolicy::Preserve` accepts a metadata-only record and preserves staged text, FTS content, and content flags while updating metadata.
- `Store::upsert_file_policy(record, policy)` returns `UpsertError`. `UpsertError::Db` wraps `rusqlite::Error`; `UpsertError::PreserveRequiresMetadataOnly` is a caller-bug variant with no path or content.

The cross-judge selected candidate B as the base (4.7/5) and used candidate A's test bank. Candidate B was chosen for its one shared implementation, safe unit-only error, and simpler preservation branch. Candidate A's additional cases were ported into the test suite.

## Semantics

Preserve validates before opening a transaction. It accepts only `content: None` and `content_indexed: false`. Any content-bearing or indexed record returns `PreserveRequiresMetadataOnly` and writes nothing.

The operation runs in one transaction.

- New path: insert the `files` row with `content_indexed = 0` and the incoming `extract_version`, insert a name-only FTS row, and create no `texts` row.
- Existing path with staged text: update `name`, `ext`, `size_bytes`, `mtime_ns`, `kind`, `status`, and `indexed_at`. Keep `texts.content`, `texts.extract_version`, `files.content_indexed`, and `files.extract_version`. Update the FTS name only when it changed.
- Existing path with an FTS row but no `texts` row: update the FTS name when it changed and leave FTS content untouched. Do not create `texts` and do not clear FTS content. This resolves the ambiguous case in favor of preserve: no resurrection and no destructive clear.
- Existing path with staged text but a missing FTS row: insert the FTS row from the staged text and the new name.
- Repeated preserve with the same metadata is a no-op and does not advance `indexed_at`.
- Any failure rolls back the whole transaction.

`ContentPolicy::Replace` keeps the existing SQL and the `content_guard` log. `upsert_file` delegates to the same private core with `Replace`.

## Logging

The default wrapper logs failures with op `store` and phase `upsert`, matching the previous behavior. The new method logs a rejection with op `store`, phase `preserve_reject`, error `invalid`, a hashed path ref, and no counts. A database failure logs op `store`, phase `upsert_preserve`, the mapped error kind, a hashed path ref, and no counts. The private core is silent. No content, query text, or absolute path is logged.

## Tests

Unit tests in `crates/core/src/store/mod.rs` (`preserve_tests`): new row, existing text with metadata and rename, rejects, default purge, idempotence, missing FTS reconstruction, and orphan FTS with no texts.

Integration tests in `crates/core/tests/upsert_preserve.rs`: explicit Replace replacement, redacted rejection, redacted DB failure with rollback, default `apply_change` purge, error display and `From`, and a unicode path.

## Non-goals

No schema change, migration, extraction implementation, producer switch, IPC change, or `Store::connection` change. The organizer, scan, and change producers still call the default upsert and still purge on metadata-only records.

## Follow-ups

- Caller guarantee: preserve trusts that staged text is current for the incoming metadata. The store cannot verify content freshness without a hash or re-extraction. A later guard or fingerprint check is a separate decision.
- FTS drift: preserve does not scan for or repair content drift between `texts` and `files_fts`.
- `extract_version`: preserve freezes the stored version, so a metadata-only preserve does not refresh it. A freshness signal needs a separate contract.
- Production caller: no production caller uses Preserve yet. The next unit can opt in explicitly only after deciding staged-text validity.