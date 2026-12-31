//! Pinned ranking corpus and determinism tests for search ordering.

use navigate_core::query::parse_query;
use navigate_core::score::order_records;
use navigate_core::store::FileRecord;

fn record(path: &str, name: &str, content: &str, mtime_ns: i64) -> FileRecord {
    FileRecord {
        path: path.to_string(),
        name: name.to_string(),
        ext: None,
        size_bytes: 0,
        mtime_ns,
        kind: "text".to_string(),
        content_indexed: true,
        extract_version: 1,
        status: "indexed".to_string(),
        content: Some(content.to_string()),
    }
}

#[test]
fn ranking_corpus_order_is_pinned() {
    let query = parse_query("alpha").expect("parse alpha");
    let records = vec![
        record("/data/data beta.txt", "data beta.txt", "beta data", 2000),
        record("/data/gamma gamma.txt", "gamma gamma.txt", "gamma", 3000),
        record(
            "/data/report alpha.txt",
            "report alpha.txt",
            "alpha data",
            1000,
        ),
        record("/data/alpha report.txt", "alpha report.txt", "alpha", 4000),
    ];
    let ordered = order_records(records, &query);
    let paths: Vec<&str> = ordered.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "/data/alpha report.txt",
            "/data/report alpha.txt",
            "/data/gamma gamma.txt",
            "/data/data beta.txt",
        ]
    );
}

#[test]
fn ordering_is_independent_of_insertion_order() {
    let query = parse_query("alpha").expect("parse alpha");
    let records = vec![
        record("/data/alpha report.txt", "alpha report.txt", "alpha", 4000),
        record("/data/data beta.txt", "data beta.txt", "beta data", 2000),
        record(
            "/data/report alpha.txt",
            "report alpha.txt",
            "alpha data",
            1000,
        ),
        record("/data/gamma gamma.txt", "gamma gamma.txt", "gamma", 3000),
    ];
    let ordered = order_records(records, &query);
    let paths: Vec<&str> = ordered.iter().map(|r| r.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![
            "/data/alpha report.txt",
            "/data/report alpha.txt",
            "/data/gamma gamma.txt",
            "/data/data beta.txt",
        ]
    );
}
