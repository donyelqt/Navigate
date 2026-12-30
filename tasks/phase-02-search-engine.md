# Phase 02 — Search Engine

Test-first, and the perf gate runs in CI from the start, not after.

## Tasks

- [ ] Failing test: deterministic ordering. Same query twice, identical result vector.
- [ ] Implement query parser: quoted phrases, `type:`, `size:`, `date:`, quoted/unquoted, bounded token count.
- [ ] Failing test: hostile inputs never crash or leak — quotes, OR/AND operators, `\`, unicode, 256 chars, 12 tokens.
- [ ] Implement escaped FTS5 MATCH builder (no operator injection).
- [ ] Failing test: ranking corpus with pinned expected order (name > path > content, prefix bonus, tie-break score, mtime desc, path asc).
- [ ] Implement scoring layer.
- [ ] Failing test: amount/date/size filters are SQL-side, not post-filter on a capped candidate set.
- [ ] Implement filters in SQL with indexes on ext, kind, mtime.
- [ ] Failing test: bounded typo fallback cost — worst case p95 stays under the gate on a large corpus.
- [ ] Failing test: `elapsed_ms` present and plausible; empty query yields honest guidance.
- [ ] Failing perf test: 100k rows synthetic, warm p95 < 300 ms. Run it in CI twice.
- [ ] Pagination correctness: offset/limit boundary, has_more math.
- [ ] Exit check: perf gate green twice in CI; determinism test green; hostile suite green.

## Exit check

- Perf gate green in two separate CI runs on windows-latest.
- Determinism byte-identical ordering verified.
- No unbounded scan: typo fallback scans a bounded set, asserted by a test with a marker counter.
