# Task 30a — Parser fuzzing, seed corpus, and error-path audit (audit-only)

Status: implemented (audit-only) on 2027-01-01; see Implementation results.

## Scope

Task 30a adds parser fuzzing, a checked-in seed corpus, minimal redacted failure logging, and deterministic audit/characterization tests using the current public APIs. It freezes existing behavior and public APIs. It does not implement the production refactor, change the fingerprint key, change the content policy, add queue persistence, change checkpoint/migration behavior, rewrite the organizer, or implement extraction.

The audit records current failure behavior, adds regression tests that fail if behavior changes unexpectedly, and links findings to a follow-up 30b/ADR. Any crash, hang, OOM, or untracked safety invariant found by fuzzing is fixed in 30a with a regression test. All other findings are characterized and tracked.

## Non-goals / 30b

No changes to `sync_scan`, `sync_scan_resumable`, `apply_change`, `reconcile`, `sweep`, scanner depth/file semantics, prune policy, checkpoint schema, queue policy, fingerprint canonicalization, migration/open behavior, `Store::connection`, organizer index flow, content storage, extraction, or IPC result shapes. See `docs/adr/0005-task30b-refactor.md` for the 30b decisions.

The only additive production surface is a small redacted logging module and its failure-path calls. No new organizer rewrite or alternate production path.

## Fuzz plan

Targets:

- `query_parse` (primary): bytes to UTF-8; invalid UTF-8 is skipped by the harness, not passed to `parse_query`. Oracles: no panic/unwind, deterministic result, token/phrase bounds, no unbounded allocation under `max_len`, no timeout/RSS blow-up. Huge-input allocation is a separate bounded test, not a fuzz target.
- `fingerprint`: UTF-8 path strings. Oracles: no panic, idempotent canonical form, stable output, bounded length. Non-UTF8/lossy cases belong in scenario tests or 30b because the current API takes `&str`.
- `search`: fixed seeded read-only store opened once per target process. Input is a query string; the target parses, builds the match, and calls the current search/paged API. Oracles: no panic, bounded time/RSS, unique result paths, page bounds, no SQL/FTS injection, no duplicates within a page. Semantic filter/typo/pagination gaps are tracked, not asserted as fixed in 30a.

No cargo-fuzz target for `upsert_store`/queue in 30a: those need serialization/reset/isolation primitives that are not current seams. Use proptest/scenarios in the audit instead.

Seeds: high-value parser/query seeds from the audit matrix, including 64/65 chars, 16/17 tokens, empty/unbalanced quotes, quotes/backslashes inside words, NUL/control, Unicode whitespace, multibyte/emoji/variation selectors/RTL overrides, filters-only, bare date, boundary dates, size boundaries, arbitrary type values, combinations, and 512/513-char Tauri-boundary cases in a separate desktop/IPC audit item. Fingerprint seeds: empty, `/`, `//`, `c:/`, `c:\`, UNC leading separators, duplicate separators, trailing slash, case-only, `.`/`..`, NUL/control. Search seeds: filters-only, bare date, invalid calendar, overflow, type case/compound, pagination boundaries, past-end pages, empty limit/offset, typo with/without filters, huge limits.

Oracles and acceptance:

- No untracked crash, OOM, hang, or safety-invariant violation. Known semantic findings are tracked with an issue, regression seed, and triage; they do not make the run "clean" by being hidden.
- One-hour acceptance: three targets run in parallel for 3600 s each, wall-clock one hour. PR CI runs a 60 s smoke per target plus full corpus replay. Nightly/pre-release may run longer or repeat.
- Corpus/regression: checked-in seeds plus minimized findings replayed by `crates/core/tests/fuzz_corpus.rs` with the same tier-1 oracles. Record corpus hash, execution counts, artifacts, and exact commands.
- Overflow: run fuzz/test profiles with overflow checks and debug assertions; add explicit date/size boundary tests. Release-only wrapping is tracked, not the fuzz gate.
- CI/script: pin toolchain, set the fuzz profile, run targets with fixed seeds, upload artifacts, write a reproducible report. No flaky retries to hide failures.
- Honest limits: fuzz is a soak/smoke, not proof; coverage is bounded by seeds/max_len/profile; semantic oracles may be tiered while known gaps exist.

## Audit plan

Use current APIs and the existing public `Store::connection` for test setup/oracle reads only, documented as test-only. Do not add production APIs or change behavior in 30a except logging calls and crash fixes.

Add `crates/core/tests/error_paths.rs` (or a small harness module) with deterministic scenarios for the P0/P1 findings. Each test asserts the current behavior and, where applicable, the redacted log event. Add a checklist at `docs/error-path-audit.md` with columns for ID, priority, finding, 30a action, 30b action, safe/partial policy, and log event. 30a actions are characterize/repro/assert current plus issue link. 30b actions are fix/ADR/reindex.

Minimum P0 audit coverage:

- Metadata-only producers and content loss: characterize current destructive upsert; do not assert a new preservation policy.
- Empty/depth-truncated prune: distinguish genuine empty root (complete, prune may be correct) from truncation/incomplete (no prune); assert current organizer/scan behavior.
- Root scope/prune: `/`, empty key, UNC/case/leading-separator, LIKE case/underscore/percent, case-only siblings, non-UTF8/lossy, symlink root/replacement, unconditional `Removed`, outside-root changes. Characterize current behavior; link 30b.
- Reconcile: duplicate pending/feed, stale `Removed`/recreate, apply error before sweep, watcher panic vs error, queue full/zero, no root scoping, first-error sweep abort.
- Resumable: unchunked `IN`/>32k, suffix stats, checkpoint flags, malformed cursor/zero batch (document current behavior; some is correct), empty prune.
- Parser: bare date dropped, overflow/invalid calendar, type case/compound, empty quote/backslash/phrase, allocation before cap, Tauri 512 after IPC allocation.
- Content/pagination/migration/open/locked/busy: content loading in list/filter-only, `search_paged` materialization, `query_newest` cast/tie, typo filters/empty pages, migration versions/locked/corrupt, no busy_timeout, concurrent search during index.

Logging/redaction:

- Add a small core logging module with a pure event renderer and a stderr JSONL writer. Events carry a fixed operation/event/phase, opaque root/op ids, a hashed path ref (or opt-in relative path only in local debug), a typed error kind/code, counts, and duration. No content, query text, filter values, absolute paths, home/user paths, or raw `Display`/`Debug` of IO/SQLite errors.
- Wire core failure paths and organizer/IPC failure mapping to the logger with no behavior changes. Define the sink as stderr/local-only in 30a; file/retention/support bundles are 30b.
- Leak tests: fixtures with unique content/query/home/absolute-path markers; render/capture every failure event and assert none appear; assert schema/required fields; logger failure does not fail the operation; no network/telemetry dependency.
- Existing generic UI strings remain; the log is diagnostic, not a user-facing path leak.

## Verification

- `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, app typecheck/lint/test/build.
- Fuzz smoke 60 s/target, corpus replay, audit/leak tests, overflow-flagged tests.
- One-hour parallel acceptance run with artifacts and report; fix any crash with a regression test and rerun; track semantic findings.
- PR checks green; record the fuzz/audit command, environment, corpus hash, results, and triage in the PR/docs.
- Do not claim a clean run while known semantic findings are untracked. Report per-target windows, pass/fail, and known findings.

## Implementation results (2027-01-01)

Audit-only diff. Behavior is frozen except two additive/contained changes:
(a) checked arithmetic in size/date filter parsing, fixing a fuzz-found i64
overflow panic, and (b) additive redacted failure logging. No fingerprint
key/content policy, sync/resumable/reconcile/sweep implementation, prune/depth
semantics, checkpoint schema, migration/open behavior, queue policy,
`Store::connection`, organizer index flow, or extraction changes.

### Added

- `crates/core/src/logging.rs` + `pub mod logging`: pure JSONL renderer and a
  stderr sink; per-process salted 64-bit path refs/op ids, typed `ErrorKind`,
  counts, duration; no content/query/filter values/absolute/home paths/raw
  `Display`. Sink failures are swallowed. Wired into scan/sync/resumable,
  store open/upsert/remove (including `store.content_guard` on a metadata-only
  purge), search build/query failures, organizer index/search/open/reveal, and
  IPC commands. Existing generic UI strings are unchanged.
- `crates/core/tests/logging_leak.rs`: marker leak/schema/required-field/
  logger-failure tests with unique content/query/home/absolute-path markers.
- `crates/core/tests/error_paths.rs`: 34 characterization/contract tests
  mapping F01-F09 (see `docs/error-path-audit.md`).
- `crates/core/tests/support/fuzz_oracles.rs`,
  `fuzz/fuzz_targets/{query_parse,fingerprint,search}.rs`, seeds under
  `fuzz/corpus/<target>/`, `crates/core/tests/fuzz_corpus.rs` replay, and
  `fuzz/run_acceptance.{ps1,sh}` + `fuzz/generate_seeds.mjs`.
- Crash fix: `parse_size_spec`/`parse_date_spec` use checked arithmetic.
  Corpus replay found a debug overflow panic with `size:>9223372036854775807gb`
  and `date:>9999-12-31`; `f06_overflow_filters_are_skipped_without_panic`
  and those seeds are the regression. Normal filters are unchanged (filters
  tests green). The resulting silent skip is tracked as T13, not asserted as
  correct.

### Tracked semantic findings

Tracking issue #148 (T01-T13), with seeds and triage. The main ones: NUL/FTS5
rejection (T01), typo fallback ignoring filters (T02), typo/zero-limit
pagination (T03), `query_newest(usize::MAX)` unbounded (T04), content loaded
in lists/pages (T05), 33k `IN`/suffix stats/checkpoint schema (T06), root
`/` and empty-key pruning/depth truncation (T07), newer-schema acceptance
(T08), busy/no-retry and sweep/root scoping (T09), organizer folder/list/512
boundary (T10), non-UTF8/symlink/max_files/content purge (T11), audit-only
extraction/`Store::connection`/unwrap/cancellation gaps (T12), and the
overflow filter-skip after the crash fix (T13). None is asserted as correct.

### Verification (local Windows/MSVC, rustc 1.101.0, cargo-fuzz 0.13.2, nightly 1.103.0-nightly)

- `cargo fmt --all -- --check`: pass.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: pass.
- `cargo test --workspace`: pass. New: error_paths 34, logging_leak 6,
  fuzz_corpus 3, desktop error_paths 4, desktop log_ipc 1. Existing tests
  green, including date filters after the overflow fix.
- `cargo test --workspace --release --locked`: pass.
- Frontend app checks: `pnpm --filter navigate-app typecheck`, `lint`, and
  `test` pass (32 tests).
- Corpus replay: 114 files (query 41, fingerprint 19, search 54),
  FNV-1a 64 manifest `650805b4c791ddf2`; 4 MiB token rejected as
  `TokenTooLong` in bounded time.
- Smoke: 60s per target, three parallel, exit 0 (query_parse ~52.0M runs in
  61s pre-silence; post-silence logs are bounded). One-hour parallel result:
  3600 s/target, wall 3602 s, all exits 0, zero crash/OOM/timeout artifacts:
  query_parse 3,147,723,131 runs, fingerprint 4,171,766,669, search 5,613,698.
  No new findings; T01-T13 remain tracked (#148). See `fuzz/acceptance-1h.md`.
- Toolchain limit: cargo-fuzz/ASan cannot link on this Windows/MSVC host
  (`STATUS_DLL_NOT_FOUND`, `LNK2001 __start___sancov_cntrs`). Local acceptance
  uses the same target sources and libFuzzer built with `/include:main`
  (no coverage instrumentation); CI Linux uses cargo-fuzz + ASan via
  `fuzz/run_acceptance.sh`. The one-hour window is therefore not
  coverage-guided locally; this is reported, not hidden.

## Risks/open questions

Extraction remains absent and is audited as a gap; a follow-up owns the contract/implementation. Fingerprint key/content policy/reconcile semantics/migration/IPC path are 30b/ADR decisions. 30a acceptance must not depend on unresolved 30b choices. Test fragility (mtime/symlinks/case-insensitive FS) and Windows/Unix coverage gaps are documented, not silently skipped.