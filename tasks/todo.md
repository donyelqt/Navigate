# Task List: Navigate

Status snapshot: 2026-12-31. Phase 00 is verified. Phase 01 is verified 2026-12-31: scanner traversal, options, exclusions, and the file limit are merged (PR #15); the SQLite schema and idempotent upsert/remove merged in PRs #12 and #13, with the schema in crates/core/migrations/0001_init.sql (PR #29); metadata-only sync and root-scoped removal are merged (PR #16), with tests in PR #24; checkpoint storage merged in PR #18; batched resume merged in PR #31; the 100k smoke merged in PR #33. Later phases are planned.

## Structure

The todo is a work queue, not the module map. `tasks/capability-map.md` owns module boundaries and build order; the Cargo workspace owns the Rust boundary.

- One module seam per task. Two seams means two tasks.
- Implementation lives in the module that owns the concept. Surface tests live in `tests/`; inline unit tests are only for private helpers.
- Split every task marked Large by seam before implementation, not after.
- Tests never live in an implementation file for surface behavior. No file grows past a readable size without a stated reason.
- Layout: `crates/core/src/lib.rs` plus one directory per module under `crates/core/src/` (`scan/`, `store/`, `fingerprint/`), each module in `mod.rs`. `crates/desktop` stays flat (`src/lib.rs`) until Task 25; the Tauri shell is then split by seam.

## Phase 0 — Scaffold and CI

- [x] Task 1: Create the Cargo workspace, Tauri placeholder, Vite/React app, and Next.js site
  - Description: Create the repository shape and minimal buildable surfaces for core, desktop, app, and site.
  - Acceptance: `cargo metadata` succeeds; the app and site install and build; the desktop crate is a placeholder that does not block core tests.
  - Verify: `cargo test --workspace --locked`; `pnpm -C app build`; `pnpm -C site build`.
  - Dependencies: None
  - Files likely touched: `Cargo.toml`, `crates/core/Cargo.toml`, `crates/desktop/Cargo.toml`, `app/package.json`, `site/package.json`
  - Scope: Medium
  - Status: Verified 2026-12-30.

- [x] Task 2: Add `.gitattributes`, editor config, and formatting rules that pass on a fresh Windows clone
  - Description: Force LF text files, configure Rust/Prettier formatting, and prevent CRLF drift.
  - Acceptance: `cargo fmt --all --check` and the app format check pass on a fresh clone; no CRLF surprises in tracked text files.
  - Verify: `cargo fmt --all --check`; `pnpm -C app format:check`; inspect a fresh clone checkout.
  - Dependencies: Task 1
  - Files likely touched: `.gitattributes`, `.editorconfig`, `rustfmt.toml`, Prettier config
  - Scope: Small
  - Status: Verified 2026-12-30.

- [x] Task 3: Add CI for Rust, app, and site; make no-code jobs skip cleanly
  - Description: Add windows-latest CI for Rust format/clippy/test, app typecheck/lint/test/build, and site build.
  - Acceptance: Every existing path runs its checks; jobs without code skip without failing; no secret or generated directory is published.
  - Verify: Open a PR with a trivial docs change and confirm all relevant jobs complete green.
  - Dependencies: Task 2
  - Files likely touched: `.github/workflows/ci.yml`
  - Scope: Medium
  - Status: Verified 2026-12-30.

- [x] Task 4: Verify CI green on a pull request, app build/typecheck/lint/test, and site build
  - Description: Run the full local and CI checks on the scaffold and record the result.
  - Acceptance: Rust tests, clippy with warnings denied, fmt, app checks, and site build are green; the PR check is green.
  - Verify: `cargo test --workspace --locked`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo fmt --all --check`; app and site commands; `gh pr checks`.
  - Dependencies: Task 3
  - Files likely touched: `.github/workflows/ci.yml`, `tasks/index.md`
  - Scope: Small
  - Status: Verified 2026-12-30.

**Checkpoint:** a fresh clone and a pull request run the same checks green. The repo has no secrets, `node_modules`, or `target/` committed.

## Phase 1 — Scanner and store

- [x] Task 5: Define scanner options and fingerprint records
  - Description: Define the scanner input contract and the metadata record written to the store. Include root, max depth, exclusions, and whether the scan is streamed or batched.
  - Acceptance: The option type makes root, depth, and exclusions explicit; the record carries path, name, ext, size, mtime, kind, content-index state, extract version, and status; the path is canonical before storage.
  - Verify: Type-level and unit tests for defaults and invalid depth; a fixture scan returns the expected record fields.
  - Dependencies: None. The record is defined first; the traversal consumes it.
  - Files likely touched: `crates/core/src/scan/mod.rs`, `crates/core/src/lib.rs`, `crates/core/tests/scan_contract.rs`
  - Scope: Medium
  - Status: Verified 2026-12-30 (PR #15).

- [x] Task 6: Implement the bounded walk with sorted results, symlink skipping, symlinked-root rejection, missing-root errors, and depth semantics
  - Description: Replace or wrap the current simple traversal with the bounded options contract. Keep regular files only, skip symlinks, reject a symlinked root, and return an error for a missing root.
  - Acceptance: Files at depths 1..N are found; `max_depth` 0 returns none; direct files are depth 1; results are sorted; symlinks are skipped; a symlinked root is rejected; a missing root errors.
  - Verify: Unit and integration tests for depth, sorting, symlinks, root rejection, missing root, and empty root; run on Windows and Unix where symlink creation is permitted.
  - Dependencies: Task 5
  - Files likely touched: `crates/core/src/scan/mod.rs`, `crates/core/tests/scan.rs`
  - Scope: Medium
  - Status: Verified 2026-12-30 (PR #15); options, exclusions, and the file limit are landed.

- [x] Task 7: Add the SQLite schema and transactional migration
  - Description: Create `files`, `texts`, normal FTS5 `files_fts`, `checkpoint`, and `settings`; migrate `user_version` transactionally; enable WAL and foreign keys.
  - Acceptance: A new database gets the v1 schema; reopening does not duplicate or alter data; FTS5 is usable; contentless behavior is not assumed; the migration is transactional.
  - Verify: Open, inspect tables, insert/query FTS, reopen and preserve rows; run under `cargo test --workspace --locked`.
  - Dependencies: Task 5
  - Files likely touched: `crates/core/src/store/mod.rs`, `crates/core/migrations/0001_init.sql`, `crates/core/src/lib.rs`, `crates/core/tests/store.rs`
  - Scope: Medium
  - Status: Merged 2026-12-30 (PR #12); schema in crates/core/migrations/0001_init.sql (PR #29).

- [x] Task 8: Add idempotent `upsert_file` and `remove_file` with transactional text and FTS maintenance
  - Description: Insert or update one file, its text, and its FTS row in one transaction; make an unchanged record a no-op; remove text/file/FTS rows transactionally.
  - Acceptance: Repeated identical upserts leave `indexed_at` unchanged; changed content and metadata update the text and FTS rows; textless upserts index only path/name; removal is idempotent; no orphaned rows.
  - Verify: Unit tests for insert, idempotent re-upsert, metadata/content updates, removal, textless indexing, and stale FTS removal; rollback probe if practical.
  - Dependencies: Task 7
  - Files likely touched: `crates/core/src/store/mod.rs`, `crates/core/tests/store.rs`
  - Scope: Medium
  - Status: Merged 2026-12-30 (PR #13).

- [x] Task 9: Integrate scanner output with store upserts and prove a second unchanged scan produces zero updates
  - Description: Upsert each scanner result through the store's per-file transaction, handle empty pages, and compare a second scan by count/upserts.
  - Acceptance: A known tree indexes once; a second unchanged scan makes zero changes; a changed file updates only that row; a removed file disappears; counts and errors are reported honestly. Each upsert is one store transaction per file; an empty scan is legal and removes that root's rows, so callers pass real scan results.
  - Verify: Integration test over a tempdir with files, nested dirs, and a removed/updated file; assert row counts, FTS hits, and zero-op re-scan.
  - Dependencies: Task 6, Task 7, Task 8
  - Files likely touched: `crates/core/src/scan/mod.rs`, `crates/core/src/store/mod.rs`, `crates/core/tests/scan_store.rs`
  - Scope: Large
  - Status: Merged (PR #16); tests in PR #24.

- [x] Task 10: Add checkpoint/resume so a killed scan resumes instead of restarting and produces the same rows as a cold scan
  - Description: Persist a per-root cursor after each committed batch and resume from it. The checkpoint is written after the batch, not in the same transaction as the upserts, so a crash can re-upsert the last batch; re-running converges because upserts are idempotent and the prefix fingerprint is rechecked.
  - Acceptance: A simulated kill after a batch resumes from that point; the final rows match a cold scan; a second resume with no new work is stable; a missing checkpoint starts safely.
  - Verify: Kill/abort test with injected batch size; compare cold and resumed row sets; test checkpoint corruption or missing root behavior.
  - Dependencies: Task 9
  - Files likely touched: `crates/core/src/scan/mod.rs`, `crates/core/tests/scan_store.rs`
  - Scope: Large
  - Status: Merged (PR #31).

- [x] Task 11: Run the 100k synthetic-file smoke test and record measured numbers, not a gate yet
  - Description: Create a 100k-file synthetic tree, scan it, and record time, file count, errors, and memory or peak RSS where measurable.
  - Acceptance: The scan completes; the record includes hardware/OS/method/corpus; no result is called a gate.
  - Verify: Run the smoke test or a documented script; save the output in the task notes or `docs/PERFORMANCE.md` when the phase gate is ready.
  - Dependencies: Task 9
  - Files likely touched: `crates/core/tests/perf_smoke.rs`, `docs/PERFORMANCE.md`
  - Scope: Medium
  - Status: Merged (PR #33).

- [x] Task 12: Close the phase with cold-versus-resumed equality, enforced depth/file limits, and green core tests
  - Description: Enforce maximum depth and file count, run the exit checks, and update the phase status.
  - Acceptance: `cargo test -p navigate-core` is green; resumed equals cold; limits are enforced; the 100k smoke is recorded; no unguarded full-disk walk.
  - Verify: Run the exit-check tests and the full workspace test; inspect the limit implementation; record the date and result.
  - Dependencies: Tasks 5-11
  - Files likely touched: `crates/core/src/scan/mod.rs`, `crates/core/src/store/mod.rs`, `crates/core/tests/*`, `tasks/index.md`
  - Scope: Medium
  - Status: Merged (PR #36).

**Checkpoint:** a tree with known files, exclusions, and nested paths indexes correctly; a re-scan is a no-op; a killed scan resumes; the 100k smoke completes with recorded numbers.

## Phase 2 — Search engine

- [x] Task 13: Implement the query parser for quoted phrases, filters, token bounds, and honest errors
  - Description: Parse phrases, `type:`, `size:`, `date:`, plain tokens, and malformed input. Bound token count and length.
  - Acceptance: Valid queries produce a token/filter AST; malformed input returns a safe error; quoted phrases are preserved; filters parse with units and dates; no unbounded input.
  - Verify: Unit tests for valid and invalid queries, phrases, filters, token bounds, and error shape.
  - Dependencies: Task 12
  - Files likely touched: `crates/core/src/query/mod.rs`, `crates/core/src/lib.rs`, `crates/core/tests/query.rs`
  - Scope: Medium
  - Status: Merged (PR #38, #39, #40).

- [x] Task 14: Build the escaped FTS5 MATCH parser and the hostile-input suite
  - Description: Convert the parsed query into a safely quoted FTS5 MATCH expression. Reject or escape operators, quotes, backslashes, and injection attempts.
  - Acceptance: Normal queries search correctly; hostile inputs never crash or leak; no raw user text reaches FTS5 unescaped; the suite covers quotes, OR/AND, backslashes, unicode, long input, and token limits.
  - Verify: Unit tests for the MATCH builder and hostile cases; run the suite in CI.
  - Dependencies: Task 13
  - Files likely touched: `crates/core/src/search/mod.rs`, `crates/core/src/lib.rs`, `crates/core/tests/search_hostile.rs`
  - Scope: Medium
  - Status: Merged (PR #42, #43, #44).

- [x] Task 15: Implement scoring and deterministic ordering with a pinned ranking corpus
  - Description: Score name, path, and content with fixed weights, prefix bonus, and tie-break by score, mtime desc, path asc.
  - Acceptance: The pinned corpus returns the exact expected order; two identical queries return identical vectors; ordering does not depend on insertion order.
  - Verify: Ranking corpus test with pinned expected order; determinism test running the same query twice; a test that inserts results in a different order and gets the same ranking.
  - Dependencies: Task 14
  - Files likely touched: `crates/core/src/score/mod.rs`, `crates/core/src/lib.rs`, `crates/core/tests/ranking.rs`
  - Scope: Large
  - Status: Merged (PR #46, #47, #48, #49).

- [x] Task 16: Move filters into SQL with indexes on ext, kind, and mtime
  - Description: Apply type, size, and date filters in SQL before or with the candidate query, with supporting indexes.
  - Acceptance: Filters reduce candidates in SQL; the test can observe the query plan or a bounded candidate count; results match a reference implementation; indexes exist.
  - Verify: Integration tests with a large fixture and query-plan or candidate-count assertions; compare filtered results to a reference.
  - Dependencies: Task 15
  - Files likely touched: `crates/core/migrations/0002_indexes.sql`, `crates/core/src/store/mod.rs`, `crates/core/src/search/mod.rs`, `crates/core/tests/filters.rs`
  - Scope: Medium
  - Status: Merged (PR #51, #53, #54, #55, #56).

- [x] Task 17: Add bounded typo fallback, `elapsed_ms`, and empty-result guidance
  - Description: Add a bounded Levenshtein fallback only under a candidate threshold, with a bounded scan set; return elapsed time and honest empty guidance.
  - Acceptance: Typo fallback improves recall without unbounded cost; `elapsed_ms` is present and plausible; empty queries return guidance; worst case stays bounded.
  - Verify: Unit tests for fallback cost bound and empty results; a bounded-set test that measures worst-case work and asserts it stays under the cap.
  - Dependencies: Task 16
  - Files likely touched: `crates/core/src/typo/mod.rs`, `crates/core/src/lib.rs`, `crates/core/src/store/mod.rs`, `crates/core/src/search/mod.rs`, `crates/core/tests/filters.rs`, `crates/core/tests/typo.rs`
  - Scope: Medium
  - Status: Merged (PR #58, #59, #60, #61, #62).

- [x] Task 18: Add pagination and a 100k-row perf gate, run in CI twice
  - Description: Implement limit/offset with `has_more`, boundary handling, and a 100k-row p95 gate below 300 ms on the recorded hardware class. The 100k rows match Task 11's corpus scale, not 1M.
  - Acceptance: Offset/limit boundaries are correct; `has_more` math is right; the perf gate passes twice in CI; the number is recorded with methodology.
  - Verify: Pagination tests; perf test run twice in CI; `docs/PERFORMANCE.md` entry if measured.
  - Dependencies: Task 17
  - Files likely touched: `crates/core/src/store/mod.rs`, `crates/core/src/search/mod.rs`, `crates/core/tests/pagination.rs`, `crates/core/tests/perf.rs`, `.github/workflows/ci.yml`, `docs/PERFORMANCE.md`
  - Scope: Large
  - Status: Merged (PR #64, #65, #67, #68, #69, #70, #71, #72).

- [x] Task 19: Close the phase with determinism, hostile-input, pagination, and perf evidence
  - Description: Run the exit checks and update the phase status.
  - Acceptance: Determinism is byte-identical; hostile suite passes; pagination boundaries pass; the perf gate is green in two CI runs; no unbounded scan.
  - Verify: Full core tests, two perf CI runs, manual review of the perf methodology, and the phase exit check.
  - Dependencies: Tasks 13-18
  - Files likely touched: `crates/core/tests/*`, `.github/workflows/ci.yml`, `docs/PERFORMANCE.md`, `tasks/index.md`
  - Scope: Medium
  - Status: Merged (PR #73).

**Checkpoint:** identical queries return identical vectors; hostile inputs never crash or leak; filters stay SQL-side; p95 meets the target or the Tantivy trigger is recorded.

## Phase 3 — Change detection

- [x] Task 20: Add per-root watchers, 500 ms debounce, and one upsert queue
  - Description: Add OS watchers per root, debounce events, and funnel create/change/delete into one idempotent upsert queue.
  - Acceptance: A create event updates the index without polling; events coalesce; the queue is bounded or backpressured; duplicate events do not duplicate rows.
  - Verify: Event-simulation tests for create/change/delete; duplicate-event test; queue bounds/backpressure test.
  - Dependencies: Task 12
  - Files likely touched: `crates/core/src/watch.rs`, `crates/core/src/change.rs`, `crates/core/tests/watch.rs`
  - Scope: Large
  - Status: Merged (PR #74, #75, #76, #77, #78, #79, #80).

- [x] Task 21: Add the periodic fingerprint sweep with an injected clock and a 15-minute default
  - Description: Scan roots on an interval, fingerprint changed paths, and reconcile through the same idempotent path.
  - Acceptance: A simulated missed event is caught within the interval in test time; the sweep uses the injected clock; it does not scan unbounded paths; it reports errors without breaking search.
  - Verify: Clock-injection test for missed events; sweep bounds test; error-path test; reconciliation idempotence test.
  - Dependencies: Task 20
  - Files likely touched: `crates/core/src/sweep.rs`, `crates/core/src/change.rs`, `crates/core/tests/sweep.rs`
  - Scope: Large
  - Status: Merged (PR #81, #82, #83, #84, #85).

- [x] Task 22: Handle delete/prune and rename/move as delete plus insert, with FTS cleanup
  - Description: Prune vanished paths, treat rename/move as remove plus upsert, and ensure text and FTS rows are removed.
  - Acceptance: A deleted file disappears from files, texts, and FTS; a rename produces one new row and no old row; a move does not duplicate; no orphaned rows remain.
  - Verify: Integration tests for delete, rename, move, and FTS absence; rerun to prove idempotence.
  - Dependencies: Task 21
  - Files likely touched: `crates/core/src/change.rs`, `crates/core/src/store/mod.rs`, `crates/core/tests/change.rs`
  - Scope: Medium
  - Status: Merged (PR #87, #88).

- [x] Task 23: Add watcher-failure fallback and startup reconciliation, including idempotent replay
  - Description: If the watcher fails, degrade to sweep-only; at startup, replay pending events, prune vanished paths, and reconcile safely.
  - Acceptance: A throwing watcher does not error the search path; reconciliation twice changes nothing; missing events are caught by the sweep; startup with a partial queue converges.
  - Verify: Throwing-watcher test; double-reconciliation test; partial-queue startup test; sweep-caught-event test.
  - Dependencies: Task 22
  - Files likely touched: `crates/core/src/watch.rs`, `crates/core/src/sweep.rs`, `crates/core/tests/reconcile.rs`
  - Scope: Large
  - Status: Merged (PR #89, #90, #91).

- [x] Task 24: Close the phase with create/rename/delete/move/ext-change coverage and a throwing-watcher test
  - Description: Run the exit checks and update the phase status.
  - Acceptance: Core tests are green; every mutation path has a test; watcher failure leaves the index consistent; idempotence holds; any latency claim is measured and recorded.
  - Verify: Full core tests, mutation coverage report, throwing-watcher test, and `PERFORMANCE.md` if a latency number is claimed.
  - Dependencies: Tasks 20-23
  - Files likely touched: `crates/core/tests/*`, `docs/PERFORMANCE.md`, `tasks/index.md`
  - Scope: Medium
  - Status: Merged (PR #92, #93, #94).

**Checkpoint:** a simulated missed event is caught by the sweep; a watcher failure degrades to sweep-only; reconciliation twice changes nothing.

## Phase 4 — Desktop shell

- [x] Task 25: Add the Tauri 2 shell, validated commands, CSP, minimal capabilities, and no HTTP client
  - Description: Create the desktop crate, expose validated commands, lock CSP to self, minimize capabilities, and ensure no HTTP client is linked.
  - Acceptance: Commands are registered and validated; they use `spawn_blocking`; errors are redacted; CSP/capabilities are minimal; the dependency graph has no HTTP client.
  - Verify: `cargo check`/`clippy`/tests; inspect capabilities/CSP; dependency audit for HTTP clients; a smoke command invocation.
  - Dependencies: Task 12
  - Files likely touched: `crates/desktop/src-tauri/src/lib.rs`, `crates/desktop/Cargo.toml`, `tauri.conf.json`, capabilities
  - Scope: Large
  - Status: Merged (PR #95, #96, #97, #98, #99, #100, #101, #102, #103, #104, #105, #106, #107, #108, #109, #110, #111, #126, #127, #128).

- [x] Task 26: Add the React palette, virtualized results, filters, settings, and index progress
  - Description: Build the global Ctrl+K palette, result list, filters, settings, and index progress against the service interface.
  - Acceptance: The palette opens globally; results are virtualized; filters work; settings persist through the service; progress is honest; keyboard and focus behavior are usable.
  - Verify: Component tests for palette/results/filters/settings/progress; keyboard/focus check; responsive check at mobile and desktop widths.
  - Dependencies: Tasks 25 and 27
  - Files likely touched: `app/src/...`, `app/src/components/...`
  - Scope: Large
  - Status: Merged (PR #114, #115, #116, #117, #118, #119, #120).

- [ ] Task 27: Add the service interface and the mock/real contract test
  - Description: Define `OrganizerService` with mock and Tauri adapters; add a contract test that asserts identical shapes for the same calls.
  - Acceptance: Both adapters implement the interface; the contract test passes; mock-only UI tests are labeled as such; real parity is covered.
  - Verify: Contract test with representative calls; typecheck/lint/test; a deliberate adapter shape mismatch fails the test.
  - Dependencies: Task 25
  - Files likely touched: `app/src/services/...`, `app/src/services/__tests__/...`
  - Scope: Medium
  - Status: Merged (PR #131, #132, #133, #134, #135, #136, #137).

- [x] Task 28: Run the real-machine flow: index a folder or drive, search, open, and reveal
  - Description: Install/run the desktop shell on a real Windows machine, index a real folder or drive, search, open, and reveal.
  - Acceptance: The flow completes; results are correct; open/reveal works; index progress and errors are honest; the machine, date, and result are recorded.
  - Verify: Manual run with screenshots or notes; record in `docs/PERFORMANCE.md` or a notes file with hardware and result.
  - Dependencies: Tasks 25-27
  - Files likely touched: `docs/PERFORMANCE.md`, `tasks/index.md`, app/desktop manual notes
  - Scope: Medium
  - Status: Complete (real-machine flow PASS recorded in docs/PERFORMANCE.md, 2027-01-01; code merged in PRs #142, #143, #144).

- [x] Task 29: Close the phase with green core/app tests, the contract test, and a recorded real-machine run
  - Description: Run the exit checks and update the phase status.
  - Acceptance: Core/app tests and contract test are green; the real-machine flow is recorded; no HTTP client is linked; no mock-only claim stands in for real parity.
  - Verify: Full test/build commands, `gh pr checks`, and the recorded real-machine run.
  - Dependencies: Tasks 25-28
  - Files likely touched: `tasks/index.md`, `docs/PERFORMANCE.md`, `.github/workflows/ci.yml`
  - Scope: Medium
  - Status: Complete (Phase 04 close recorded 2027-01-01; see tasks/index.md).

**Checkpoint:** the real flow works on a real Windows machine; mock and adapter shapes match; the binary has no linked HTTP client.

## Phase 5 — Hardening and measurement

- [x] Task 30a: Parser fuzzing, seed corpus, and error-path audit (audit-only)
  - Description: Add `cargo-fuzz` for current pure seams (`query_parse` primary, UTF-8 `fingerprint`, fixed read-only seeded `search`), a checked-in seed corpus with replay, minimal redacted logging, and characterization/contract tests for the P0/P1 findings in `docs/error-path-audit.md`. Freeze current APIs and behavior; only fuzz-found crashes/hangs/OOM are fixed with regression tests. Semantic findings are characterized and tracked to 30b.
  - Acceptance: No untracked crash, OOM, hang, or safety-invariant violation in the one-hour window; known semantic findings tracked with issue/seed/triage; corpus replay clean; leak tests pass; one-hour parallel run (three targets, 3600 s each, wall-clock one hour) with a recorded report.
  - Verify: One-hour fuzz per target plus 60 s PR smoke; corpus replay; audit/leak tests; overflow-flagged tests; PR checks.
  - Dependencies: Task 19
  - Files: `crates/core/fuzz/`, `crates/core/tests/fuzz_corpus.rs`, `crates/core/tests/error_paths.rs`, logging module, `docs/task30a-plan.md`, `docs/error-path-audit.md`.
  - Scope: Medium.
  - Status: Complete (merged 2027-01-02 as PR #149, `b56775c`; plan/audit/ADR in `docs/task30a-plan.md`, `docs/error-path-audit.md`, `docs/adr/0005-task30b-refactor.md`).

- [x] Task 30b: Fix audited P0/P1 findings with a production refactor plan and ADR
  - Description: Implement the 30b/ADR decisions from `docs/adr/0005-task30b-refactor.md`: content policy, fingerprint key/reindex, reconcile/resume/queue semantics, migration/open, IPC result/display-path contract, organizer concurrency, checkpoint schema, and `Store::connection` routing. Requires caller/test inventory, migration/reindex parity, and test updates.
  - Acceptance: Each finding fixed or explicitly deferred with an ADR; caller/test inventory complete; no regression; migration/reindex plan executed or explicitly blocked; updates the characterization tests that pinned current buggy behavior.
  - Verify: 30a audit reruns clean; caller/test inventory diff; migration/reindex parity; PR checks; updated characterization tests.
  - Dependencies: Task 30a.
  - Files: core scan/sync/store/query/search/watch/change modules, organizer, migrations.
  - Scope: Large.
  - Status: Complete 2027-01-02 with explicit deferrals and open product calls tracked in `docs/decisions/30b.md`. Unit 1 inventory/test matrix merged PR #150 (`597cc6b`). Unit 2 content-preserving upsert merged PRs #152 (`21fd5ed`), #153 (`4c77386`), and #154 (`12d8abd`). Unit 3 root/prune scope and complete-scan gates merged PRs #158 (`a25d83c`), #159 (`75f7ba5`), and #161 (`c90307a`). Unit 4 change guards and queue logging merged PR #160 (`54e96b6`), and transactional organizer indexing merged PRs #162 (`c91f644`) and #163 (`ebcf00d`). Unit 5 is complete: PR #166 (`3eb15b3`) added newer-schema rejection, a busy timeout, a pre-migration backup, and transactional rollback; PR #168 (`55467d6`) added migration quarantine with backup restore. A version 0 file is quarantined without restoration because it has no backup; the app writes no version 0 data. Unit 7 checkpoint schema and 33k resume merged PR #173 (`7f6ada3`). Unit 8 curated store API merged PRs #170, #171, and #174. T01/T13 parser fixes merged PR #183 (`caba4ab`); T03/T04 store limits merged PR #184 (`a092159`, now on main); T02 typo filters merged PR #185; T03 search zero-limit and typo pagination merged PR #186. T01/T02/T03/T04/T13 characterizations were removed in prep PRs #179-#182; three regressions were re-enabled in test PRs #187, #188, and #196, while T01/T13/T04 are covered by the new parser/store unit tests merged in #183, #184, and #186; the stale T04 characterization was removed in PR #189. Reconcile production wiring and the IPC result contract remain open calls; unit 6 IPC needs product confirmation. T05 content loaded in lists/pages, T10 organizer/IPC pagination and kind mapping, and parts of T11/T12 are deferred or blocked by D3/D5; see `docs/decisions/30b.md`.

- [x] Task 31: Measure startup budget, first-index progress honesty, and idle CPU over five minutes
  - Description: Measure startup, first-index progress, and idle CPU on a recorded machine; verify progress does not claim completion before work is done.
  - Acceptance: Startup and first-index numbers are recorded; idle CPU is approximately zero over five minutes; progress is honest; no spin loop.
  - Verify: Timed runs with hardware/OS/method; five-minute idle window; inspect CPU; compare progress states.
  - Dependencies: Tasks 29 and 30
  - Files likely touched: `docs/PERFORMANCE.md`, startup/progress code
  - Scope: Medium
  - Status: Complete, recorded 2027-01-02 in `docs/PERFORMANCE.md` (PR #197). Startup cold 1,657 ms, warm 470-504 ms; first index 1,503 files in 431 ms; progress monotonic and honest; idle CPU 0.047 s app and 2.67 s including WebView2 over 303,528 ms.

- [x] Task 32: Fill `docs/PERFORMANCE.md` with measured numbers, hardware, method, corpus, and percentiles
  - Description: Record measured p50/p95/p99, memory, errors, and environment for the claims that are ready.
  - Acceptance: Every number has hardware, method, corpus, and date; no unmeasured target is presented as measured; the file is readable and reproducible.
  - Verify: Read through every number; rerun one or two measurements; check labels; compare with task claims.
  - Dependencies: Task 31
  - Files likely touched: `docs/PERFORMANCE.md`
  - Scope: Small
  - Status: Complete, recorded 2027-01-02 in `docs/PERFORMANCE.md` (PR #200): 100k paged query p50 43 ms, p95 53 ms, p99 58 ms; insert 735 ms; perf process working set 9.2 MiB; app idle working set 434.8 MiB.

- [x] Task 33: Update landing-page labels from target to measured only where the measurements exist
  - Description: Replace target labels with measured labels only when `PERFORMANCE.md` supports them; keep target labels otherwise.
  - Acceptance: No unmeasured number is shown as measured; every measured number links back to methodology; no invented proof.
  - Verify: Site content review; compare every number to `PERFORMANCE.md`; build and check.
  - Dependencies: Task 32
  - Files likely touched: `site/...`, `docs/PERFORMANCE.md`
  - Scope: Small
  - Status: Complete, recorded 2027-01-02 (PRs #203 and #204). Main and editorial pages mark idle CPU as measured (0.047 s desktop CPU over 5 min) with a PERFORMANCE.md method link; the 1M-file search, 500 GB index, and installer rows remain targets because no matching measurement exists. The terminal variant has no measured claim.

- [x] Task 34: Close the phase with a clean fuzz run, recorded idle CPU, and only measured public numbers
  - Description: Run the exit checks and update the phase status.
  - Acceptance: Fuzz is clean for one hour; idle CPU is recorded; `PERFORMANCE.md` has only measured numbers with methodology; landing labels match.
  - Verify: Fuzz run, idle-CPU run, `PERFORMANCE.md` review, site build, and a full read of the numbers.
  - Dependencies: Tasks 30-33
  - Files likely touched: `docs/PERFORMANCE.md`, `site/...`, `tasks/index.md`
  - Scope: Medium
  - Status: Complete 2027-01-02. Fixed-tree one-hour fuzz clean (fuzz/acceptance-1h.md); startup, progress, idle CPU, and percentiles recorded (docs/PERFORMANCE.md); landing labels match (#203, #204); Phase 05 verified.

**Checkpoint:** fuzz is clean for one hour, idle CPU is recorded, and `PERFORMANCE.md` contains no unmeasured claim.

## Phase 6 — Packaging and release

- [x] Task 35: Add the unsigned NSIS installer, versioned build, release workflow, and SHA256SUMS
  - Description: Build the NSIS installer on tag `v*`, generate SHA256SUMS, and publish a GitHub Release with artifacts.
  - Acceptance: The workflow produces an installer and checksums; the installer is labeled unsigned; the checksum file covers the shipped artifacts; the release is associated with the tag.
  - Verify: Trigger a test tag or dry run where possible; inspect artifacts; run SHA256 verification on the build machine; document the clean-machine check separately.
  - Dependencies: Task 29 and a working desktop build from Task 25
  - Files likely touched: `.github/workflows/release.yml`, `app/src-tauri/...`, `docs/...`
  - Scope: Large
  - Status: Complete 2027-01-02 (PRs #209, #210, #211, #212). Tag `v0.1.0` built and published a release named "Navigate v0.1.0 (unsigned)" with `Navigate_0.1.0_x64-setup.exe` and `SHA256SUMS.txt`; downloaded installer SHA256 matched the checksum. Clean-VM install remains Task 36.

- [x] Task 36: Test clean-VM install, upgrade from the previous version, and uninstall behavior
  - Description: Install on a clean VM, upgrade from the prior release, and uninstall; record what happens to the data directory.
  - Acceptance: Install and first run succeed; upgrade preserves or intentionally resets data per documented behavior; uninstall behavior is confirmed and documented; checksums verify on a clean machine, not just the build machine.
  - Verify: Clean-VM run; upgrade run; uninstall run; checksum verification; record results and dates.
  - Dependencies: Task 35
  - Files likely touched: `docs/...`, `tasks/index.md`, release artifacts notes
  - Scope: Medium
  - Status: Complete 2027-01-02. Clean windows-latest run 53301925291 passed checksum, silent install, and silent uninstall; upgrade run 53304686003 installed v0.1.1 over v0.1.0, preserved app data sentinel, and uninstalled while retaining app data. Local host install/launch/uninstall also passed. Evidence: `docs/release-verification.md`.

- [x] Task 37: Close the phase with a downloadable installer, verifying checksums on a clean machine, and documented uninstall behavior
  - Description: Run the exit checks and update the phase status.
  - Acceptance: The release workflow produces artifacts; a clean VM installs and verifies; checksums verify on the clean machine; uninstall behavior is documented and confirmed.
  - Verify: Release artifacts, clean-VM logs, checksum output, uninstall notes, and a final read of the docs.
  - Dependencies: Tasks 35-36
  - Files likely touched: `.github/workflows/release.yml`, `docs/...`, `tasks/index.md`
  - Scope: Medium
  - Status: Complete 2027-01-02. v0.1.0 and v0.1.1 releases published; clean-runner checksum/install/uninstall/upgrade passed (runs 53301925291 and 53304686003); uninstall keeps app data and is documented in `docs/release-verification.md`; Phase 06 verified.

**Checkpoint:** the release workflow produces artifacts; a clean VM installs and verifies; uninstall leaves the data directory behavior documented.

## Phase 7 — Landing page

- [x] Task 38: Build or review the three variants, choose a winner, and promote it to `/`
  - Description: Review the existing variants in live mode, choose one, and promote it to `/`; retire or keep variants under `/variants`.
  - Acceptance: Three variants exist and build; the winner is chosen with a reason; the winner is at `/`; the choice and date are recorded; the other routes behave as documented.
  - Verify: Live review of all three; build; route check; record the winner in `tasks/index.md`.
  - Dependencies: Task 4
  - Files likely touched: `site/...`, `tasks/index.md`
  - Scope: Medium
  - Status: Complete 2027-01-02. One site, three linked pages sharing the Blood Lang taste: `/` is the main Reference page with the WebGL hero; `/editorial` is the story page; `/terminal` is the live search demo page. All three build and return 200. Chosen structure recorded in `tasks/index.md`.

- [x] Task 39: Enforce zero third-party requests, no external fonts, target/measured labels, and accessibility
  - Description: Enforce the site rules, check accessibility, and ensure every number is labeled.
  - Acceptance: No third-party requests in a browser network log; no external fonts; every number is target or measured; accessibility passes or has an honest remaining-items list.
  - Verify: Build/config review; browser network log; Lighthouse a11y or manual audit; content review for labels.
  - Dependencies: Task 38
  - Files likely touched: `site/...`, `tasks/index.md`
  - Scope: Medium
  - Status: Complete 2027-01-02. Production HTML has 0 external script/link resources; fonts are system stacks only. Numbers are labeled target or measured; measured rows link to `docs/PERFORMANCE.md`. Manual a11y check covers heading order, visible labels, focus-visible, and decorative canvas `aria-hidden`.

- [x] Task 40: Close the phase with a successful Vercel deploy from `main`, a clean network log, and a named winner
  - Description: Run the exit checks and update the phase status.
  - Acceptance: Vercel deploy from `main` succeeds with `site/` as root; the deployed site has no third-party requests; the winner is named with a date; every number is labeled.
  - Verify: Deploy URL, network log, build check, content review, and index update.
  - Dependencies: Tasks 38-39
  - Files likely touched: `site/...`, `tasks/index.md`, `.github/workflows/ci.yml`
  - Scope: Medium
  - Status: Complete 2027-01-02. Vercel project `navigate` linked to `donyelqt/Navigate`, root `site/`; production deploy from main commit `69da3df`; live at `https://navigate-doniele-arys-antonios-projects.vercel.app/`; `/`, `/editorial`, `/terminal` return 200 with 0 external scripts/styles. Main page named as the primary page.

**Checkpoint:** the deployed site has no third-party requests, every number is labeled, and the winner is recorded with a date.

## Phase 8 — Android spike (P2, gated)

- [x] Task 41: Write exit criteria, then scaffold the UniFFI bridge and Kotlin shell with external storage access
  - Description: Define success/kill criteria before the spike; add the UniFFI bridge, Kotlin shell, and external storage access via scoped storage or the documented permission path.
  - Acceptance: Exit criteria are written before coding; the scaffold builds; storage access follows the chosen OS path; the spike can scan a test folder.
  - Verify: Exit-criteria document; build; scan a test folder; inspect permission/storage behavior.
  - Dependencies: Tasks 12, 19, 24, and 29 (all prior phase close-outs), plus the recorded P1 Android decision in tasks/plan.md
  - Files likely touched: `crates/ffi`, Kotlin app, Android manifest/gradle files
  - Scope: Large
  - Status: Complete 2027-01-02. Exit criteria in `docs/android-spike.md` merged before scaffold coding. `crates/ffi` UniFFI bridge (scan_folder) plus Kotlin Activity/Gradle project builds (`assembleDebug`); Android 16 x86_64 emulator scanned 12 files in `/sdcard/Download/navtest` and showed `scanned 12 files (complete=true)` with MANAGE_EXTERNAL_STORAGE. Native libs built for x86_64 and arm64-v8a. Build notes in `android/README.md`.

- [ ] Task 42: Measure scan rate, battery cost per sweep, and search p95 at 100k files on a mid-range phone
  - Description: Run the spike against the written exit criteria on a mid-range device; record scan rate, battery cost per sweep, and search p95 at 100k files.
  - Acceptance: Measurements are recorded with device, OS, method, and corpus; the result is compared to the pre-written exit criteria; no estimate is presented as measured.
  - Verify: Instrumented runs; battery/energy measurement if available; search perf run; record results.
  - Dependencies: Task 41
  - Files likely touched: `docs/...`, Android benchmark notes, benchmark code
  - Scope: Medium
  - Status: Blocked 2027-01-02. No physical mid-range phone is attached; only an Android 16 x86_64 emulator is available. Emulator results can validate code paths but cannot satisfy the mid-range device or battery criteria in `docs/android-spike.md`.

- [ ] Task 43: Decide ship, narrow, or kill, with the numbers recorded either way
  - Description: Compare the measurements to the exit criteria and make a clear decision.
  - Acceptance: The decision is explicit; the numbers are recorded; the next step is defined; a kill decision is as honest as a ship decision.
  - Verify: Read the decision record against the exit criteria; check that every claim has a measurement or is labeled a guess.
  - Dependencies: Task 42
  - Files likely touched: `docs/...`, `tasks/index.md`
  - Scope: Small
  - Status: Not started.

**Checkpoint:** exit criteria are written before the spike and filled with real measurements, or the spike is killed with the same honesty.