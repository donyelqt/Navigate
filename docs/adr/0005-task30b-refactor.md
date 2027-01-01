# ADR 0005: Task 30b production refactor boundary

Status: proposed for 30b; not implemented by 30a.

Context: 30a is audit-only and freezes current behavior. The audit found high-severity data-loss, stale-index, reconcile, resume, parser, content/pagination, migration, and concurrency issues. Some require API/schema/key changes and reindex/migration plans. This ADR records the decisions/options 30b must resolve before implementation.

## 30a status (implemented 2027-01-01, audit-only)

30a is implemented as an audit-only change: redacted logging, error-path characterization tests, cargo-fuzz targets/seeds/corpus replay, and one contained crash fix (checked i64 arithmetic in size/date filter parsing; regression and seeds committed). It does not implement any decision below and does not change fingerprint/content policy, sync/resume/reconcile/sweep semantics, prune/depth, checkpoint schema, migration/open, queue policy, `Store::connection`, organizer index flow, or extraction. The overflow fix chooses no policy: the resulting silent filter skip is tracked as T13 in issue #148. 30b still must resolve the decisions/options below before implementation.

## Decisions for 30b

1. Content policy: decide whether metadata-only upserts preserve staged text/FTS or explicitly purge. Add a content-preserving update mode or an explicit purge; define per-file status, version, reprocess/retry, and caps if extraction lands. Do not leave current producers ambiguous.
2. Fingerprint key: decide whether to keep the current lowercase/separator-normalized key or introduce a versioned key with a migration/reindex plan. Define display path vs storage key, case-sensitive behavior, UNC/ADS/8.3, non-UTF8/lossy, symlink/junction handling, and root `/`/empty key edge cases. Any key change requires caller/test inventory and reindex parity.
3. Reconcile/queue: define feed-raw vs pending, whether the watcher is fed already-applied changes, Removed existence/recreate semantics, root scoping/nested roots, per-root aggregation/error isolation, queue full/zero/MAX policy (drop/backpressure/spill), retry/busy, and whether reconcile/sweep are production-wired or remain library/test. ADR-0004 startup reconciliation remains a separate decision.
4. Migration/open: decide reject vs accept newer `user_version`, schema validation, backup/quarantine vs destructive repair, WAL/SHM handling, busy_timeout/retry, and startup recovery. No partial migration.
5. IPC/result contract: define result DTO display path vs fingerprint key, name/kind/folder behavior, open/reveal key resolution and canonicalization, pagination/total/limits, and error-only redaction. Case/UNC/non-UTF8 round trips are tests.
6. Organizer refactor: adopt one scan/sync implementation with explicit atomic/resumable modes and prune policy; remove duplicate organizer prune/metadata construction or document a single compatibility shim. Define organizer mutation locking vs core concurrency/search-during-index.
7. Checkpoint schema: minimum fields (root, committed count, prefix fingerprint, completeness/policy, batch size); defer extraction status/version/content flags until extraction exists. Define malformed/zero-batch policy.
8. Queue: choose drop-new/backpressure/spill; if spill, define persistence/failure/recovery. No spill in 30a.
9. `Store::connection`: inventory production/test use; deprecate/route to a curated read API or test-only accessor; keep fuzz/audit oracles on a documented test-only path.
10. Concurrency/locking: define organizer mutation lock, core writer/reader contract, search-during-index snapshot behavior, and busy/retry.
11. Extraction: keep audit/contract/seam only; a follow-up owns implementation with caps, statuses, reprocessing, and content preservation.

## Consequences

30a remains audit-only and must not depend on these decisions. 30b needs an implementation plan, caller/test inventory, migration/reindex parity, and test updates. The ADR should be updated with the chosen options before 30b code starts.