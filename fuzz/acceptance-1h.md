# Task 30a one-hour fuzz acceptance (2027-01-01)

## 30b fixed-tree rerun (2027-01-02)

After units 2-8 and the T01/T02/T03/T04/T13 source fixes merged (#183-#185), the
same three targets ran for 3600 s each against `tmp/all-split` (all fixes, full
workspace tests and clippy green). Result: all three exited 0, wall clock 3602 s,
zero crash/OOM/timeout artifacts.

| Target | Exit | Runs | Target time | Crash/OOM/timeout artifacts |
|---|---|---|---|---|
| query_parse | 0 | 3,768,331,796 | 3601 s | 0 |
| fingerprint | 0 | 4,553,014,894 | 3601 s | 0 |
| search | 0 | 10,360,208 | 3601 s | 0 |

No new semantic finding was produced; T05, T10, and parts of T11/T12 remain
deferred or blocked by D3/D5 as recorded in `docs/decisions/30b.md`. The runner
summary is `fuzz/artifacts/summary.txt`.

## 30a original run (2027-01-01)

Command:

```powershell
powershell -ExecutionPolicy Bypass -File fuzz/run_acceptance.ps1 -Seconds 3600
```

Runner: three cargo-fuzz target sources (`query_parse`, `fingerprint`, `search`)
built in release and run in parallel with libFuzzer, each with a copied checked-in
corpus (41/19/54 seeds), `-max_total_time=3600 -timeout=30 -rss_limit_mb=2048`,
and an artifact prefix under `fuzz/artifacts/<target>/`.

Result (all three exited 0; wall clock 3602 s for a 3600 s per-target window):

| Target | Exit | Runs | Target time | Crash/OOM/timeout artifacts |
|---|---|---|---|---|
| query_parse | 0 | 3,147,723,131 | 3601 s | 0 |
| fingerprint | 0 | 4,171,766,669 | 3601 s | 0 |
| search | 0 | 5,613,698 | 3601 s | 0 |

No untracked crash, hang, OOM, or safety-invariant violation was found in this
window, and no new semantic finding was produced. Known semantic findings T01-T13
remain tracked in issue #148 and are not asserted as correct.

Notes:

- The search target's lower exec count is expected: it uses a fixed seeded store,
  a mutex, and two paged calls per input.
- This host is Windows/MSVC. cargo-fuzz/ASan cannot link the sancov runtime here
  (`STATUS_DLL_NOT_FOUND` / `LNK2001 __start___sancov_cntrs`), so the runner uses
  the same target sources with libFuzzer built via `-C link-arg=/include:main`
  (no coverage instrumentation). CI Linux uses cargo-fuzz + ASan via
  `fuzz/run_acceptance.sh`.
- The 1h summary initially reported `execs=unknown` because its log regex still
  expected "seconds"; counts above were parsed from the logs' `Done ... runs`
  lines. The runner regex and its aggregate exit check were fixed afterward and
  validated with a 30 s smoke (exit 0, execs parsed). The 1h per-target exits
  were 0 in the summary.