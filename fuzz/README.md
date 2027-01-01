# Task 30a fuzzing and corpus

Cargo-fuzz targets for the current pure seams:

- `query_parse` (primary): bytes -> UTF-8 (invalid UTF-8 is skipped by the
  harness, not passed to `parse_query`). Oracles: no panic/unwind,
  deterministic parse, part/token bounds, no unbounded allocation under the
  parser caps. Huge-input allocation is a separate bounded test
  (`fuzz_corpus.rs::huge_input_is_rejected_by_the_token_cap`), not a target.
- `fingerprint`: UTF-8 path strings. Oracles: no panic, forward-slash
  normalization, no key growth, no duplicate separators, idempotent canonical
  form. Non-UTF8/lossy cases belong to scenario tests (the API takes `&str`).
- `search`: a fixed seeded read-only store is opened once per process and never
  mutated by the oracle. Input is a query string; the target parses, searches,
  and calls `search_paged` at fixed pages. Oracles: no panic, unique paths
  within a result set, bounded work. Semantic filter/typo/pagination gaps are
  tracked findings, not asserted as correct. Any `rusqlite` error is a valid
  outcome for tier 1 (panics/hangs/OOM still abort); the NUL/FTS5 rejection is
  tracked as T01.

## Layout

- `fuzz_targets/` - one cargo-fuzz target per seam; all share
  `../crates/core/tests/support/fuzz_oracles.rs`.
- `corpus/<target>/` - checked-in seeds (query matrix, fingerprint edge
  cases, search filters/typo/pagination, invalid UTF-8 skip).
- `corpus/<target>/findings/` - minimized findings, if any, replayed by the
  corpus test. Raw crash artifacts are local-only under `artifacts/`.
- `run_acceptance.ps1` - Windows runner: builds the same target binaries and
  runs three targets in parallel with a copied corpus.
- `run_acceptance.sh` - Linux/CI runner: cargo-fuzz + ASan, three targets in
  parallel with a copied corpus.
- `generate_seeds.mjs` - regenerates the seeds (run from `fuzz/`).

## Commands

From the repository root:

```bash
# replay every seed/finding with the tier-1 oracles
cargo test -p navigate-core --test fuzz_corpus -- --nocapture

# 60s smoke per target (Linux/CI, cargo-fuzz + ASan, three in parallel)
bash fuzz/run_acceptance.sh 60

# one-hour parallel acceptance (three targets, 3600s each)
bash fuzz/run_acceptance.sh 3600
```

Windows (this host): `cargo-fuzz`/ASan cannot link the sancov runtime here
(`STATUS_DLL_NOT_FOUND` / `LNK2001: __start___sancov_cntrs`), so the local
runner builds the same target sources with libFuzzer directly:

```powershell
powershell -ExecutionPolicy Bypass -File fuzz/run_acceptance.ps1 -Seconds 3600
```

That runner uses `-C link-arg=/include:main` and no coverage instrumentation;
the target sources and oracles are identical. CI on Linux uses cargo-fuzz with
ASan. This is an honest tooling limit, not a claim that the local window is
coverage-guided.

Record the corpus manifest:

```bash
cargo test -p navigate-core --test fuzz_corpus -- --nocapture
# corpus files=114 fnv64=...
```

Regenerate seeds after editing `generate_seeds.mjs` (run from `fuzz/`); do not
edit seeds by hand unless adding a new matrix case. Findings that are crashes
or safety invariants get a regression test and a minimized seed under
`corpus/<target>/findings/`; semantic findings get a seed plus triage in
`docs/error-path-audit.md` and tracking issue #148.

## Recorded one-hour acceptance (2027-01-01)

Three targets, 3600 s each, wall 3602 s, all exit 0, zero crash/OOM/timeout
artifacts: query_parse 3,147,723,131 runs; fingerprint 4,171,766,669; search
5,613,698. No new findings; T01-T13 remain tracked in #148. The Windows runner
uses direct libFuzzer (no coverage instrumentation); Linux CI uses cargo-fuzz +
ASan. Full record: `acceptance-1h.md`.

## Toolchain / limits

- Toolchain pinned by the CI/acceptance environment: stable 1.101.0 for tests,
  nightly 1.103.0-nightly for `cargo-fuzz` (`-Zsanitizer`), cargo-fuzz 0.13.2.
- Fuzz is a soak/smoke, not proof; coverage is bounded by seeds/max_len/profile.
- The local Windows runner has no coverage instrumentation (see above); the
  Linux CI runner uses ASan + coverage through cargo-fuzz.
- No fuzz target for upsert/queue in 30a (not current pure seams); use
  proptest/scenarios in the audit instead.