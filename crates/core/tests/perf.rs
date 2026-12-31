//! Task 18 perf gate: 100k rows, p95 below 300 ms.

use navigate_core::query::parse_query;
use navigate_core::store::{open, Store};
use std::time::Instant;
use tempfile::TempDir;

fn bulk_insert_files(store: &Store, count: usize) {
    let sql = format!(
        "WITH RECURSIVE seq(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM seq \
         WHERE i < {}) \
         INSERT INTO files (path, name, ext, size_bytes, mtime_ns, kind, \
         content_indexed, extract_version, status, indexed_at) \
         SELECT '/data/' || i || '.txt', i || '.txt', 'txt', 100, i, \
         'file', 0, 1, 'indexed', 0 FROM seq;",
        count - 1
    );
    store.connection().execute_batch(&sql).expect("bulk insert");
}

#[test]
#[ignore = "perf gate; run via the CI step with --ignored"]
fn perf_gate_100k_rows_p95_under_300ms() {
    let dir = TempDir::new().expect("temp dir");
    let store = open(&dir.path().join("index.db")).expect("open store");
    let t0 = Instant::now();
    bulk_insert_files(&store, 100_000);
    eprintln!("insert: {} ms", t0.elapsed().as_millis());
    let q = parse_query("type:txt").expect("parse query");
    let mut durations_ms: Vec<u64> = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        let (rows, has_more) = store.query_paged(&q, 100, 0).expect("query_paged");
        assert_eq!(rows.len(), 100);
        assert!(has_more);
        let d = start.elapsed().as_millis();
        durations_ms.push(d as u64);
    }
    durations_ms.sort();
    let n = durations_ms.len();
    let rank = (n * 95).div_ceil(100);
    let idx = (rank - 1).min(n - 1);
    let p95 = durations_ms[idx];
    eprintln!("perf gate p95: {} ms", p95);
    assert!(p95 < 300, "p95 {} ms exceeds 300 ms", p95);
}
