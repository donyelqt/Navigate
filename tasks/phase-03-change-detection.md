# Phase 03 — Change Detection

## Tasks

- [ ] Failing test: watcher event (create) causes an index update without any polling.
- [ ] Implement `notify` watchers per root, 500 ms debounce, single upsert queue.
- [ ] Failing test: simulated missed watcher event is caught by the 15-min sweep within its interval in test time (inject the clock/sweep).
- [ ] Implement periodic fingerprint sweep with injected clock.
- [ ] Failing test: deleted file pruned in one transaction, FTS row gone.
- [ ] Failing test: rename/move handled as delete+insert, not duplicate.
- [ ] Failing test: watcher process failing degrades to sweep-only, logs once, does not error the search path.
- [ ] Startup reconciliation: replay pending events, prune vanished paths, assert idempotent when run twice.
- [ ] Exit check: `cargo test -p navigate-core` green; no watcher failure path leaves the index inconsistent (test with a throwing watcher).

## Exit check

- Mutation test: create/rename/delete/move/ext-change each covered.
- Idempotence test: running reconciliation twice changes nothing.
- Latency claim: event-to-index visible, measured and recorded in PERFORMANCE.md, not asserted.
