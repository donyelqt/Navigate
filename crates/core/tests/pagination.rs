//! Task 18 pagination tests.

use navigate_core::query::parse_query;
use navigate_core::search::search_paged;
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

#[test]
fn query_paged_first_page_has_more() {
    let (_dir, store) = setup();
    let q = parse_query("type:pdf").expect("parse query");
    let (records, has_more) = store.query_paged(&q, 1, 0).expect("query_paged");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].path, "/data/b.pdf");
    assert!(has_more);
}

#[test]
fn query_paged_second_page_has_more_false() {
    let (_dir, store) = setup();
    let q = parse_query("type:pdf").expect("parse query");
    let (records, has_more) = store.query_paged(&q, 1, 1).expect("query_paged");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].path, "/data/c.pdf");
    assert!(!has_more);
}

#[test]
fn query_paged_at_end_has_more_false() {
    let (_dir, store) = setup();
    let q = parse_query("type:pdf").expect("parse query");
    let (records, has_more) = store.query_paged(&q, 5, 0).expect("query_paged");
    assert_eq!(records.len(), 2);
    assert!(!has_more);
}

#[test]
fn query_paged_offset_beyond_returns_empty() {
    let (_dir, store) = setup();
    let q = parse_query("type:pdf").expect("parse query");
    let (records, has_more) = store.query_paged(&q, 2, 10).expect("query_paged");
    assert!(records.is_empty());
    assert!(!has_more);
}

#[test]
fn search_paged_first_page() {
    let (_dir, store) = setup();
    let q = parse_query("type:pdf").expect("parse query");
    let res = search_paged(&q, &store, 1, 0).expect("search_paged");
    assert_eq!(res.records.len(), 1);
    assert_eq!(res.records[0].path, "/data/b.pdf");
    assert!(res.has_more);
    assert!(res.guidance.is_none());
}

#[test]
fn search_paged_second_page() {
    let (_dir, store) = setup();
    let q = parse_query("type:pdf").expect("parse query");
    let res = search_paged(&q, &store, 1, 1).expect("search_paged");
    assert_eq!(res.records.len(), 1);
    assert_eq!(res.records[0].path, "/data/c.pdf");
    assert!(!res.has_more);
}

#[test]
fn search_paged_empty_page_reports_guidance() {
    let (_dir, store) = setup();
    let q = parse_query("type:exe").expect("parse query");
    let res = search_paged(&q, &store, 5, 0).expect("search_paged");
    assert!(res.records.is_empty());
    assert!(res.guidance.is_some());
    assert!(!res.has_more);
}

#[test]
#[ignore = "pending fix PR: zero limit must be empty with has_more false"]
fn query_paged_zero_limit_returns_empty_without_has_more() {
    let (_dir, store) = setup();
    let q = parse_query("type:pdf").expect("parse query");
    let (records, has_more) = store.query_paged(&q, 0, 0).expect("query_paged");
    assert!(records.is_empty());
    assert!(!has_more);
}
