# Navigate — Performance

Status: recorded. Task 18 perf gate.

## Gate

Command: `cargo test --test perf --locked -- --ignored --nocapture`

Test: `perf_gate_100k_rows_p95_under_300ms` in `crates/core/tests/perf.rs`.

The test builds a 100k-row corpus (one `files` row per index, inserted with a single recursive CTE statement), then runs 20 paged queries (`Store::query_paged` with limit 100, offset 0) and asserts the p95 of those runs is below 300 ms. The test is `#[ignore]`; CI runs it via the perf gate step in `.github/workflows/ci.yml`.

## Measured (local Windows dev machine)

- Rows in corpus: 100,000.
- Bulk insert (recursive CTE): ~367 ms.
- Paged query (limit 100, offset 0) over the `type:txt` filter: ~25-37 ms per run; p95: 33 ms.
- Gate threshold: 300 ms. Measured p95 33 ms < 300 ms.

## CI

`.github/workflows/ci.yml` runs the perf gate step twice (`cargo test --test perf --locked -- --ignored`).

## Real-machine flow (Task 28)

Status: PASS, recorded 2027-01-01.

### Machine and build

- Date: 2027-01-01 (run 19:05:39-19:05:51 +08; flow timestamps 11:05:39-11:05:51Z).
- CPU: 12th Gen Intel Core i5-12500H, 12 cores / 16 logical processors.
- OS: Windows 11 Home Single Language, version 10.0.26300 (build 26300).
- RAM: 24,280 MB.
- Tooling: Node v23.11.0, pnpm 9.5.0-beta.1.
- Build: main `0d59d68` (PR #143 squash merge); `target/debug/navigate-desktop.exe`; `app/dist` rebuilt; app data directory clean before the run.

### Method

Launched the built desktop with WebView2 remote debugging on `127.0.0.1:9222`, then drove the real Tauri webview with Playwright `connectOverCDP` (`playwright-core`). Indexed a disposable real folder containing 1,503 files, including paths and filenames with spaces. Opened/revealed files and checked OS windows directly: Notepad `MainWindowTitle`, and Explorer selection through `Shell.Application` COM `Document.SelectedItems()`. Desktop screenshots used `capture.ps1`.

Fixture: `C:\Users\Donielr Arys Antonio\AppData\Local\Temp\navigate-flow-demo` with 1,500 files in `bulk/` (`file-0000.txt` through `file-1499.txt`), plus `Quarterly Report.txt`, `notes.md`, and `nested/roadmap.txt`. The flow deletes `notes.md` during the stale-file step; it was restored manually after the run.

### Measured result

| Step | Observed |
|---|---|
| Missing root `Z:\navigate-missing-folder` | Error `folder does not exist`; progress `0/0 files` |
| Index fixture | `Indexed 1503 files (0 removed)`; progress `1503/1503 files`; 864 ms; samples `0/0`, `scanning folder`, `indexing 1152/1503`, `1503/1503`; no error |
| Search `quarterly` | One result: `Quarterly Report.txt` at the expected path |
| Open result | `Opened Quarterly Report.txt`; Notepad PID 26240, title `Quarterly Report.txt - Notepad` |
| Search `nested` | One result: `roadmap.txt` at `nested/roadmap.txt` |
| Reveal result | `Revealed Quarterly Report.txt`; Explorer window `navigate-flow-demo` selected the target; `selectionConfirmed: true`; foreground activated |
| Delete `notes.md`, open it | Error `file is no longer available`; `notes.md` still listed before reindex |
| Reindex after delete | `Indexed 1502 files (1 removed)`; progress `1502/1502 files`; remaining `notes` results: none |
| Console / page errors | None (`console: []`, `pageErrors: []`) |

The result list showed its first six rows (a fixed slice) after indexing; searches were asserted by result name and full path, not by scrolling the whole list. Indexed a real folder, not a whole drive; Task 28 accepts a folder or drive. The 864 ms index time is for 1,503 tiny fixture files and is a flow observation, not a throughput benchmark; the Task 18 perf gate remains separate.

### Evidence

- Flow result: `C:\Users\Donielr Arys Antonio\AppData\Local\Temp\navigate-run\flow-result.json`.
- Screenshots: `01-app-loaded.png` through `10-reindex-removed.png` in the same directory. Webview captures are 1000x750; desktop captures `06` and `07` are 1536x864.
- Result: PASS.
