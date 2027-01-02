# Navigate — Performance

Status: recorded. Tasks 18, 28, 31, and 32.

## Gate

Command: `cargo test --test perf --locked -- --ignored --nocapture`

Test: `perf_gate_100k_rows_p95_under_300ms` in `crates/core/tests/perf.rs`.

The test builds a 100k-row corpus (one `files` row per index, inserted with a single recursive CTE statement), then runs 20 paged queries (`Store::query_paged` with limit 100, offset 0) and asserts the p95 of those runs is below 300 ms. The test is `#[ignore]`; CI runs it via the perf gate step in `.github/workflows/ci.yml`.

## Measured percentiles (Task 32, 2027-01-02)

- Date: 2027-01-02.
- Machine: 12th Gen Intel Core i5-12500H, 12 cores / 16 logical processors; Windows 11 Home Single Language 10.0.26300; 24,280 MB RAM; Node v23.11.0; pnpm 9.5.0-beta.1.
- Corpus: 100,000 `files` rows with `ext = 'txt'` and `status = 'indexed'`, inserted with the perf test's recursive CTE.
- Method: `cargo test --test perf --locked -- --ignored --nocapture` setup (debug test profile) with a temporary local harness that ran 100 paged queries (`Store::query_paged`, query `type:txt`, limit 100, offset 0), sorted the durations, and used nearest-rank percentiles. Process working set came from `Get-Process WorkingSet64`. The committed gate still runs 20 queries and asserts p95 < 300 ms.
- Bulk insert: 735 ms.
- Paged query: p50 43 ms; p95 53 ms; p99 58 ms.
- Perf test process working set: 9,662,464 bytes (9.2 MiB).
- Gate threshold: 300 ms. Measured p95 53 ms < 300 ms.

App idle memory from Task 31: desktop plus 6 WebView2 processes held 455,913,472 bytes (434.8 MiB) working set after the 5-minute idle window; page errors were 0.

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

## Task 31: startup, first-index progress, and idle CPU (2027-01-02)

Status: PASS, recorded 2027-01-02.

### Machine and build

- Date: 2027-01-02 (run 18:57-19:03 +08).
- CPU: 12th Gen Intel Core i5-12500H, 12 cores / 16 logical processors.
- OS: Windows 11 Home Single Language, version 10.0.26300 (build 26300).
- RAM: 24,280 MB.
- Tooling: Node v23.11.0, pnpm 9.5.0-beta.1.
- Build: main `fbf94fa`; `target/debug/navigate-desktop.exe` rebuilt after `pnpm -C app build`; fresh app data directory for first-index.

### Method

Launched the built desktop with WebView2 remote debugging on `127.0.0.1:9222` and drove the webview with Playwright `connectOverCDP`. Startup was measured from process spawn to H1 visible and palette open, three runs. First-index used the same 1,503-file disposable folder from Task 28 with an empty `index.db`; a `MutationObserver` sampled every progress-label change. Idle CPU was the sum of `TotalProcessorTime` for the desktop process and its WebView2 child processes over a 5-minute window after indexing finished, with no interaction.

### Measured result

| Measurement | Observed |
|---|---|
| Startup, cold run 1 | CDP 750 ms; H1 1,580 ms; palette 1,657 ms |
| Startup, run 2 | CDP 262 ms; H1 458 ms; palette 504 ms |
| Startup, run 3 | CDP 227 ms; H1 425 ms; palette 470 ms |
| First index, 1,503 files | 431 ms; "Indexed 1503 files (0 removed)" |
| Progress labels | `Index progress: 0/0 files`; `scanning folder`; `indexing 640/1503 files`; `indexing 1152/1503 files`; `1503/1503 files` |
| Idle window | 303,528 ms (5.06 min) |
| Idle CPU, desktop process | 0.047 s (0.015% of one core) |
| Idle CPU, desktop + 6 WebView2 processes | 2.67 s total (0.88% of one core; 0.055% of 16 logical CPUs) |
| Page errors | 0 |

Progress was honest: the label stayed at `scanning folder` until indexing began, advanced monotonically through 640 and 1,152 of 1,503, and reached `1503/1503 files` only when the index finished; the final status matched the count. The 150 ms progress poll runs only while an index is active and is cleared on completion. The app process used 0.047 s of CPU in five idle minutes, so there is no spin loop. WebView2 children accounted for the remaining idle CPU; that is the webview baseline, not app work.

### Evidence

- Measurement script and raw result: `C:\Users\Donielr Arys Antonio\AppData\Local\Temp\opencode\task31\result.json`.
- Screenshot: `task31-indexed.png` in the same folder.
