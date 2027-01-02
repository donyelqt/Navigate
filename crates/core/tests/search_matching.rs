//! FTS matching tests for text queries and combined filters.

use navigate_core::query::parse_query;
use navigate_core::search::{search, search_paged};
use navigate_core::store::{open, FileRecord, Store};
use tempfile::TempDir;

fn record(path: &str, name: &str, content: Option<&str>, mtime_ns: i64) -> FileRecord {
    FileRecord {
        path: path.to_string(),
        name: name.to_string(),
        ext: path.rsplit('.').next().map(|ext| ext.to_string()),
        size_bytes: 128,
        mtime_ns,
        kind: "file".to_string(),
        content_indexed: content.is_some(),
        extract_version: 1,
        status: "indexed".to_string(),
        content: content.map(str::to_owned),
    }
}

fn setup() -> (TempDir, Store) {
    let dir = TempDir::new().expect("temp dir");
    let store = open(&dir.path().join("index.db")).expect("open store");
    let records = vec![
        record(
            "/data/quarterly-report.pdf",
            "quarterly-report.pdf",
            Some("revenue summary for the region"),
            2_000_000_000_000_000_000,
        ),
        record(
            "/data/notes.txt",
            "notes.txt",
            Some("quarterly planning notes and budget"),
            1_900_000_000_000_000_000,
        ),
        record(
            "/data/archive.txt",
            "archive.txt",
            Some("old invoices and receipts"),
            1_800_000_000_000_000_000,
        ),
    ];
    for entry in records {
        store.upsert_file(&entry).expect("upsert");
    }
    (dir, store)
}

fn paths(query: &str) -> Vec<String> {
    let (_dir, store) = setup();
    let parsed = parse_query(query).expect("parse query");
    let result = search(&parsed, &store).expect("search");
    result.records.into_iter().map(|entry| entry.path).collect()
}

#[test]
fn term_matches_name_and_content() {
    let got = paths("quarterly");
    assert_eq!(
        got,
        vec![
            "/data/quarterly-report.pdf".to_string(),
            "/data/notes.txt".to_string(),
        ]
    );
}

#[test]
fn term_does_not_return_unmatched_records() {
    let got = paths("revenue");
    assert_eq!(got, vec!["/data/quarterly-report.pdf".to_string()]);
}

#[test]
fn all_terms_must_match() {
    let got = paths("quarterly budget");
    assert_eq!(got, vec!["/data/notes.txt".to_string()]);
}

#[test]
fn phrase_matches_adjacent_tokens() {
    let got = paths("\"quarterly planning\"");
    assert_eq!(got, vec!["/data/notes.txt".to_string()]);
}

#[test]
fn term_combines_with_type_filter() {
    let got = paths("quarterly type:pdf");
    assert_eq!(got, vec!["/data/quarterly-report.pdf".to_string()]);
}

#[test]
fn paged_search_orders_by_score_and_tracks_has_more() {
    let (_dir, store) = setup();
    let parsed = parse_query("quarterly").expect("parse query");

    let first = search_paged(&parsed, &store, 1, 0).expect("first page");
    assert_eq!(first.records.len(), 1);
    assert_eq!(first.records[0].path, "/data/quarterly-report.pdf");
    assert!(first.has_more);

    let second = search_paged(&parsed, &store, 1, 1).expect("second page");
    assert_eq!(second.records.len(), 1);
    assert_eq!(second.records[0].path, "/data/notes.txt");
    assert!(!second.has_more);
}

#[test]
fn paged_search_empty_page_reports_guidance() {
    let (_dir, store) = setup();
    let parsed = parse_query("nonexistentword").expect("parse query");
    let result = search_paged(&parsed, &store, 5, 0).expect("empty page");
    assert!(result.records.is_empty());
    assert!(!result.has_more);
    assert_eq!(result.guidance.as_deref(), Some("no matches found"));
}

#[test]
fn paged_search_applies_typo_limit_and_offset() {
    let dir = TempDir::new().expect("temp dir");
    let store = open(&dir.path().join("index.db")).expect("open store");
    for entry in [
        {
            let mut entry = record("/data/abe.exe", "abe", None, 300);
            entry.ext = Some("exe".to_string());
            entry
        },
        {
            let mut entry = record("/data/abb.exe", "abb", None, 200);
            entry.ext = Some("exe".to_string());
            entry
        },
    ] {
        store.upsert_file(&entry).expect("upsert");
    }

    let parsed = parse_query("type:exe ab").expect("parse query");
    let first = search_paged(&parsed, &store, 1, 0).expect("first page");
    assert_eq!(first.records.len(), 1);
    assert_eq!(first.records[0].path, "/data/abe.exe");
    assert!(first.has_more);

    let second = search_paged(&parsed, &store, 1, 1).expect("second page");
    assert_eq!(second.records.len(), 1);
    assert_eq!(second.records[0].path, "/data/abb.exe");
    assert!(!second.has_more);
}

#[test]
fn paged_search_offset_past_end_returns_empty_without_fallback() {
    let (_dir, store) = setup();
    let parsed = parse_query("quarterly").expect("parse query");
    let result = search_paged(&parsed, &store, 5, 10).expect("past end page");
    assert!(result.records.is_empty());
    assert!(!result.has_more);
    assert_eq!(result.guidance, None);
}

#[test]
fn paged_search_zero_limit_returns_empty_page_without_fallback() {
    let (_dir, store) = setup();
    let parsed = parse_query("quarterly").expect("parse query");
    let result = search_paged(&parsed, &store, 0, 0).expect("zero limit page");
    assert!(result.records.is_empty());
    assert!(!result.has_more);
    assert_eq!(result.guidance, None);
}

#[test]
fn paged_filter_only_offset_past_end_returns_empty_without_fallback() {
    let (_dir, store) = setup();
    let parsed = parse_query("type:txt").expect("parse query");
    let result = search_paged(&parsed, &store, 5, 10).expect("past end page");
    assert!(result.records.is_empty());
    assert!(!result.has_more);
    assert_eq!(result.guidance, None);
}
