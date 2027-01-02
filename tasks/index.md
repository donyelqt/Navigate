# Tasks

The spec is the behavior contract. The plan is the sequence. The todo is the work. The capability map is the module boundary. A phase exits only when its exit check passes and its todo rows are done.

## Documents

- [Implementation spec](../specs/SPEC.md)
- [Implementation plan](plan.md)
- [Task list](todo.md)
- [Capability map](capability-map.md)

## Current state

- Phase 00: verified 2026-12-30. CI is green on main, the site builds, and Rust and app checks pass locally.
- Phase 01: verified 2026-12-31. Scanner traversal, options, exclusions, and the file limit are merged (PR #15). The SQLite schema and idempotent upsert/remove merged in PRs #12 and #13, with the schema in `crates/core/migrations/0001_init.sql` (PR #29). Metadata-only sync and root-scoped removal are merged (PR #16), with integration tests in PR #24. Checkpoint storage merged in PR #18; batched resume merged in PR #31. The 100k smoke merged in PR #33. Scanner and sync tests live in `crates/core/tests/scan_store.rs`. Core modules now live in per-module src directories (PR #30).
- Phase 02: verified 2027-01-01. Search split (PRs #42, #43, #44), ranking and scoring (PRs #46, #47, #48, #49), filters (PRs #51, #53, #54, #55, #56, #57), typo fallback (PRs #58, #59, #60, #61, #62, #63), pagination with has_more (PRs #64, #65, #67, #68, #69, #70, #71, #72), and phase exit (PR #73).
- Phase 03: verified 2027-01-01. Change detection merged (PRs #74–#92); phase exit and coverage report merged (PR #93).
- Phase 04: verified 2027-01-01. Tauri 2 shell merged (PRs #95–#111); phase exit doc merged (PR #112). React palette, virtualized results, filters, settings, and index progress merged (PRs #114–#120). Echo command smoke invocation merged (PRs #126–#128). Service interface and contract test merged (PRs #131–#137). Task 28 real-machine run recorded. Task 29 close: full core/app tests/build green, HTTP audit clean, phase exit recorded.
- Phase 05: verified 2027-01-02. Task 30a merged (PR #149, `b56775c`): audit-only cargo-fuzz targets with checked-in seeds and corpus replay, redacted JSONL logging and leak tests, error-path characterization tests, and one contained overflow crash fix. One-hour acceptance: 3600 s per target, zero crash/OOM/timeout artifacts; a fixed-tree rerun after the 30b fixes recorded 3.77B/4.55B/10.36M executions with zero artifacts (fuzz/acceptance-1h.md). T01-T13 tracked in issue #148 and owned by 30b. Task 30b unit 1 merged (PR #150, `597cc6b`): test matrix and call-site inventory, docs only, no code changes. Unit 2 content-preserving upsert merged PRs #152 (`21fd5ed`), #153 (`4c77386`), and #154 (`12d8abd`). Unit 3 root/prune scope and complete-scan gates merged PRs #158 (`a25d83c`), #159 (`75f7ba5`), and #161 (`c90307a`). Unit 4 change guards and queue logging merged PR #160 (`54e96b6`), and transactional organizer indexing merged PRs #162 (`c91f644`) and #163 (`ebcf00d`). Unit 5 migration and open merged PRs #166 (`3eb15b3`) and #168 (`55467d6`); version 0 is quarantined without restore. Unit 7 checkpoint schema and 33k resume merged PR #173 (`7f6ada3`); unit 8 curated store API merged PRs #170, #171, and #174. T01/T13 parser fixes merged PR #183 (`caba4ab`); T03/T04 store limits merged PR #184 (`a092159`); T02 typo filters merged PR #185; T03 search zero-limit and typo pagination merged PR #186. Prep removals are #179-#182; regressions re-enabled by #187, #188, and #196; the stale T04 characterization was removed by #189. Reconcile production wiring and the IPC result contract remain open calls; unit 6 IPC needs product confirmation. T05 content loaded in lists/pages, T10 organizer/IPC pagination and kind mapping, and parts of T11/T12 are deferred or blocked by D3/D5; see `docs/decisions/30b.md`. Phase 05 verified 2027-01-02: fixed-tree one-hour fuzz clean, Task 31 startup/progress/idle CPU recorded, Task 32 measured percentiles, Task 33 measured landing labels, Task 34 closed. Open product calls D3 production wiring and D5 IPC contract remain tracked in `docs/decisions/30b.md`.
- Phase 06: verified 2027-01-02. Unsigned NSIS release workflow fixed (PRs #209-#212); v0.1.0 and v0.1.1 published with SHA256SUMS; clean windows-latest checksum/install/uninstall/upgrade passed (runs 53301925291 and 53304686003); install, upgrade, and uninstall behavior recorded in `docs/release-verification.md`; Tasks 36 and 37 complete.
- Phase 07: verified 2027-01-02. Vercel project `navigate` linked to `donyelqt/Navigate` with root `site/`; production deploy from main `69da3df` live at https://navigate-doniele-arys-antonios-projects.vercel.app/. One site with three pages: `/` main Reference (Blood Lang taste, WebGL index field), `/editorial` story page, `/terminal` live search demo. All routes return 200 with 0 external script/style resources; measured numbers are labeled and link to `docs/PERFORMANCE.md`.
- Phase 08: in progress 2027-01-02. Task 41 complete: exit criteria in `docs/android-spike.md`; `crates/ffi` UniFFI bridge; Kotlin Gradle shell; emulator scanned 12 test files through the Rust core. Task 42 blocked: no physical mid-range phone is attached for device scan rate, battery, and search measurements.

## Rules

- A task is done only with its acceptance criteria and verification evidence, not by feel.
- A phase exits only when its exit check passes in CI or on the recorded machine.
- No number is measured until it has hardware, method, corpus, and a date.
- Docs stay Navigate-only. No references to other projects in product docs.
- One logical change per branch, PR, and merge. A fresh verifier runs before merge; green CI alone is not enough.
- The main agent merges. Branches are retained after merge.

## Phase status

| Phase | Status | Exit check |
|---|---|---|
| 00 scaffold and CI | Verified | CI green on a PR; app and site builds green; fresh-clone format check clean |
| 01 scanner and store | Verified | Cold and resumed scans match; re-scan is a no-op; limits enforced; 100k smoke recorded |
| 02 search engine | Verified | Determinism, hostile inputs, pagination, and two CI perf runs green |
| 03 change detection | Verified | Watcher, sweep, delete/prune, rename/move, extension change, and watcher failure tests green |
| 04 desktop shell | Verified | Tauri shell, validated echo command, self-only CSP, minimal capabilities, echo command smoke invocation, React palette, virtualized results, filters, settings, and index progress, service interface and contract test green, real-machine index/search/open/reveal run recorded (2027-01-01), full core/app test/build green, HTTP audit clean, phase exit recorded (2027-01-01) |
| 05 hardening and measurement | Verified | Units 2-5 and 7-8 merged (#152-#175); T01/T02/T03/T04/T13 fixes merged (#183-#186); T04 stale test removed (#189); one-hour fixed-tree fuzz clean; Task 31 startup, progress, and idle CPU recorded (#197); Task 32 measured-only PERFORMANCE.md recorded (#200); Task 33 measured labels landed (#203, #204); Task 34 phase close recorded 2027-01-02 |
| 06 packaging and release | Verified | Unsigned NSIS installer, checksums, and release workflow done (Task 35: v0.1.0 and v0.1.1 published); clean windows-latest checksum/install/uninstall/upgrade passed (runs 53301925291 and 53304686003); uninstall data retention documented (Tasks 36-37) |
| 07 landing page | Verified | Vercel deploy from main live; zero third-party requests; `/` main Reference with WebGL hero plus `/editorial` story and `/terminal` demo pages |
| 08 Android spike | In progress | Task 41 scaffold complete (UniFFI bridge + Kotlin shell, emulator 12-file scan); Task 42 blocked: no physical mid-range phone attached |

## Phase 04 close

Date: 2027-01-01.

- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings`: clean.
- `cargo test --workspace --locked`: 137 passed, 0 failed, 2 ignored.
- `cargo test --test perf --locked -- --ignored`: 1 passed.
- `cargo clean -p navigate-desktop` then `cargo build -p navigate-desktop --offline`: green, 33.9s, no warnings; stopped the running desktop app first to avoid a locked linker output.
- App: typecheck/lint clean, 32/32 tests, build green.
- HTTP audit: exact crate/symbol tokens `reqwest`, `hyper::`, `ureq`, `isahc`, `libcurl`, `curl_easy`, `surf::` are absent from the desktop build graph and binary; `cargo tree -i` shows no reverse dependencies. `Cargo.lock` retains lock-only `reqwest`/`hyper` entries not reachable from the desktop build graph.
- Real-machine flow: 1,503 files indexed in 864 ms; open/reveal verified; reindex 1502 files / 1 removed; no console/page errors. See `docs/PERFORMANCE.md`.
- PR #146 checks: green. `ci` workflow: green at `cce51f1` (3/3 jobs).

## Phase 03 mutation coverage

- Created: `crates/core/tests/watch.rs` (`create_event_updates_index_without_polling`, `duplicate_create_events_produce_one_row`), `crates/core/tests/sweep.rs` (`sweep_catches_a_missed_event`).
- Changed: `crates/core/tests/watch.rs` (`debounce_keeps_last_change_per_path`).
- Removed: `crates/core/tests/change.rs` (`removed_change_deletes_files_texts_and_fts_rows`), `crates/core/tests/watch.rs` (`removed_event_deletes_row`).
- Rename: `crates/core/tests/change.rs` (`rename_is_remove_old_plus_create_new_with_no_old_row`, `replaying_rename_changes_changes_nothing`).
- Move: `crates/core/tests/change.rs` (`move_does_not_duplicate_rows`).
- Extension change: `crates/core/tests/change.rs` (`extension_change_is_remove_old_plus_create_new`).
- Watcher failure: `crates/core/tests/reconcile.rs` (`throwing_watcher_degrades_to_sweep_only`).
- Idempotence: `crates/core/tests/reconcile.rs` (`double_reconciliation_changes_nothing`), `crates/core/tests/change.rs` (`replaying_rename_changes_changes_nothing`).