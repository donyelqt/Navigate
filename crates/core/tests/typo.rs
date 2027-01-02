//! Task 17 typo fallback tests.

use navigate_core::query::parse_query;
use navigate_core::search::search;
use navigate_core::store::{open, FileRecord, Store, MAX_NEWEST_LIMIT};
use navigate_core::typo::{close, find_close_matches, levenshtein};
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

fn setup_with(records: Vec<FileRecord>) -> (TempDir, Store) {
    let dir = TempDir::new().expect("temp dir");
    let store = open(&dir.path().join("index.db")).expect("open store");
    for r in records {
        store.upsert_file(&r).expect("upsert");
    }
    (dir, store)
}

#[test]
fn levenshtein_distances() {
    assert_eq!(levenshtein("kitten", "sitting"), 3);
    assert_eq!(levenshtein("abc", "abc"), 0);
    assert_eq!(levenshtein("ab", "b"), 1);
    assert_eq!(levenshtein("", "a"), 1);
}

#[test]
fn close_respects_max_distance() {
    assert!(close("abc", "abd", 1));
    assert!(!close("abc", "xyz", 1));
    assert!(close("abc", "abc", 0));
}

#[test]
fn find_close_matches_matches_within_bound() {
    let rec = record("/data/cot", "cot", Some("txt"), 10, 100);
    let q = parse_query("cat").expect("parse query");
    let got = find_close_matches(&q, &[rec]);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path, "/data/cot");
}

#[test]
fn find_close_matches_ignores_queries_without_terms() {
    let rec = record("/data/a.txt", "a.txt", Some("txt"), 10, 100);
    let q = parse_query("type:txt").expect("parse query");
    let got = find_close_matches(&q, &[rec]);
    assert!(got.is_empty());
}

#[test]
fn query_newest_is_bounded() {
    let records = vec![
        record("/d/1.txt", "1.txt", Some("txt"), 1, 1),
        record("/d/2.txt", "2.txt", Some("txt"), 1, 2),
        record("/d/3.txt", "3.txt", Some("txt"), 1, 3),
    ];
    let (_dir, store) = setup_with(records);
    let got = store.query_newest(2).expect("query_newest");
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].mtime_ns, 3);
    assert_eq!(got[1].mtime_ns, 2);
}

#[test]
fn query_newest_caps_at_limit() {
    let mut records = Vec::new();
    for i in 0..60 {
        records.push(record(
            &format!("/d/{}.txt", i),
            &format!("{}.txt", i),
            Some("txt"),
            1,
            i as i64,
        ));
    }
    let (_dir, store) = setup_with(records);
    let got = store.query_newest(50).expect("query_newest");
    assert_eq!(got.len(), 50);
    assert!(got[0].mtime_ns >= got[49].mtime_ns);
}

#[test]
fn query_newest_caps_huge_limit() {
    let records: Vec<_> = (0..MAX_NEWEST_LIMIT + 5)
        .map(|index| {
            record(
                &format!("/d/{index:04}.txt"),
                &format!("{index:04}.txt"),
                Some("txt"),
                1,
                index as i64,
            )
        })
        .collect();
    let (_dir, store) = setup_with(records);
    let got = store.query_newest(usize::MAX).expect("query_newest max");
    assert_eq!(got.len(), MAX_NEWEST_LIMIT);
    assert_eq!(got[0].mtime_ns, (MAX_NEWEST_LIMIT + 4) as i64);
}

#[test]
fn search_falls_back_to_typo_matches() {
    let records = vec![
        record("/data/zzz.pdf", "zzz.pdf", Some("pdf"), 100, 100),
        record("/data/abe", "abe", Some("exe"), 5, 300),
        record("/data/ab", "ab", None, 5, 200),
    ];
    let (_dir, store) = setup_with(records);
    let q = parse_query("type:exe ab").expect("parse query");
    let res = search(&q, &store).expect("search");
    assert_eq!(res.records.len(), 1);
    assert_eq!(res.records[0].name, "abe");
    assert!(res.guidance.is_none());
}

#[test]
fn search_typo_fallback_applies_type_filters() {
    let records = vec![
        record("/data/zzz.pdf", "zzz.pdf", Some("pdf"), 100, 100),
        record("/data/ab", "ab", None, 5, 200),
    ];
    let (_dir, store) = setup_with(records);
    let q = parse_query("type:pdf ab").expect("parse query");
    let res = search(&q, &store).expect("search");
    assert!(res.records.is_empty());
    assert!(res.guidance.is_some());
}

#[test]
fn search_reports_guidance_on_empty_result() {
    let records = vec![record("/data/a.txt", "a.txt", Some("txt"), 10, 1)];
    let (_dir, store) = setup_with(records);
    let q = parse_query("type:exe").expect("parse query");
    let res = search(&q, &store).expect("search");
    assert!(res.records.is_empty());
    assert!(res.guidance.is_some());
}
