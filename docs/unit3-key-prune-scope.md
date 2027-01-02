# Task 30b unit 3: key scope, prune safety, and complete scans

Status: implemented. Core root validation, the `/` prefix fix, `scan_root`/`ScanOutcome`, and `sync_scan_complete` complete-only pruning landed in PR #158 (`a25d83c`). Organizer adoption of `scan_root`, organizer root validation, and incomplete-scan abort landed in PR #159 (`75f7ba5`). Zero-depth scans marked incomplete landed in PR #161 (`c90307a`). Organizer single-transaction indexing landed in PRs #162 (`c91f644`) and #163 (`ebcf00d`). This unit keeps the current fingerprint key and does not reindex; the resumable prune policy is deferred to follow-up.

## Findings

- T07: root `/` misses every row because the prune prefix becomes `//`. An empty root key deletes absolute paths because the prefix becomes `/`. Depth truncation and max_files aborts still prune, so a partial scan can remove rows for files it never saw.
- T09: the organizer upserts chunks and then removes missing entries. A mid-loop failure leaves a partial index and still reports a completed-looking error path. Reconcile/sweep first-error abort and pending outside roots are unit 4.
- T11: symlinked directories are skipped and a symlinked root is rejected. That is a policy decision, not a prune bug; it stays unless the operator chooses otherwise.
- The production organizer has a duplicate `remove_missing` in `organizer.rs` that repeats the same prefix logic.

## Design

Keep the current key. Fix the root prefix and make pruning conditional on a complete scan.

1. Root validation and prefix. In `scan/mod.rs` and `organizer.rs`, reject an empty root key. For root `/`, use prefix `/` instead of `//`. For every other root, use the escaped `root_key/` prefix. The removal query stays scoped to the exact root and its children, never ancestors or siblings.

2. Complete scan outcome. Add `ScanOutcome` with `entries`, `complete`, and a truncation reason. Add `scan_root(&ScanOptions) -> io::Result<ScanOutcome>`. Keep `scan_options` for existing callers and tests, but document that it cannot signal truncation. The organizer must use `scan_root`.

3. Complete-only pruning. Add `sync_scan_complete(store, root, entries, complete)`. When `complete` is true, remove rows under the root that the entries do not contain. When false, upserts the seen entries and removes nothing. Keep `sync_scan` as a complete-only wrapper for existing callers, with the root prefix fix. Add the same completeness parameter to the resumable path or a new `sync_scan_resumable_complete`; unit 3 covers the cold path and leaves the resumable policy to the follow-up unless the operator wants it here.

4. Organizer behavior. In `index_folder_inner`, call `scan_root`. If the scan is incomplete, return an error before any writes and leave the previous index intact. If complete, upsert chunks and prune by root key. If a chunk upsert fails, roll back the whole index transaction or leave a documented partial state. The current per-chunk commits are not atomic; unit 3 should make the organizer index one transaction when the scan is complete, or a documented resumable transaction if that is too large for this unit.

5. Removed/apply ordering. Defer feed, queue, and sweep aggregation to unit 4. Unit 3 fixes the core scan prune and organizer atomicity only.

## API sketch

```text
struct ScanOutcome {
    entries: Vec<FileEntry>,
    complete: bool,
    truncation: Option<ScanTruncation>,
}

enum ScanTruncation {
    MaxDepthReached,
    MaxFilesReached,
    IoError,
}

fn scan_root(options: &ScanOptions) -> io::Result<ScanOutcome>;
fn sync_scan_complete(
    store: &Store,
    root: &Path,
    entries: &[FileEntry],
    complete: bool,
) -> rusqlite::Result<SyncStats>;
fn sync_scan(store: &Store, root: &Path, entries: &[FileEntry]) -> rusqlite::Result<SyncStats>;
```

`sync_scan` remains a complete-only wrapper. The organizer uses `scan_root` and `sync_scan_complete` with the observed flag.

## Tests

- Root `/` prunes only paths under `/`, not absolute paths outside the intended root, and does not miss children.
- Empty root key is rejected before any write.
- A complete empty root prunes that root and is allowed.
- A depth-truncated scan does not prune and leaves the old rows.
- A max_files-aborted scan does not prune and leaves the old rows.
- A sibling root with a percent or underscore in its name is not pruned by the prefix.
- The organizer with an incomplete scan leaves the previous index intact and returns an error.
- The organizer with a complete scan prunes deleted files.
- Existing `sync_scan` pruning tests still pass.

## Non-goals

No fingerprint key change, no reindex, no reconcile/queue/feed changes, no migration/open changes, no content-policy changes, no extraction. Symlink and non-UTF8 policies stay as current behavior unless the operator chooses a separate unit.

## Risks

The main risk is treating a partial scan as complete. The completeness flag must come from the walk, not from the entry count. A genuine empty root is complete and prunes; a truncated root is incomplete and does not. The organizer must check the flag before writing. If the walk cannot report why it stopped, the scan is incomplete by default.