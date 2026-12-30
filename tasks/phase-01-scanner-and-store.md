# Phase 01 — Scanner and Store

Test-first. Every task begins with a failing test, then the smallest implementation that passes it.

## Tasks

- [ ] Failing test: scan a tempdir tree with known files and exclusions, assert fingerprint rows (path, size, mtime, kind).
- [ ] Implement `scanner`: bounded parallel walk, default exclusions, user exclusion list, jwalk or walkdir + rayon.
- [ ] Failing test: second scan over unchanged files produces zero updates (idempotence).
- [ ] Implement `upsert_file` idempotent path.
- [ ] Failing test: sqlite WAL opens, migrations run, fts5 verified at open.
- [ ] Schema + migrations: `files`, `texts`, `files_fts`, checkpoint table.
- [ ] Failing test: kill mid-scan (simulate by aborting), restart, assert resume from checkpoint, not restart.
- [ ] Implement checkpoint/resume.
- [ ] Failing test: excluded dirs never indexed; a file inside an exclusion but nested outside a root still excluded per rule.
- [ ] Failing test: path normalization (case, separators, drive letters) is stable across scans.
- [ ] Perf smoke: 100k synthetic tree, scan completes, record numbers (not yet a gate).
- [ ] Exit check: `cargo test -p navigate-core` green; one test covering resume after abort.

## Exit check

- `cargo test -p navigate-core` green.
- A resumed scan produces the same rows as a cold scan (test).
- No unguarded full-disk walk: max file count and max depth configurable and enforced.
