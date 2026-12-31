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
