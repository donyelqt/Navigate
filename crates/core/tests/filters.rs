//! Task 16 filter integration tests.

use navigate_core::query::parse_query;
use navigate_core::search::search;
use navigate_core::store::{open, FileRecord, Store};
use tempfile::TempDir;

fn record(path: &str, name: &str, ext: Option<&str>, size_bytes: u64, mtime_ns: i64) -> FileRecord {
    FileRecord {
        path: path.to_string(),
        name: name.to_string(),
        ext: ext.map(|e| e.to_string()),
        size_bytes,
        mtime_ns,
        kind: "file".to_string(),
        content_indexed: false,
        extract_version: 1,
        status: "indexed".to_string(),
        content: None,
    }
}

fn setup() -> (TempDir, Store) {
    let dir = TempDir::new().expect("temp dir");
    let store = open(&dir.path().join("index.db")).expect("open store");
    let records = vec![
        record(
            "/data/a.txt",
            "a.txt",
            Some("txt"),
            100,
            1_000_000_000_000_000_000,
        ),
        record(
            "/data/b.pdf",
            "b.pdf",
            Some("pdf"),
            20_000_000,
            2_000_000_000_000_000_000,
        ),
        record(
            "/data/c.pdf",
            "c.pdf",
            Some("pdf"),
            5_000_000,
            1_500_000_000_000_000_000,
        ),
        record(
            "/data/d.dat",
            "d.dat",
            Some("dat"),
            5_000,
            1_200_000_000_000_000_000,
        ),
    ];
    for r in records {
        store.upsert_file(&r).expect("upsert");
    }
    (dir, store)
}

fn paths(query: &str) -> Vec<String> {
    let q = parse_query(query).expect("parse query");
    let (_dir, store) = setup();
    let results = search(&q, &store).expect("search");
    results.records.into_iter().map(|r| r.path).collect()
}

#[test]
fn type_filter_returns_matching_ext() {
    let got = paths("type:pdf");
    assert_eq!(
        got,
        vec!["/data/b.pdf".to_string(), "/data/c.pdf".to_string()]
    );
}

#[test]
fn size_filter_greater_than_10mb() {
    let got = paths("size:>10mb");
    assert_eq!(got, vec!["/data/b.pdf".to_string()]);
}

#[test]
fn size_filter_less_than_5kb() {
    let got = paths("size:<5kb");
    assert_eq!(
        got,
        vec!["/data/a.txt".to_string(), "/data/d.dat".to_string()]
    );
}

#[test]
fn date_filter_greater_than_2026_01_01() {
    let got = paths("date:>2026-01-01");
    assert_eq!(got, vec!["/data/b.pdf".to_string()]);
}

#[test]
fn date_filter_less_than_2026_01_01() {
    let got = paths("date:<2026-01-01");
    assert_eq!(
        got,
        vec![
            "/data/a.txt".to_string(),
            "/data/c.pdf".to_string(),
            "/data/d.dat".to_string()
        ]
    );
}

#[test]
fn combined_filters() {
    let got = paths("type:pdf size:>10mb");
    assert_eq!(got, vec!["/data/b.pdf".to_string()]);
}

#[test]
fn indexes_exist() {
    let (_dir, store) = setup();
    let conn = store.connection();
    for name in ["idx_files_ext", "idx_files_kind", "idx_files_mtime_ns"] {
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='index' AND name = ?1",
                [name],
                |row| row.get(0),
            )
            .expect("count indexes");
        assert_eq!(count, 1, "{name} missing");
    }
}
