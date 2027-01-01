# Task 30b test matrix and classification

Status: unit 1 deliverable. This matrix classifies the existing tests that 30b must preserve, update, or replace. It does not change code or behavior. The inventory in `docs/decisions/30b.md` remains the call-site map; this page is the test map.

## Classification

- Contract: asserts intended current behavior. 30b preserves it unless an ADR changes the policy.
- Characterization: records current behavior without claiming it is correct. 30b may update it when the policy changes.
- Bug-encoding: asserts a known-buggy behavior. 30b must replace it with the new expectation. The old assertion must not remain as the target.

A test can be Contract with a known gap. The gap is listed separately. A test is Bug-encoding when it would fail if 30b fixed the finding.

## Parser and filters

| Test | Current behavior | Class | 30b action |
|---|---|---|---|
| `query.rs:5` parse_plain_term | One plain term | Contract | Preserve |
| `query.rs:17` parse_quoted_phrase | Quoted phrase | Contract | Preserve |
| `query.rs:23` parse_type_filter | Type filter text | Contract | Preserve |
| `query.rs:29` parse_size_filter | Size filter text | Contract | Preserve |
| `query.rs:35` parse_date_filter | Date filter text | Contract | Preserve |
| `query.rs:43` parse_mixed | Mixed parts in order | Contract | Preserve |
| `query.rs:51` parse_rejects_empty_type | `type:` is an error | Contract | Preserve |
| `query.rs:57` parse_rejects_bad_size | `size:abc` is an error | Contract | Preserve |
| `query.rs:64` parse_rejects_bad_date | `date:abc` is an error | Contract | Preserve |
| `query.rs:70` parse_rejects_unterminated_quote | Unterminated quote error | Contract | Preserve |
| `query.rs:76` parse_rejects_too_many_tokens | 17 tokens rejected | Contract | Preserve; 16/17 boundary stays |
| `query.rs:83` parse_rejects_long_token | 65-byte token rejected | Contract | Preserve; 64/65 boundary stays |
| `filters.rs:69` type_filter_returns_matching_ext | `type:pdf` returns pdf files | Contract | Preserve; case/compound gap stays |
| `filters.rs:78` size_filter_greater_than_10mb | Normal size threshold | Contract | Preserve; overflow skip is T13 |
| `filters.rs:84` size_filter_less_than_5kb | Normal size threshold | Contract | Preserve |
| `filters.rs:93` date_filter_greater_than_2026_01_01 | Normal date threshold | Contract | Preserve; overflow skip is T13 |
| `filters.rs:99` date_filter_less_than_2026_01_01 | Normal date threshold | Contract | Preserve |
| `filters.rs:112` combined_filters | AND across filters | Contract | Preserve |
| `filters.rs:118` indexes_exist | Expected indexes exist | Contract | Preserve |
| `search_hostile.rs:11` build_match_joins_terms_with_and | Terms joined with AND | Contract | Preserve |
| `search_hostile.rs:19` build_match_quotes_a_phrase | Phrase quoted | Contract | Preserve |
| `search_hostile.rs:25` build_match_ignores_filters | Builder emits terms only | Contract | Preserve; this is not the typo fallback bug (T02) |
| `search_hostile.rs:34` build_match_rejects_quote_in_term | Quote in term is unsafe | Contract | Preserve; NUL path is T01 |
| `search_hostile.rs:43` build_match_rejects_backslash_in_term | Backslash in term is unsafe | Contract | Preserve |
| `search_hostile.rs:52` build_match_rejects_empty_phrase | Empty phrase rejected | Contract | Preserve |
| `search_hostile.rs:58` build_match_empty_when_only_filters | Filters alone produce empty MATCH | Contract | Preserve; search behavior differs |

## Store and content

| Test | Current behavior | Class | 30b action |
|---|---|---|---|
| `store_contract.rs:13` open_creates_the_v2_schema_with_wal_and_fts5 | v2 schema, WAL, FTS5 tables | Contract | Preserve; newer-schema validation is T08 |
| `store_contract.rs:54` open_is_idempotent_and_preserves_rows | Reopen keeps rows | Contract | Preserve |
| `store_contract.rs:118` upsert_inserts_metadata_text_and_fts_row | Content and FTS insert | Contract | Preserve |
| `store_contract.rs:147` upsert_with_the_same_record_is_idempotent | Same record does not advance timestamp | Contract | Preserve |
| `store_contract.rs:170` upsert_advances_indexed_at_when_metadata_changes | Metadata change advances timestamp | Contract | Preserve |
| `store_contract.rs:192` upsert_updates_text_when_only_content_changes | Content-only update rewrites text and FTS | Contract | Preserve |
| `store_contract.rs:227` remove_file_deletes_metadata_text_and_fts_row_and_is_idempotent | Remove clears all three tables, twice is safe | Contract | Preserve |
| `store_contract.rs:245` upsert_without_text_indexes_name_and_path_only | Textless upserts name/path FTS | Contract | Preserve |
| `store_contract.rs:263` upsert_without_text_drops_the_previous_text | Metadata-only upsert purges text and FTS | Bug-encoding | Replace with the D1 policy; preserve current only if the default stays purge |
| `store_contract.rs:284` textless_upsert_ignores_supplied_content | `content_indexed=false` ignores supplied content | Contract | Preserve as the current content policy; D1 decides the default |
| `store_contract.rs:310` checkpoint_roundtrips_and_is_clearable | Root/cursor/updated_at roundtrip | Contract | Preserve; completeness/policy columns are T06 |
| `store_contract.rs:333` checkpoint_survives_reopen_and_missing_root_is_not_an_error | Checkpoint survives reopen; missing root clear is safe | Contract | Preserve |
| `fingerprint_contract.rs:5` windows_separators_and_case_become_canonical | Current lowercase key | Contract | Preserve; a key change is D2 and needs reindex |
| `fingerprint_contract.rs:13` mixed_separators_and_case_collapse_to_one_key | Mixed separators and case collapse | Contract | Preserve |
| `fingerprint_contract.rs:21` relative_windows_path_uses_forward_slashes | Relative path uses forward slashes | Contract | Preserve |
| `fingerprint_contract.rs:27` duplicate_slashes_collapse | Duplicate slashes collapse | Contract | Preserve |
| `fingerprint_contract.rs:31` trailing_slash_is_stripped_but_root_is_kept | Root `/` and `c:` edge cases | Contract | Preserve; `/`/empty prune is T07 |
| `fingerprint_contract.rs:38` non_ascii_letters_are_not_lowercased | ASCII-only lowercase | Contract | Preserve; D2 may revisit |
| `fingerprint_contract.rs:44` distinct_paths_do_not_collide | Sampled distinct paths differ | Contract | Preserve; case-only siblings are not covered (D2 gap) |

## Scan, prune, and root scope

| Test | Current behavior | Class | 30b action |
|---|---|---|---|
| `scan_store.rs:34` respects_max_depth | Depth 1 and depth 5 counts | Contract | Preserve |
| `scan_store.rs:49` zero_depth_finds_nothing | Depth 0 returns no files | Contract | Preserve; T02 is about pruning, not this scan result |
| `scan_store.rs:447` scan_options_zero_file_limit_errors_on_empty_root | Zero limit is an error even when empty | Contract | Preserve |
| `scan_store.rs:458` skips_symlinks | Symlinked files are skipped | Characterization | Preserve as current policy; D2 owns symlink policy |
| `scan_store.rs:471` rejects_symlinked_root | Symlinked root is rejected | Characterization | Preserve as current policy; D2 owns it |
| `scan_store.rs:482` sync_scan_removal_scoped_to_root_with_percent_in_root | Percent in root does not break scoping | Contract | Preserve |
| `scan_store.rs:522` sync_scan_drops_text_and_content_flags_on_metadata_only_sync | Metadata-only sync purges text and flags | Bug-encoding | Replace with the D1 policy |
| `scan_store.rs:607` resumable_scan_skips_a_committed_prefix | Resumed stats count only the suffix | Bug-encoding | Replace with full-prefix stats for D7 |
| `scan_store.rs:666` resumable_scan_restarts_on_a_malformed_cursor | Malformed cursor restarts | Characterization | Preserve; restart is current policy, not proven buggy |
| `scan_store.rs:689` resumable_scan_rejects_a_zero_batch_size | Zero batch is an error | Contract | Preserve |
| `scan_store.rs:704` resumable_scan_removes_deleted_files | Removal applies on resume | Contract | Preserve |
| Other `scan_store.rs` sync tests (idempotent, changed file, removed file, outside root, metadata fields, LIKE literals, root scope, status change) | Current sync behavior | Contract | Preserve; root `/` and empty-key gaps are T07 and need new rows |

## Reconcile, watch, and queue

| Test | Current behavior | Class | 30b action |
|---|---|---|---|
| `sweep.rs:28` default_interval_is_15_minutes | Default interval | Contract | Preserve |
| `sweep.rs:33` is_due_uses_the_injected_clock | Injected clock works | Contract | Preserve |
| `sweep.rs:41` sweep_catches_a_missed_event | Sweep indexes a new file | Contract | Preserve |
| `sweep.rs:58` sweep_due_runs_only_when_due | Due gate works | Contract | Preserve |
| `sweep.rs:76` sweep_does_not_touch_paths_outside_the_roots | Roots are scoped | Contract | Preserve |
| `sweep.rs:91` sweep_with_missing_root_errors | Missing root errors | Contract | Preserve; multi-root aggregation is T09 |
| `sweep.rs:99` sweep_is_idempotent | Second sweep is unchanged | Contract | Preserve |
| `reconcile.rs:37` throwing_watcher_degrades_to_sweep_only | A panicking watcher falls back to sweep | Characterization | Replace with the D3 watcher policy; panic degradation is T09 |
| `reconcile.rs:48` double_reconciliation_changes_nothing | Repeat reconcile is idempotent | Contract | Preserve |
| `reconcile.rs:65` partial_queue_converges | Partial queue converges | Contract | Preserve |
| `reconcile.rs:80` sweep_caught_event_is_indexed | Sweep catches the event | Contract | Preserve |
| `watch.rs:24` debounce_window_is_500_ms | Debounce window | Contract | Preserve |
| `watch.rs:29` debounce_keeps_last_change_per_path | Last change wins | Contract | Preserve |
| `watch.rs:43` debounce_collapses_duplicate_events_for_one_path | Duplicates collapse | Contract | Preserve |
| `watch.rs:52` debounce_compares_paths_by_fingerprint_key | Key comparison collapses case/separators | Contract | Preserve; key change is D2 |
| `watch.rs:62` create_event_updates_index_without_polling | Create applies without polling | Contract | Preserve |
| `watch.rs:82` duplicate_create_events_produce_one_row | Duplicate create makes one row | Contract | Preserve |
| `watch.rs:103` removed_event_deletes_row | Removed deletes the row | Contract | Preserve; existence/recreate is T09 |
| `watch.rs:124` create_for_missing_path_is_noop | Missing create is a no-op | Contract | Preserve |
| `watch.rs:134` queue_is_bounded | Capacity 1 drops the second push | Contract | Preserve; zero capacity and full policy are T09 |

## Pagination, typo, and limits

| Test | Current behavior | Class | 30b action |
|---|---|---|---|
| `pagination.rs:62` query_paged_first_page_has_more | First page has more | Contract | Preserve |
| `pagination.rs:72` query_paged_second_page_has_more_false | Second page ends | Contract | Preserve |
| `pagination.rs:82` query_paged_at_end_has_more_false | End has no more | Contract | Preserve |
| `pagination.rs:91` query_paged_offset_beyond_returns_empty | Offset beyond is empty | Contract | Preserve |
| `pagination.rs:100` query_paged_zero_limit_reports_has_more | Zero limit reports has_more | Bug-encoding | Replace with the T03 zero-limit policy |
| `pagination.rs:109` search_paged_first_page | Search page 1 | Contract | Preserve; typo bypass is T02 |
| `pagination.rs:120` search_paged_second_page | Search page 2 | Contract | Preserve |
| `pagination.rs:130` search_paged_empty_page_reports_guidance | Empty page reports guidance | Contract | Preserve |
| `typo.rs:33` levenshtein_distances | Distance examples | Contract | Preserve |
| `typo.rs:41` close_respects_max_distance | Distance bound | Contract | Preserve |
| `typo.rs:48` find_close_matches_matches_within_bound | Close match returned | Contract | Preserve |
| `typo.rs:57` find_close_matches_ignores_queries_without_terms | Filters alone do not close-match | Contract | Preserve |
| `typo.rs:65` query_newest_is_bounded | Limit bounds rows | Contract | Preserve; `usize::MAX` is T04 |
| `typo.rs:79` query_newest_caps_at_limit | 60 rows capped at 50 | Contract | Preserve |
| `typo.rs:97` search_falls_back_to_typo_matches | Typo fallback ignores `type:exe` | Bug-encoding | Replace with the T02 filter policy |
| `typo.rs:111` search_reports_guidance_on_empty_result | Empty result reports guidance | Contract | Preserve |

## IPC and logging

| Test | Current behavior | Class | 30b action |
|---|---|---|---|
| `desktop/error_paths.rs:60` organizer_search_length_and_kind_boundaries | 513 rejected, 512 parser error, folder empty, bogus kind error | Characterization | Replace with the D5 IPC/DTO contract; 512/513 and folder mapping are T10 |
| `desktop/error_paths.rs:98` organizer_list_is_unpaginated_and_all_file_kind | List returns all rows as file kind | Characterization | Replace with the D5 pagination/kind contract |
| `desktop/error_paths.rs:112` organizer_failure_logs_are_redacted | Logs omit markers and absolute paths | Contract | Preserve |
| `desktop/error_paths.rs:142` organizer_error_kind_mapping_is_typed | Typed kind mapping | Contract | Preserve |
| `crates/core/tests/logging_leak.rs` (6 tests) | Leak markers absent, schema valid | Contract | Preserve |
| `crates/core/tests/fuzz_corpus.rs` (3 tests) | Corpus replay and tier-1 oracles | Contract | Preserve |
| `crates/desktop/src-tauri/src/lib.rs` logging test | IPC error text not stored | Contract | Preserve |

## Known gaps

These findings have characterization coverage but no test that asserts the fixed behavior:

- T01 NUL/control query: `f06_nul_in_query_is_an_fts_error_and_a_tracked_finding` records the error, not the fix.
- T02 typo filter bypass: `typo.rs:97` and `f07_typo_fallback_ignores_filters_currently` record the bypass.
- T03 zero limit and typo pagination: `pagination.rs:100` and `f07_search_paged_pages_do_not_overlap_and_past_end_is_empty` record current behavior.
- T04 `query_newest(usize::MAX)`: `f07_query_newest_with_max_usize_is_unbounded_currently` records the unbounded result.
- T05 content loading: `f07_filter_and_page_results_load_content_unbounded` records the load.
- T06 33k variables, suffix stats, checkpoint schema: the three `f05_*` tests record the current limits and schema.
- T07 root `/` and empty key: `f03_root_slash_prune_misses_every_row_currently` and `f03_empty_root_key_deletes_absolute_rows_currently` record the prune.
- T08 newer and corrupt schema: the two `f07_*` schema tests record accept/fail-open.
- T09 locked write, sweep first-error, pending outside root, watcher panic, zero queue: the `f04_*` and `f07_locked_write_*` tests record current behavior.
- T10 organizer folder, list pagination, 512/513: the two desktop tests record current behavior.
- T11 non-UTF8, symlink, max_files, metadata purge: `f09_*`, `scan_store.rs:522`, and `f02_max_files_*` record current behavior.
- T12 audit-only gaps: extraction absence, `Store::connection` visibility, and the unreachable `order_records` unwrap are documented, not behavior-pinned.
- T13 overflow skip: `f06_overflow_filters_are_skipped_without_panic` records the silent skip after the 30a panic fix.

## Counts

- 34 characterization/contract tests in `crates/core/tests/error_paths.rs`.
- 6 leak tests in `crates/core/tests/logging_leak.rs`.
- 3 corpus replay tests in `crates/core/tests/fuzz_corpus.rs`.
- 4 organizer/IPC tests in `crates/desktop/src-tauri/tests/error_paths.rs`.
- 1 IPC logging test in `crates/desktop/src-tauri/src/lib.rs`.
- Existing contract suites: `scan_store.rs` (29 test functions), `sweep.rs` (7), `reconcile.rs` (4), `watch.rs` (9), `pagination.rs` (8), `typo.rs` (8), `filters.rs` (7), `query.rs` (12), `search_hostile.rs` (7), `store_contract.rs` (12), `fingerprint_contract.rs` (7).

No code changes are made by this unit. The matrix is the pin for units 2 through 8.