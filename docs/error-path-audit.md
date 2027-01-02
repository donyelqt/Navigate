# Error-path audit checklist (Task 30a)

Status: audit-only checklist for 30a; fixes/refactors belong to 30b/ADR.

30a characterizes current behavior, adds regression tests that fail on unexpected changes, and logs redacted failure events. It does not assert new safe states. 30b owns fixes, policy changes, reindex/migration, and production refactors. See `docs/task30a-plan.md` and `docs/adr/0005-task30b-refactor.md`.

## 30a implementation results (2027-01-01)

Audit-only diff. Behavior frozen except a contained crash fix (checked i64 arithmetic in size/date filter parsing, found by corpus replay) and additive redacted logging. No semantic finding below is asserted as correct. Tracked findings with seeds/triage: issue #148 (T01-T13).

### 30b implementation results (2027-01-02)

Fixes land one file per PR, each with a fresh verifier and green CI, then squash
merge. Characterization tests that pinned old buggy behavior were removed or
ignored by prep PRs #179-#182; the re-enabled regressions are PRs #187, #188, and #196.

- T01 control characters: `parse_query` rejects NUL/control chars before FTS5
  (PR #183). T13 i64 overflow and impossible dates (including leap years) are
  rejected instead of skipped. The old `f06_overflow...` and NUL characterizations
  were removed in prep #179.
- T02 typo fallback filters: the fallback applies type/size/date via the same
  predicate as SQL (PR #185); `typo.rs:98` characterization removed, regression
  re-enabled in #187.
- T03 zero limit and typo pagination: store zero limit returns empty with
  `has_more: false` (PR #184), and search short-circuits zero limit before the
  term branch and paginates fallback results (PR #186). Prep #180 ignored the
  store pagination regression re-enabled in #188; prep #181 ignored the search
  zero-limit regression re-enabled in #196.
- T04 `query_newest` cap: clamps to `MAX_NEWEST_LIMIT` (1000) instead of casting
  `usize::MAX` to `-1` (PR #184); the old `unbounded_currently` test was removed.
- Parser/store helper duplication: store now uses `query::parse_size_spec` and
  `parse_date_spec`, and `append_filters` errors instead of skipping, so a direct
  `Query` no longer silently drops a filter. This remains a follow-up in the
  store PR #184 review; `parse_query` is the documented entry point.
- Deferred or open: T05 content loaded in lists/pages (needs the D5/D3
  operator call), T10 organizer/IPC pagination and kind mapping (blocked by D5),
  and parts of T11/T12. See `docs/decisions/30b.md` and the matrix "Known gaps".

### Test mapping

| Finding | 30a tests / evidence | Notes |
|---|---|---|
| F01 metadata-only content loss | `f01_metadata_sync_purges_text_and_logs_a_content_guard`; logs `store.content_guard` without content | Existing `scan_store.rs:522` remains characterization |
| F02 empty vs truncated prune / max_files | `f02_depth_truncated_entries_prune_while_genuine_empty_root_does_not`, `f02_max_files_abort_leaves_index_untouched_and_logs` | Empty genuine root 0 removals; depth truncation prunes 1; abort leaves 0 rows and logs `scan.max_files` |
| F03 root scope/key/prune | `f03_root_slash_prune_misses_every_row_currently`, `f03_empty_root_key_deletes_absolute_rows_currently`, `f03_case_unc_trailing_slash_root_stays_scoped`, `f03_prefix_sibling_is_not_pruned_by_root_rescan`, `f03_removed_then_created_converges` | Characterizes `/` under-prune, empty-key over-prune, case/trailing key equality, prefix safety, Removed/recreate |
| F04 reconcile/queue/sweep | `f04_duplicate_pending_changes_and_replay_converge`, `f04_pending_change_outside_root_is_applied_and_kept`, `f04_watcher_panic_with_pending_change_still_applies_and_sweeps`, `f04_sweep_first_root_error_stops_later_roots`, `f04_queue_zero_capacity_rejects_everything` | Characterizes duplicates, outside-root apply, watcher degradation, first-error abort, zero capacity |
| F05 resumable | `f05_resumable_33k_paths_hits_the_sqlite_variable_limit`, `f05_resumable_stats_cover_only_the_resumed_suffix`, `f05_checkpoint_table_has_no_completeness_or_policy_columns`, `f05_empty_resumable_scan_prunes_the_root_currently`, `f05_resumable_zero_batch_is_invalid` | 33k IN error, suffix-only stats, schema columns, empty prune, zero batch |
| F06 parser/overflow/type/quotes/NUL | `f06_bare_date_is_a_term_not_a_date_filter`, `f06_overflow_filters_are_skipped_without_panic`, `f06_type_filters_are_case_sensitive_and_use_the_last_extension`, `f06_empty_phrase_and_backslash_terms_are_rejected_not_panicked`, `f06_nul_in_query_is_an_fts_error_and_a_tracked_finding` | Crash fixed (T13 skip tracked); bare date is a Term; type case/compound literal; empty phrase/backslash rejected; NUL is FTS5 error T01 |
| F07 content/pagination/migration/locked/concurrency | `f07_filter_and_page_results_load_content_unbounded`, `f07_query_newest_with_max_usize_is_unbounded_currently`, `f07_typo_fallback_ignores_filters_currently`, `f07_search_paged_pages_do_not_overlap_and_past_end_is_empty`, `f07_locked_write_is_busy_without_retry`, `f07_newer_schema_version_is_accepted_without_validation`, `f07_corrupt_legacy_schema_fails_open`, `f07_search_during_index_does_not_error` | Content unbounded, newest max unbounded, typo filter leak, pagination, Busy no retry, newer schema accepted, corrupt legacy fails, WAL search-during-index |
| F08 extraction absent | Audit only; metadata-only characterization above | No extractor; no test claims extraction works |
| F09 defaults/bounds/symlink/non-UTF8/IPC | `f09_scan_depth_zero_is_empty_and_scan_files_is_unbounded`, `f09_sweep_has_no_exclusions_and_indexes_everything`, `f09_symlinked_directory_is_not_followed` (unix), `f09_non_utf8_filenames_are_lossy_in_the_key` (unix), `f09_core_query_all_and_unknown_folder_filter_is_empty`; desktop organizer tests | Sweep no exclusions, symlink skip, lossy key, folder empty/list unpaginated, 512/513 boundary |
| F10 `Store::connection` | Used only for setup/oracle reads in `error_paths.rs`, documented test-only | No new production API; 30b curation/ADR |

### Existing tests classification (deliberate; no test was edited)

| Location | Classification |
|---|---|
| `scan_store.rs:522` metadata-only drops text/FTS | Characterization (F01) |
| `scan_store.rs:607` suffix stats, `:666` malformed cursor, `:689` zero batch | Characterization (F05; malformed/zero may be correct) |
| `scan_store.rs:48`/`:447`/`:458`/`:471` empty/depth/max-files/symlink | Characterization/contract (F02/F09) |
| `store_contract.rs:16` public connection, `:264`/`:285` metadata-only drops text | Test-only inventory + characterization (F01/F10) |
| `fingerprint_contract.rs` lowercase/`c:/` collapse | Current key contract (frozen; 30b) |
| `filters.rs:95`, `query.rs:64`, `search_hostile.rs:35`, `reconcile.rs:66`, `watch.rs:124` | Contract (filters/parser/MATCH/queue/reconcile/queue bounds) |
| `sweep.rs:91` one missing root, `reconcile.rs:37` panic-degraded sweep, `watch.rs:134` capacity 1 | Current behavior/characterization (F04/F09) |
| `pagination.rs:101` zero limit | Characterization (T03) |
| `typo.rs:98` filter-only typo leak | Characterization (T02) |

30b updates these tests with the new policy rather than letting them silently become the contract.

### Logging/redaction

`logging.rs` renders fixed-schema JSONL with typed `ErrorKind`, hashed per-process path refs/op ids, counts and duration; no content/query/filter values/absolute/home paths/raw `Display`. `logging_leak.rs` uses unique markers and captures every failure event, asserts required fields/schema and absence of markers, and proves a failing sink does not change an operation result. Organizer and IPC map their string errors to typed kinds without storing the text. File/retention/support bundles remain 30b. `error_paths` prints diagnostic JSONL to stderr; that is test output, not a failure, and contains no markers.

### One-hour acceptance (2027-01-01)

Three targets ran in parallel for 3600 s each (wall 3602 s), all exit 0, with
zero crash/OOM/timeout artifacts: query_parse 3,147,723,131 runs; fingerprint
4,171,766,669; search 5,613,698. No new crash/hang/OOM/safety-invariant
finding and no new semantic finding; T01-T13 remain tracked in #148. The
per-target exits were 0; the runner's aggregate exit check/summary regex were
fixed and validated by a 30 s smoke after the run. Local Windows/MSVC cannot
link cargo-fuzz ASan/sancov, so this window uses the same target sources with
libFuzzer (`-C link-arg=/include:main`, no coverage instrumentation); CI Linux
uses cargo-fuzz + ASan. Full record: `fuzz/acceptance-1h.md`.

## Matrix

| ID | P | Finding | 30a action | 30b action | Safe/partial policy to define | Log event |
|---|---|---|---|---|---|---|
| F01 | P0 | Metadata-only producers delete text/FTS and reset status/version; no per-file failure state; extraction absent. | Characterize current destructive upsert; assert current behavior; log `store.content_guard`; document extraction gap/contract/seam. | Decide content-preserving vs purge policy; implement content-preserving updates/status/reprocess if extraction lands. | Current: metadata-only purge is contract. Future: preserve staged text or explicit purge; per-file failure state. | `store.content_guard`, `store.content_purge` |
| F02 | P0 | Empty entries prune root; depth truncation can prune; max_files abort leaves stale index; genuine empty root may be correct. | Characterize genuine empty vs depth/limit/abort; assert current organizer/scan behavior; add empty-vs-truncated test. | Implement incomplete/no-prune policy, depth semantics, max_files handling; organizer upsert-no-prune on incomplete. | Complete + allowed policy prunes; incomplete/truncated upserts without prune; genuine empty root policy explicit. | `scan.incomplete`, `sync.prune_skipped`, `scan.max_files` |
| F03 | P0 | Lowercased fingerprint key collapses case-only siblings; root `/`/empty/UNC/LIKE/non-UTF8/symlink/Removed/outside-root issues. | Characterize current key/collapse/prune/symlink/Removed/outside-root behavior; add regression tests; link 30b. No key change. | Versioned key/migration/reindex plan; scoped apply/prune; Removed existence/recreate; root scoping; symlink policy. | Current key contract until 30b; 30b scoped key/apply/root rules. | `prune.scope_blocked`, `apply.outside_root`, `apply.removed_recreated` |
| F04 | P0 | Reconcile duplicates pending/feed, stale Removed/recreate, apply error skips sweep, watcher Vec hides errors, no root scoping, sweep first-error abort, queue full bool/zero/MAX. | Characterize current duplicate/replay/apply-error/queue behavior; add two-root/sweep and queue tests; log events. | Implement per-root aggregation, no duplicate feed, Removed existence/recreate, root scoping, explicit queue policy, retry/busy. | Per-root results; failed root retains documented state; successful roots commit; no global rollback. | `reconcile.root_failed`, `watcher.feed_error`, `queue.full`, `pending.retained` |
| F05 | P0 | Resumable unchunked IN/>32k, suffix stats, checkpoint lacks flags, empty prune; malformed cursor/zero batch may be correct current behavior. | Characterize current cursor/stats/malformed/zero-batch behavior; add 33k/stats/empty tests where feasible; do not treat correct cases as bugs. | Chunk reads, stats sums, checkpoint fields as needed, malformed/zero policy; migration/30b schema. | Resumable partial valid, no prune until completion; prefix validation/restart; final convergence. | `scan.resume_restart`, `scan.checkpoint_invalid`, `scan.stats_incomplete` |
| F06 | P0 | Parser silent drops/overflow/date/size/type case/bare date/empty quotes/huge allocation; Tauri 512 after IPC allocation. | Fuzz tier-1 + boundary/scenario tests; characterize bare date/overflow/type/quotes/allocation; log typed kinds. | Strict syntax/calendar/arithmetic/type semantics; explicit errors or correct predicates; cap before allocation; desktop IPC boundary tests. | No silent filter drop; explicit errors or documented behavior; checked arithmetic; huge input rejected before meaningful allocation. | `query.rejected`, `query.overflow`, `filter.unsupported` |
| F07 | P0 | Content loading/unbounded results/pagination/typo/migration/open/locked/busy; typo wording/empty pages; query_newest cast/tie; metadata DTO. | Characterize current content loading/pagination/typo/migration/busy; add leak/regression tests; log `store.content_loaded` only if it occurs. | Metadata-default queries/caps/pagination/typo filters/offset, stable ties, migration reject/quarantine, busy_timeout/retry, concurrent snapshot. | Metadata path no content; pagination concatenates; migration no partial; BUSY typed/retried; concurrent consistent snapshot. | `store.content_loaded`, `store.busy`, `migration.rejected`, `search.truncated` |
| F08 | P0 | Extraction absent vs docs/producers; organizer hardcodes kind/drops content/no exclusions. | Audit absence; define contract/seam; characterization tests; no half extractor. | Follow-up implements extractor/status/reprocess/caps/content preservation; organizer DTO/defaults. | No test claims extraction works; contract for follow-up. | `extraction.absent` (audit metadata, not runtime) |
| F09 | P1 | Depth semantics, scan_files unlimited, sweep unlimited/no exclusions, recursion/cycles, no cancellation, progress after scan, partial index/search-during-index, generic errors/no logs, non-UTF8/mtime/size/clock, order_records unwrap, IPC list all/no pagination, hardcoded kind/folder empty. | Characterize defaults/concurrency/current errors; add tests for cycles/defaults/progress/search-during-index where feasible; log. | Wire exclusions/bounds/symlink policy/cancellation/progress/partial index; pagination/list DTO; fix invariants/unwrap; ADR defaults. | Documented depth/bounds; cycle/reparse handled/rejected; cancellation/progress honest; partial index surfaced. | `scan.truncated`, `sweep.root_failed`, `cancel.requested`, `progress.partial` |
| F10 | P2 | Public `Store::connection` used in production/tests; new accessor/routing; batch/cancellation/streaming/extraction module boundary; docs/inventory. | Inventory production/test use; characterize; document test-only oracle use; no deprecation in 30a. | Curated read API/deprecate production use; batch/cancellation/streaming contracts; fuzz config/docs/inventory; ADR. | No new public accessor in 30a; 30b curates/routes. | `api.deprecated`, `docs.mismatch` (audit) |

## Existing tests to classify/update deliberately

- `crates/core/tests/scan_store.rs:522` metadata-only drops text/FTS.
- `crates/core/tests/scan_store.rs:607` suffix-only stats; `:666` malformed cursor; `:689` zero-batch rejection; `:48`/`:447`/`:458`/`:471` empty/depth/max-files/symlink cases.
- `crates/core/tests/store_contract.rs:16` public connection; `:264`/`:285` metadata-only drops text.
- `crates/core/tests/fingerprint_contract.rs` current lowercase/`c:/` collapse.
- `crates/core/tests/filters.rs:95`, `query.rs:64`, `search_hostile.rs:35`, `reconcile.rs:66`, `watch.rs:124` (classify).
- `crates/core/tests/sweep.rs:91` one missing root; `reconcile.rs:37` panic-degraded sweep-only; `watch.rs:134` capacity 1; `pagination.rs:101` zero limit; `typo.rs:98` filter-only typo leak.

Some tests assert current buggy behavior. 30a keeps them as characterization tests where useful; 30b updates them with the new policy. Do not let them silently become the target contract.

## Partial-state policy (current vs 30b)

Current behavior is whatever the code does; 30a tests it. 30b/ADR must define:

1. Single change: one transaction, applied or pre-state.
2. Root sync atomic: one transaction per root; no partial root.
3. Resumable: batches/checkpoint; partial valid, no prune until completion; malformed/zero policy.
4. Reconcile/sweep: per-root results; failed root retains documented state; successful roots commit; no global rollback.
5. Open/migration: no writes on failure; backup/quarantine; newer/corrupt/locked typed error.

## Logging/redaction

See `docs/task30a-plan.md`. 30a adds core failure logging and organizer/IPC failure-mapping hooks with no behavior changes. Events use opaque ids, hashed path refs, typed error kinds, counts/duration; no content/query/absolute/home paths/raw Display. Leak tests use unique markers. File/retention/support bundles are 30b.

## Open questions / 30b owners

- Extraction contract/implementation (follow-up task).
- Fingerprint key/version/reindex and root scope (30b/ADR).
- Content-preserving vs purge policy, status/version, checkpoint schema (30b/ADR).
- Reconcile feed/Removed/root scoping/queue policy/busy (30b/ADR).
- Migration/open/backup/quarantine/busy_timeout (30b/ADR).
- IPC result/display path vs key, pagination/kind/folder behavior (30b/ADR).
- Organizer refactor/concurrency/locking (30b/ADR).
- `Store::connection` deprecation/curated read API (30b/ADR).